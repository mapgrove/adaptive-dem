import {test} from 'node:test';
import assert from 'node:assert/strict';
import {adaptiveToTerrarium, decodeHeights} from '../src/convert.ts';
import {DEFAULT_PARAMS, eps, step} from '../src/params.ts';
import {matchTile, readTileset, resolveTemplate} from '../src/tileset.ts';
import {Loader, type DecodedImage} from '../src/loader.ts';
import {installAdaptiveDem} from '../src/maplibre.ts';
import {adaptiveDemTransformRequest, encodeBmp} from '../src/mapbox.ts';

const P = DEFAULT_PARAMS;

function adaptivePixels(heights: number[], z: number, y: number): Uint8ClampedArray<ArrayBuffer> {
    const s = step(P, 'adaptive', z, y);
    const px = new Uint8ClampedArray(heights.length * 4);
    heights.forEach((h, i) => {
        const n = Math.round((h - P.base) / s);
        px.set([n >> 16, (n >> 8) & 255, n & 255, 255], i * 4);
    });
    return px;
}

const HEIGHTS = [-420.3, 0, 0.04, 1.5, 812.77, 4478.1, 8848.86];

test('adaptive pixels decode within eps', () => {
    for (const [z, y] of [[3, 2], [10, 360], [14, 5800]] as const) {
        const h = decodeHeights(adaptivePixels(HEIGHTS, z, y), 4, 'adaptive', P, z, y);
        HEIGHTS.forEach((v, i) => assert.ok(Math.abs(h[i]! - v) <= eps(P, z, y) + 1e-3, `z${z} ${v} -> ${h[i]}`));
    }
});

test('conversion to Terrarium keeps the height to 1/512 m', () => {
    const [z, y] = [12, 1450];
    const px = adaptivePixels(HEIGHTS, z, y);
    const before = decodeHeights(px, 4, 'adaptive', P, z, y);
    adaptiveToTerrarium(px, P, z, y);
    for (let i = 0; i < HEIGHTS.length; i++) {
        const terrarium = px[i * 4]! * 256 + px[i * 4 + 1]! + px[i * 4 + 2]! / 256 - 32768;
        assert.ok(Math.abs(terrarium - before[i]!) <= 1 / 512 + 1e-4, `${before[i]} vs ${terrarium}`);
        assert.equal(px[i * 4 + 3], 255);
    }
});

test('templates resolve against the TileJSON URL and match tile URLs', () => {
    assert.equal(resolveTemplate('{z}/{x}/{y}.webp', 'https://a.example/dem/tiles.json'), 'https://a.example/dem/{z}/{x}/{y}.webp');
    assert.equal(resolveTemplate('https://b.example/t/{z}/{x}/{y}.webp?v=2', 'https://a.example/'), 'https://b.example/t/{z}/{x}/{y}.webp?v=2');
    assert.deepEqual(matchTile('https://a.example/dem/12/2131/1452.webp', 'https://a.example/dem/{z}/{x}/{y}.webp'), {z: 12, x: 2131, y: 1452});
    assert.equal(matchTile('https://a.example/other/12/1/2.webp', 'https://a.example/dem/{z}/{x}/{y}.webp'), null);
    assert.throws(() => readTileset({tiles: ['x'], encoding: 'lerc'}, 'https://a.example/'), /unknown encoding/);
});

// A fake server: tiles.json plus tiles whose pixels we know.
function fakeServer(encoding: string, scheme = 'xyz') {
    const tj = {tilejson: '3.0.0', tiles: ['{z}/{x}/{y}.webp'], encoding, scheme, adaptive_dem: {version: 1, ...P}};
    const requested: string[] = [];
    const fetchFn = async (url: string) => {
        requested.push(url);
        if (url.endsWith('tiles.json')) return new Response(JSON.stringify(tj));
        if (url.includes('/404/')) return new Response('', {status: 404, statusText: 'Not Found'});
        return new Response(new Blob([url]));
    };
    const decodeImage = async (blob: Blob): Promise<DecodedImage> => {
        const m = /\/(\d+)\/(\d+)\/(\d+)\.webp$/.exec(await blob.text())!;
        // the "image" holds the tile's own row index in the y it was encoded with
        const z = Number(m[1]);
        const yXyz = scheme === 'tms' ? 2 ** z - 1 - Number(m[3]) : Number(m[3]);
        return {data: adaptivePixels([1234.5, 1234.5], z, yXyz), width: 2, height: 1};
    };
    return {fetchFn, decodeImage, requested};
}

