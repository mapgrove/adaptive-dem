// Mapbox GL JS 3.x has no addProtocol, and its workers fetch raster-dem tiles themselves. The one hook on the
// main thread is the map's (asynchronous) transformRequest: for `adem://` URLs we load the resource ourselves and
// answer with a blob: URL the worker can fetch. Adaptive tiles become an uncompressed BMP of Terrarium pixels,
// which every browser decodes without colour management and which costs nothing to write.
//
// Not yet verified on a live Mapbox map (it needs an access token); see the README.

import {Loader, type DecodedImage, type LoaderOptions} from './loader.ts';

type RequestParameters = {url: string; [key: string]: unknown};
type TransformRequest = (url: string, resourceType?: string, options?: {signal?: AbortSignal}) =>
    RequestParameters | undefined | Promise<RequestParameters | undefined>;

export interface MapboxOptions extends LoaderOptions {
    /** Your own transformRequest, called for every URL the plugin does not handle. */
    transformRequest?: TransformRequest;
    /** How long a blob: URL handed to the map stays valid, ms. Default 60 s. */
    blobLifetime?: number;
}

/**
 * A `transformRequest` for `new mapboxgl.Map({...})` that lets Mapbox read adaptive-dem tilesets. Sources must
 * say `encoding: 'terrarium'`, because Mapbox does not take the encoding from TileJSON:
 *
 * ```js
 * const map = new mapboxgl.Map({container, style, transformRequest: adaptiveDemTransformRequest()});
 * map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/dem/tiles.json', encoding: 'terrarium'});
 * ```
 */
export function adaptiveDemTransformRequest(options: MapboxOptions = {}): TransformRequest {
    const loader = new Loader(options);
    const lifetime = options.blobLifetime ?? 60_000;
    const toUrl = (blob: Blob) => {
        const url = URL.createObjectURL(blob);
        setTimeout(() => URL.revokeObjectURL(url), lifetime);
        return url;
    };
    return async (url, resourceType, opts) => {
        if (!loader.owns(url)) return options.transformRequest ? options.transformRequest(url, resourceType, opts) : {url};
        if (resourceType === 'Source') {
            const tj = await loader.tileJSON(url, opts?.signal);
            return {url: toUrl(new Blob([JSON.stringify(tj)], {type: 'application/json'}))};
        }
        const r = await loader.tile(url, opts?.signal);
        const blob = r.kind === 'raw' ? new Blob([r.data]) : new Blob([encodeBmp(r.image)], {type: 'image/bmp'});
        return {url: toUrl(blob)};
    };
}

/** 24-bit uncompressed BMP of RGBA pixels (alpha dropped). */
export function encodeBmp(img: DecodedImage): Uint8Array<ArrayBuffer> {
    const {data, width, height} = img;
    const rowBytes = (width * 3 + 3) & ~3;
    const size = 54 + rowBytes * height;
    const out = new Uint8Array(size);
    const v = new DataView(out.buffer);
    out[0] = 0x42; // B
    out[1] = 0x4d; // M
    v.setUint32(2, size, true);
    v.setUint32(10, 54, true);
    v.setUint32(14, 40, true);
    v.setInt32(18, width, true);
    v.setInt32(22, height, true); // positive: rows bottom-up
    v.setUint16(26, 1, true);
    v.setUint16(28, 24, true);
    v.setUint32(34, rowBytes * height, true);
    v.setInt32(38, 2835, true);
    v.setInt32(42, 2835, true);
    for (let row = 0; row < height; row++) {
        const src = (height - 1 - row) * width * 4;
        let dst = 54 + row * rowBytes;
        for (let i = 0; i < width; i++, dst += 3) {
            const s = src + i * 4;
            out[dst] = data[s + 2]!;
            out[dst + 1] = data[s + 1]!;
            out[dst + 2] = data[s]!;
        }
    }
    return out;
}
