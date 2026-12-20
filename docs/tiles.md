# Inside an adaptive-dem tile

A walk through one tile, from file to metres, and why it is smaller than a Terrain-RGB tile of the same ground.
The normative rules are in [format.md](format.md); this page explains them. All numbers come from the demo
tilesets (`demo/build.sh`, default `k = 0.02`, 512-px tiles).

## 1. The file

A tile is a lossless WebP image at `{z}/{x}/{y}.webp` on the usual Web Mercator XYZ grid, 512 × 512 pixels by
default. There is no header, no border and no metadata in the file: three bytes per pixel, R, G and B, hold one
unsigned 24-bit integer.

```
n = R·65536 + G·256 + B        0 ≤ n < 16 777 216
```

The three encodings differ only in what `n` means:

| `encoding` | height in metres | unit of `n` |
|---|---|---|
| `mapbox` | `−10000 + n·0.1` | 0.1 m, fixed |
| `terrarium` | `n/256 − 32768` | 1/256 m, fixed |
| `adaptive` | `base + n·step(z, y)` | `step`, depends on zoom and tile row |

Pixel `(i, j)` of tile `(z, x, y)` stands for the square of ground whose centre is world pixel
`(x·512 + i + 0.5, y·512 + j + 0.5)` at zoom `z`. Tiles do not overlap; MapLibre and Mapbox take the edge
pixels they need for hillshading and terrain meshes from the neighbouring tiles.

## 2. One pixel, three ways

Pixel (70, 300) of tile 12/2135/1457, on the Matterhorn (45.98° N), in the three demo tilesets:

| tileset | R, G, B | `n` | height |
|---|---|---:|---|
| Terrain-RGB (`mapbox`, 0.1 m everywhere) | 2, 45, 244 | 142 836 | −10000 + 142836·0.1 = **4283.6 m** |
| `terrarium`, zoom-adaptive | 144, 187, 128 | 9 485 184 | 9485184/256 − 32768 = **4283.5 m** |
| `adaptive` | 0, 112, 102 | 28 774 | −11000 + 28774·0.53115183 = **4283.36 m** |

Each is within its own bound of the source: 0.05 m for Terrain-RGB, `eps = 0.27 m` for the other two. The adaptive value needs only 15 bits: its `n` counts
steps of 0.53 m up from −11000 m instead of 0.1-m steps, so R is 0 everywhere on Earth at this zoom.

## 3. The step

The step comes from the tile's zoom and row and three numbers of the tileset (`k`, `eps_min`, `tile_size`), so
every tile of a row shares it and a decoder computes it rather than reads it. For tile 12/2135/1457:

```
t    = π·(1 − 2·(1457 + 0.5)/2^12)         = 0.90582       tile-centre row (Mercator), latitude 45.98°
res  = 40075016.686 / (512 · 2^12 · cosh t) = 13.2788 m    ground size of one pixel
eps  = max(0.05, 0.02 · 13.2788)            = 0.265576 m   allowed error
step = f32↓(2 · eps)                        = 0.53115183   largest binary32 not above 0.531152
```

Rounding to the nearest step leaves an error of at most half a step, so `|decoded − source| ≤ step/2 ≤ eps`.
`step` is rounded down to a binary32 value so that JavaScript (`Math.fround`), Rust (`f32`) and GPU code all hold
the same number; rounding down rather than to nearest keeps `step/2 ≤ eps` exact.

How the step changes with zoom (latitude 46°, `k = 0.02`):

| zoom | pixel | eps | `adaptive` step | `terrarium` step | `mapbox` step |
|---:|---:|---:|---:|---:|---:|
| 0 | 78 km | 1 565 m | 3 131 m | 2 048 m | 1 638 m |
| 8 | 214 m | 4.28 m | 8.56 m | 8 m | 6.4 m |
| 10 | 53 m | 1.06 m | 2.13 m | 2 m | 1.6 m |
| 12 | 13 m | 0.27 m | 0.53 m | 0.5 m | 0.4 m |
| 14 | 3.3 m | 0.066 m | 0.13 m | 0.125 m | 0.1 m |
| 16 | 0.83 m | 0.05 m (floor) | 0.1 m | 0.0625 m | 0.1 m |

Each zoom level halves the pixel and so halves the step: one more bit per pixel per zoom level, which is what the
map can actually show. Terrain-RGB spends the 0.1-m step of the bottom row at every zoom.

The compatible encodings keep their fixed unit and round heights to a power-of-two number of units (`2^s · unit`,
the largest not above `2·eps`). Their step is never coarser than the adaptive step and can be up to twice as fine, so
they store up to one bit per pixel more than they need to.

Test vectors (`k = 0.02`, `eps_min = 0.05`, `tile_size = 512`), as binary32 bit patterns:

| z | y | step | bits |
|---:|---:|---|---|
| 0 | 0 | 3130.8606 | `0x4543adc5` |
| 8 | 91 | 8.5593777 | `0x4108f336` |
| 10 | 364 | 2.1257792 | `0x40080cc4` |
| 12 | 1457 | 0.53115183 | `0x3f07f991` |
| 14 | 5830 | 0.13280627 | `0x3e07fe5e` |
| 16 | 23320 | 0.099999994 | `0x3dcccccc` |

`js/test/fixtures/steps.json` has the full table both implementations are tested against.

## 4. Why the tile gets smaller

Lossless WebP predicts each pixel from pixels already decoded (left, above, and blends of them) and
entropy-codes what the prediction missed. What it costs is roughly the entropy of that miss, counted in units of
`n`. Rounding to a step `F` times larger divides every miss by `F`, which removes `log2 F` bits per pixel, and
nothing else can remove those bits: below the step they are measurement noise, and noise does not compress.