for (const scheme of ['xyz', 'tms']) {
    test(`loader rewrites TileJSON and converts ${scheme} adaptive tiles`, async () => {
        const s = fakeServer('adaptive', scheme);
        const loader = new Loader({fetch: s.fetchFn, decodeImage: s.decodeImage});
        const tj = await loader.tileJSON('adem://https://a.example/dem/tiles.json');
        assert.deepEqual(tj.tiles, ['adem://https://a.example/dem/{z}/{x}/{y}.webp']);
        assert.equal(tj.encoding, 'terrarium');
        assert.equal(tj.tileSize, 512);
        const r = await loader.tile('adem://https://a.example/dem/13/4200/2900.webp');
        assert.equal(r.kind, 'image');
        if (r.kind !== 'image') return;
        const h = decodeHeights(r.image.data, 4, 'terrarium', P, 13, 2900);
        assert.ok(Math.abs(h[0]! - 1234.5) <= eps(P, 13, scheme === 'tms' ? 2 ** 13 - 1 - 2900 : 2900) + 1 / 512);
    });
}

test('loader passes compat tiles through and reports errors', async () => {
    const s = fakeServer('terrarium');
    const loader = new Loader({fetch: s.fetchFn, decodeImage: s.decodeImage});
    const tj = await loader.tileJSON('adem://https://a.example/dem/tiles.json');
    assert.equal(tj.encoding, 'terrarium');
    const r = await loader.tile('adem://https://a.example/dem/5/1/2.webp');
    assert.equal(r.kind, 'raw');
    await assert.rejects(loader.tile('adem://https://a.example/dem/404/1/2.webp'), /404/);
    await assert.rejects(loader.tile('adem://https://elsewhere.example/5/1/2.webp'), /no tileset/);
});

test('MapLibre protocol answers TileJSON requests and removes itself', async () => {
    const s = fakeServer('adaptive');
    const registered = new Map<string, Function>();
    const maplibregl = {
        addProtocol: (name: string, fn: Function) => registered.set(name, fn),
        removeProtocol: (name: string) => registered.delete(name),
    };
    const remove = installAdaptiveDem(maplibregl, {fetch: s.fetchFn, decodeImage: s.decodeImage});
    const handler = registered.get('adem')!;
    const res = await handler({url: 'adem://https://a.example/dem/tiles.json', type: 'json'}, new AbortController());
    assert.equal(res.data.encoding, 'terrarium');
    remove();
    assert.equal(registered.size, 0);
});

test('Mapbox transformRequest hands out blob URLs and defers other URLs', async () => {
    const s = fakeServer('adaptive');
    const tr = adaptiveDemTransformRequest({
        fetch: s.fetchFn, decodeImage: s.decodeImage, blobLifetime: 10,
        transformRequest: (url) => ({url, headers: {'x-test': '1'}}),
    });
    const other = await tr('https://tiles.example/1/2/3.pbf', 'Tile');
    assert.deepEqual(other, {url: 'https://tiles.example/1/2/3.pbf', headers: {'x-test': '1'}});
    const src = await tr('adem://https://a.example/dem/tiles.json', 'Source');
    assert.match(src!.url, /^blob:/);
    const tj = await (await fetch(src!.url)).json();
    assert.equal(tj.encoding, 'terrarium');
    const tile = await tr('adem://https://a.example/dem/13/4200/2900.webp', 'Tile');
    const bmp = new Uint8Array(await (await fetch(tile!.url)).arrayBuffer());
    assert.equal(String.fromCharCode(bmp[0]!, bmp[1]!), 'BM');
});

test('BMP layout: bottom-up BGR rows padded to 4 bytes', () => {
    const data = new Uint8ClampedArray([1, 2, 3, 255, 4, 5, 6, 255, 7, 8, 9, 255, 10, 11, 12, 255, 13, 14, 15, 255, 16, 17, 18, 255]);
    const bmp = encodeBmp({data, width: 3, height: 2});
    const v = new DataView(bmp.buffer);
    assert.equal(v.getUint32(2, true), bmp.length);
    assert.equal(v.getInt32(18, true), 3);
    assert.equal(v.getInt32(22, true), 2);
    assert.equal(bmp.length, 54 + 12 * 2);
    // first stored row is the bottom image row: pixels (10,11,12) (13,14,15) (16,17,18) as BGR
    assert.deepEqual([...bmp.slice(54, 63)], [12, 11, 10, 15, 14, 13, 18, 17, 16]);
    assert.deepEqual([...bmp.slice(66, 75)], [3, 2, 1, 6, 5, 4, 9, 8, 7]);
});
