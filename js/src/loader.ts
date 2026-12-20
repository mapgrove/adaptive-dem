// Loads TileJSON and tiles for both plugins. Map-library specific code lives in maplibre.ts and mapbox.ts.

import {adaptiveToTerrarium} from './convert.ts';
import {matchTile, readTileset, rewriteTileJSON, type Tileset} from './tileset.ts';

export interface DecodedImage {
    data: Uint8ClampedArray;
    width: number;
    height: number;
}

export interface LoaderOptions {
    /** URL scheme that routes a source through the plugin. Default `adem`: `adem://https://host/dem/tiles.json`. */
    protocol?: string;
    /** Replaces `fetch` (to add headers or credentials, for example). */
    fetch?: (url: string, init?: RequestInit) => Promise<Response>;
    /** Replaces the image decoder; mainly for tests. */
    decodeImage?: (blob: Blob) => Promise<DecodedImage>;
}

export type TileResult =
    /** Converted pixels in Terrarium encoding. */
    | {kind: 'image'; image: DecodedImage}
    /** The tile as served (compat tilesets need no conversion). */
    | {kind: 'raw'; data: ArrayBuffer};

/** Decodes an image to unpremultiplied RGBA without colour management. */
export async function decodeImageInBrowser(blob: Blob): Promise<DecodedImage> {
    const bitmap = await createImageBitmap(blob, {premultiplyAlpha: 'none', colorSpaceConversion: 'none'});
    try {
        const canvas = new OffscreenCanvas(bitmap.width, bitmap.height);
        const ctx = canvas.getContext('2d', {willReadFrequently: true}) as OffscreenCanvasRenderingContext2D;
        ctx.drawImage(bitmap, 0, 0);
        const d = ctx.getImageData(0, 0, bitmap.width, bitmap.height);
        return {data: d.data, width: d.width, height: d.height};
    } finally {
        bitmap.close();
    }
}

export class Loader {
    readonly protocol: string;
    private readonly fetchFn: (url: string, init?: RequestInit) => Promise<Response>;
    private readonly decode: (blob: Blob) => Promise<DecodedImage>;
    private readonly tilesets: Tileset[] = [];

    constructor(options: LoaderOptions = {}) {
        this.protocol = options.protocol ?? 'adem';
        this.fetchFn = options.fetch ?? ((url, init) => fetch(url, init));
        this.decode = options.decodeImage ?? decodeImageInBrowser;
    }

    owns(url: string): boolean {
        return url.startsWith(`${this.protocol}://`);
    }

    private strip(url: string): string {
        return url.slice(this.protocol.length + 3);
    }

    private async get(url: string, signal?: AbortSignal): Promise<Response> {
        const res = await this.fetchFn(url, {signal});
        if (!res.ok) throw new Error(`adaptive-dem: ${res.status} ${res.statusText} for ${url}`);
        return res;
    }

    /** Fetches a tileset's TileJSON and returns the version the map should see. */
    async tileJSON(url: string, signal?: AbortSignal): Promise<Record<string, unknown>> {
        const real = this.strip(url);
        const tj = await (await this.get(real, signal)).json();
        const ts = readTileset(tj, real);
        if (!this.tilesets.some((t) => t.templates.join() === ts.templates.join())) this.tilesets.push(ts);
        return rewriteTileJSON(tj, ts, this.protocol);
    }

    /** Fetches a tile; `adaptive` tiles come back converted to Terrarium pixels. */
    async tile(url: string, signal?: AbortSignal): Promise<TileResult> {
        const real = this.strip(url);
        let hit: {ts: Tileset; z: number; y: number} | null = null;
        for (const ts of this.tilesets) {
            for (const tpl of ts.templates) {
                const m = matchTile(real, tpl);
                if (m) {
                    hit = {ts, z: m.z, y: ts.scheme === 'tms' ? 2 ** m.z - 1 - m.y : m.y};
                    break;
                }
            }
            if (hit) break;
        }
        if (!hit) {
            throw new Error(`adaptive-dem: ${real} belongs to no tileset loaded so far. ` +
                `Point the source's url at the TileJSON (${this.protocol}://https://…/tiles.json), not at the tiles.`);
        }
        const res = await this.get(real, signal);
        if (hit.ts.encoding !== 'adaptive') return {kind: 'raw', data: await res.arrayBuffer()};
        const image = await this.decode(await res.blob());
        adaptiveToTerrarium(image.data, hit.ts.params, hit.z, hit.y);
        return {kind: 'image', image};
    }
}
