// Pixel conversions. Everything works on RGBA bytes as the browser hands them out (ImageData).

import {step, type Encoding, type Params} from './params.ts';

/**
 * Rewrites an `adaptive` tile in place as a standard Terrarium tile, so that MapLibre and Mapbox read it with
 * `encoding: 'terrarium'`. The Terrarium unit is 1/256 m, so this adds at most 1/512 m of error.
 */
export function adaptiveToTerrarium(rgba: Uint8ClampedArray | Uint8Array, p: Params, z: number, y: number): void {
    const s = step(p, 'adaptive', z, y);
    const base = p.base;
    for (let i = 0; i < rgba.length; i += 4) {
        const n = (rgba[i]! << 16) | (rgba[i + 1]! << 8) | rgba[i + 2]!;
        let t = Math.round((base + n * s + 32768) * 256);
        if (t < 0) t = 0;
        else if (t > 0xffffff) t = 0xffffff;
        rgba[i] = t >> 16;
        rgba[i + 1] = (t >> 8) & 255;
        rgba[i + 2] = t & 255;
        rgba[i + 3] = 255;
    }
}

/** Heights in metres of every pixel of a decoded tile. */
export function decodeHeights(
    pixels: Uint8ClampedArray | Uint8Array, channels: number, enc: Encoding, p: Params, z: number, y: number,
): Float32Array {
    const out = new Float32Array(pixels.length / channels);
    let offset: number;
    let scale: number;
    if (enc === 'adaptive') {
        offset = p.base;
        scale = step(p, 'adaptive', z, y);
    } else if (enc === 'terrarium') {
        offset = -32768;
        scale = 1 / 256;
    } else {
        offset = -10000;
        scale = 0.1;
    }
    for (let i = 0, j = 0; j < out.length; i += channels, j++) {
        out[j] = offset + ((pixels[i]! << 16) | (pixels[i + 1]! << 8) | pixels[i + 2]!) * scale;
    }
    return out;
}
