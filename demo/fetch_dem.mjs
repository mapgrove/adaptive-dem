#!/usr/bin/env node
// Download Terrarium elevation tiles (AWS open data, no account needed) for an area:
//
//   node demo/fetch_dem.mjs --bounds 7.5,45.85,8.1,46.15 --zoom 13 --out demo/data/terrarium
//
// Tiles already on disk are kept. The data is the Mapzen/Tilezen "Terrain Tiles" set; see
// https://registry.opendata.aws/terrain-tiles/ for its sources and attribution.
import {mkdir, rename, stat, writeFile} from 'node:fs/promises';
import {dirname, join} from 'node:path';
import {parseArgs} from 'node:util';

const URL_TEMPLATE = 'https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png';

const {values: a} = parseArgs({options: {bounds: {type: 'string'}, zoom: {type: 'string'}, out: {type: 'string'}}});
if (!a.bounds || !a.zoom || !a.out) {
    console.error('usage: node demo/fetch_dem.mjs --bounds west,south,east,north --zoom Z --out DIR');
    process.exit(2);
}
const [w, s, e, n] = a.bounds.split(',').map(Number);
const z = Number(a.zoom);
const count = 2 ** z;
const tx = (lon) => Math.floor(((lon + 180) / 360) * count);
const ty = (lat) => {
    const r = (Math.max(Math.min(lat, 85.0511), -85.0511) * Math.PI) / 180;
    return Math.floor(((1 - Math.asinh(Math.tan(r)) / Math.PI) / 2) * count);
};
const jobs = [];
for (let x = tx(w); x <= tx(e); x++) for (let y = ty(n); y <= ty(s); y++) jobs.push([x, y]);

let bytes = 0;
async function fetchTile([x, y]) {
    const path = join(a.out, String(z), String(x), `${y}.png`);
    if (await stat(path).catch(() => null)) return;
    const res = await fetch(URL_TEMPLATE.replace('{z}', z).replace('{x}', x).replace('{y}', y), {headers: {'user-agent': 'adaptive-dem-demo'}});
    if (!res.ok) throw new Error(`${res.status} for ${z}/${x}/${y}`);
    const data = new Uint8Array(await res.arrayBuffer());
    bytes += data.length;
    await mkdir(dirname(path), {recursive: true});
    await writeFile(path + '.part', data);
    await rename(path + '.part', path);
}
const queue = [...jobs];
await Promise.all(Array.from({length: 8}, async () => { while (queue.length) await fetchTile(queue.shift()); }));
console.log(`${jobs.length} tiles at z${z} in ${a.out} (${(bytes / 1e6).toFixed(1)} MB downloaded now)`);
