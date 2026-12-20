// MapLibre GL JS 6.x: addProtocol hands every `adem://` request to us on the main thread. TileJSON comes back
// rewritten (encoding `terrarium`, tiles through the protocol); adaptive tiles come back as an ImageBitmap of
// Terrarium pixels, which MapLibre accepts from a protocol handler as it is.

import {Loader, type LoaderOptions} from './loader.ts';

/** The part of the `maplibregl` module the plugin uses. */
export interface MapLibreModule {
    addProtocol(name: string, load: (params: {url: string; type?: string}, abort: AbortController) => Promise<{data: unknown}>): void;
    removeProtocol(name: string): void;
}

/**
 * Lets MapLibre read adaptive-dem tilesets. Use the TileJSON URL behind the protocol as a `raster-dem` source:
 *
 * ```js
 * installAdaptiveDem(maplibregl);
 * map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/dem/tiles.json'});
 * ```
 *
 * @returns a function that removes the protocol again
 */
export function installAdaptiveDem(maplibregl: MapLibreModule, options: LoaderOptions = {}): () => void {
    const loader = new Loader(options);
    maplibregl.addProtocol(loader.protocol, async (params, abort) => {
        if (params.type === 'json') return {data: await loader.tileJSON(params.url, abort.signal)};
        const r = await loader.tile(params.url, abort.signal);
        if (r.kind === 'raw') return {data: r.data};
        const {data, width, height} = r.image;
        const bitmap = await createImageBitmap(new ImageData(data as Uint8ClampedArray<ArrayBuffer>, width, height), {premultiplyAlpha: 'none'});
        return {data: bitmap};
    });
    return () => maplibregl.removeProtocol(loader.protocol);
}