Tile 10/534/364 (fully covered, 53-m pixels):

| tileset | unit of `n` | entropy of horizontal difference | bits per pixel in WebP | tile |
|---|---:|---:|---:|---:|
| Terrain-RGB | 0.1 m | 9.90 bits | 9.04 | 289 KB |
| `terrarium` | 2 m | 5.59 bits | 3.98 | 127 KB |
| `adaptive` | 2.13 m | 5.50 bits | 3.56 | 114 KB |

The step grew 21×, `log2 21 = 4.4`, and the entropy fell by exactly 4.4 bits, from 9.9 to 5.5. In Terrain-RGB the
B byte of this tile is close to random (8.0 bits of difference entropy out of 8): that byte is the noise.

The rest of the gap between `terrarium` and `adaptive` is byte layout. WebP codes R, G and B with separate
predictors and separate entropy codes, so a value that moves across byte boundaries costs more than the same value
in one byte:

| tileset | difference entropy per channel, R / G / B | sum |
|---|---|---:|
| `terrarium`, step 2 m | 0.45 / 5.59 / 0.00 | 6.04 |
| `adaptive`, step 2.13 m | 0.00 / 0.25 / 5.50 | 5.75 |

`terrarium` with a 2-m step stores only even values in G (the 1-m digit), so G wraps every 128 steps and R
changes often; at a 0.5-m step the half-metre lands in B and the value is split over all three bytes. `adaptive`
counts steps, so the changing bits sit in B and G changes once every 256 steps. Over the whole demo area this is
the difference between 52% and 42% of Terrain-RGB.

## 5. Reading a tile

```js
function heights(rgb /* Uint8Array, 3 bytes per pixel */, z, y, tj /* the TileJSON's adaptive_dem */) {
    const n = 2 ** z, t = Math.PI * (1 - (2 * (y + 0.5)) / n);
    const res = 40075016.686 / (tj.tile_size * n * Math.cosh(t));
    const exact = 2 * Math.max(tj.eps_min, tj.k * res);
    let step = Math.fround(exact);
    if (step > exact) step = f32Down(step);   // round towards zero
    const out = new Float64Array(rgb.length / 3);
    for (let i = 0; i < out.length; i++) {
        out[i] = tj.base + (rgb[3 * i] * 65536 + rgb[3 * i + 1] * 256 + rgb[3 * i + 2]) * step;
    }
    return out;
}
```

`f32Down` steps a positive binary32 value one unit in the last place down; `js/src/params.ts` has it. The plugin does the same per
pixel and writes the result back as Terrarium (`round((h + 32768) · 256)`, adding at most 1/512 m), so the map's
own hillshade and terrain code see an ordinary Terrarium tile.

Writing a tile is the reverse: `n = clamp(round((h − base) / step), 0, 2^24 − 1)`.

## 6. Why these rules

- **No header.** A tile is just pixels, and the parameters are in the TileJSON, which a map loads once. There is
  nothing to parse, and any WebP decoder, including the browser's, reads the tile.
- **A fixed `base` of −11000 m.** It is below the deepest ocean (−10 935 m), so `n` is never negative. Because it
  is the same for every tile, neighbouring tiles agree on what `n` means without a per-tile offset.
- **24 bits.** `2^24 · step` is the range a tile can hold: 1 678 km at the smallest step (0.1 m), far more than
  the 20 km between ocean floor and Everest. Everything above the lowest bits is zero, and WebP stores constant
  bytes almost for free, so the unused range costs nothing.
- **One step per tile row.** Mercator pixels shrink towards the poles, so the step follows the tile's centre
  latitude. Inside a tile it does not change, and the bound in metres holds for every pixel. Relative to
  pixel size it drifts a little: pixel size varies by about `sin(lat) · 2π / 2^z` across a tile, 1.8% at z8 and
  0.1% at z12 at 46°, so the poleward pixels of a z8 tile get `k = 0.0202` rather than 0.02. Tiles in different
  rows have slightly different steps; each is within its own `eps` of the source, so there are no seams beyond
  that.
- **`eps_min = 0.05 m`.** Below this, sources are not accurate anyway (the best lidar DEMs are good to about
  0.1 m), and a floor keeps deep zoom levels from spending bits on noise. It makes the step 0.1 m, the same as
  Terrain-RGB, from about z15 on.
- **Lossless WebP in exact mode.** The error budget is spent once, in rounding, and is known exactly; a lossy codec
  would add error that cannot be bounded per pixel. Exact mode stops the encoder from changing pixels it considers
  invisible.
- **No nodata value.** `raster-dem` in MapLibre and Mapbox has none, so a value would only be read as a height.
  Areas without data are written as 0 m.
- **512 pixels.** A tile of 512 pixels has the same ground resolution at zoom `z` as a 256-px tile at `z + 1`, with
  a quarter of the requests and less edge overhead in compression. 256 works too: `tile_size` is in the TileJSON
  and in the step formula.

## 7. TileJSON members

| member | value | meaning |
|---|---|---|
| `tiles` | URL template | where the tiles are; relative URLs are resolved against the TileJSON's URL |
| `encoding` | `adaptive`, `terrarium` or `mapbox` | how to read `n`; MapLibre reads this member itself |
| `minzoom`, `maxzoom`, `bounds` | as in TileJSON 3.0.0 | |
| `adaptive_dem.version` | `1` | format version; readers reject versions they do not know |
| `adaptive_dem.base` | metres, default −11000 | height of `n = 0` (adaptive only) |
| `adaptive_dem.k` | default 0.02 | allowed error as a fraction of a pixel's ground size |
| `adaptive_dem.eps_min` | metres, default 0.05 | smallest allowed error |
| `adaptive_dem.tile_size` | 256 or 512 | tile width in pixels; the step depends on it |
