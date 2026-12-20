// The error bound and step of docs/format.md. Must give the same numbers as crates/adaptive-dem/src/encoding.rs
// (test/params.test.ts checks this against the table `adaptive-dem steps` prints).

export type Encoding = 'adaptive' | 'terrarium' | 'mapbox';

/** The `adaptive_dem` member of a tileset's TileJSON. */
export interface Params {
    /** Height of n = 0 in the adaptive encoding, metres. */
    base: number;
    /** Allowed error as a fraction of a pixel's ground size. */
    k: number;
    /** Smallest allowed error, metres. */
    eps_min: number;
    /** Tile width and height in pixels. */
    tile_size: number;
}

export const DEFAULT_PARAMS: Readonly<Params> = {base: -11000, k: 0.02, eps_min: 0.05, tile_size: 512};

const EARTH_CIRCUMFERENCE = 40075016.686;

/** Metres per pixel at the centre row of tile row `y` at zoom `z`. */
export function groundRes(p: Params, z: number, y: number): number {
    const n = 2 ** z;
    const t = Math.PI * (1 - (2 * (y + 0.5)) / n);
    return EARTH_CIRCUMFERENCE / (p.tile_size * n * Math.cosh(t));
}

/** The error bound in metres for tiles of row `y` at zoom `z`. */
export function eps(p: Params, z: number, y: number): number {
    return Math.max(p.k * groundRes(p, z, y), p.eps_min);
}

const f32 = new Float32Array(1);
const u32 = new Uint32Array(f32.buffer);

/** The largest binary32 value not above x (x > 0). */
function f32Down(x: number): number {
    f32[0] = x;
    if (f32[0]! > x) u32[0] = u32[0]! - 1;
    return f32[0]!;
}

/** Metres per integer step of n = R·65536 + G·256 + B for tiles of row `y` at zoom `z`. */
export function step(p: Params, enc: Encoding, z: number, y: number): number {
    const twoEps = 2 * eps(p, z, y);
    if (enc === 'adaptive') return f32Down(twoEps);
    let s = enc === 'terrarium' ? 1 / 256 : 0.1;
    while (s * 2 <= twoEps) s *= 2;
    return s;
}
