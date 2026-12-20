# Measurements

Two sets of numbers: a demo area built end to end with the CLI, and the prototype study that chose the format.
Sizes are bytes on disk with no HTTP compression. Lossless WebP compresses already, and gzip or brotli gain
less than 0.5% on top.

## Demo area: Zermatt and the Matterhorn

`demo/build.sh`: 165 Terrarium tiles at z13 (7.5–8.1°E, 45.85–46.15°N) built to 512-px tiles at z8–12,
libwebp effort 9, 75 tiles per tileset.

| tileset | z8 | z9 | z10 | z11 | z12 | all | |
|---|---:|---:|---:|---:|---:|---:|---:|
| Terrain-RGB, 0.1 m at every zoom (today's tiles) | 60 KB | 214 KB | 759 KB | 2,618 KB | 7,514 KB | 11,165 KB | 100% |
| `terrarium`, k = 0.02 (no plugin) | 30 KB | 108 KB | 334 KB | 1,021 KB | 4,262 KB | 5,756 KB | 52% |
| `adaptive`, k = 0.02 (plugin) | 25 KB | 88 KB | 299 KB | 999 KB | 3,335 KB | 4,745 KB | 42% |
| `adaptive`, k = 0.05 | 16 KB | 61 KB | 200 KB | 694 KB | 2,493 KB | 3,464 KB | 31% |

The default `k = 0.02` keeps the allowed error at 1/50 of a pixel's ground size: 0.27 m at z12 here, 4.3 m at z8.
`--verify` decoded every tile again and found the largest error at 1.000 × eps for `adaptive` and 0.95 × eps for
`terrarium`. In the browser, heights read back through the MapLibre plugin stay within eps of the Terrain-RGB
tiles plus Terrain-RGB's own 0.05 m.

With `k = 0.05` tiles are a quarter smaller still. At the deepest level, overzoomed two zoom levels, hillshading
of flat valley floors then shows faint contour-like bands; at `k = 0.02` it looks the same as the reference.

Client cost per 512-px tile in Chrome on an M-series Mac: WebP decode to pixels 4 ms (the same as for any
raster-dem tile), conversion of adaptive pixels to Terrarium 1 ms, and ImageBitmap creation 0.1 ms.

## Prototype study

15 tiles of 514 × 514 pixels (512 plus a 1-px border) at z7, z10 and z13 from five regions: the Alps,
the Himalaya, the Netherlands, Korea and the Grand Canyon, from AWS Terrain Tiles. Total size of the 15 tiles,
relative to Terrain-RGB in lossless WebP:

| variant | size | needs |
|---|---:|---|
| Terrain-RGB PNG | 148% | |
| Terrain-RGB WebP, 0.1 m everywhere | 100% | |
| Terrain-RGB / Terrarium WebP, power-of-two steps at k = 0.05 | 41–42% | nothing (this is the `terrarium` / `mapbox` encoding) |
| RGB24 WebP, adaptive step, k = 0.05 | 30% | a small converter (this is the `adaptive` encoding) |
| RG16 WebP, residual against the parent tile, k = 0.05 | 25% | parent tiles first |
| custom rANS codec with context modelling and per-block predictors, k = 0.05 | 24% | a WASM decoder |
| same codec, k = 0.02 | 34% | a WASM decoder |

Almost all of the gain comes from quantising to the zoom's ground resolution rather than from the codec: a
purpose-built entropy coder beat lossless WebP by only 3–6 points, at the cost of shipping a decoder. Version 1
therefore uses WebP alone. The parent residual mode saves another fifth but makes a deep link fetch every
ancestor first (about a third more transfer when a map opens zoomed in), so it is left for a later version.

Mean slope change from quantisation, the error a hillshade sees, was 0.74° at k = 0.05 and 0.32° at k = 0.02.
