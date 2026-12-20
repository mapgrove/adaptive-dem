# adaptive-dem tile format, version 1

adaptive-dem tiles are ordinary lossless WebP images on the Web Mercator `{z}/{x}/{y}` grid. What is new is
how finely each zoom level stores height: a tile keeps only the precision its pixels can show, so low zoom levels
stop spending bytes on centimetres nobody can see. [tiles.md](tiles.md) explains this specification with a
worked example.

There are three encodings. Two are the encodings MapLibre GL JS and Mapbox GL JS already read; only `adaptive`
needs the plugin.

| `encoding` | Pixel to metres | Reader |
|---|---|---|
| `terrarium` | `R·256 + G + B/256 − 32768` | any Terrarium reader, no plugin |
| `mapbox` | `−10000 + (R·65536 + G·256 + B)·0.1` | any Terrain-RGB reader, no plugin |
| `adaptive` | `base + (R·65536 + G·256 + B)·step(z, y)` | the adaptive-dem plugin |

## Tiles

- Web Mercator (EPSG:3857), XYZ scheme (`y` grows southwards), `tile_size` pixels square (256 or 512).
- No border: a tile holds exactly its own pixels, as Mapbox and MapLibre expect for `raster-dem`. Pixel `(i, j)`
  of tile `(z, x, y)` covers the square whose centre is at world pixel `(x·T + i + 0.5, y·T + j + 0.5)` at zoom `z`.
- Lossless WebP (VP8L), RGB. Encoders should use exact mode, so that no colour of any pixel is changed.
  An alpha channel, if present, is ignored.
- There is no nodata value in version 1. Encoders write 0 m where they have no data.

## Error bound

Every pixel's height is within `eps(z, y)` metres of the source height (before the encoding's own rounding):

```
t        = π · (1 − 2·(y + 0.5) / 2^z)          # tile centre row, Mercator
res      = 40075016.686 / (T · 2^z · cosh(t))   # metres per pixel at the tile centre (cosh(t) = 1/cos(lat))
eps      = max(eps_min, k · res)
```

`k` is the error allowed as a fraction of a pixel's ground size and `eps_min` is a floor in metres. The defaults
are `k = 0.02` and `eps_min = 0.05`. Slope computed from neighbouring pixels then changes by at most about
`atan(k)` (1.1° for `k = 0.02`), and on average far less (0.3° in the measurements in `docs/benchmark.md`).
With `k = 0.05` tiles are about a quarter smaller, but hillshading of flat ground can show faint contour-like bands
when a map overzooms the deepest level.

## `adaptive` encoding

```
step = f32↓(2 · eps)                # the largest IEEE-754 binary32 value not above 2·eps
Q    = R·65536 + G·256 + B          # 0 ≤ Q < 2^24
h    = base + Q · step              # metres
```

- `base` is a constant of the tileset (default −11000 m), so a tile carries no header and no per-tile metadata:
  a decoder needs only `z`, `y` and the tileset parameters.
- The encoder writes `Q = clamp(round((h − base) / step), 0, 2^24 − 1)`, so `|h_decoded − h| ≤ step / 2 ≤ eps`
  wherever the source lies in range.
- `step` depends on the tile row because Mercator pixels shrink towards the poles. Implementations compute it in
  binary64 and round once to binary32, towards zero. Different `cosh` implementations can, rarely, land on neighbouring
  binary32 values; the decoded height then differs by less than `Q · 2^−23 · step`, under 1 mm for any height on
  Earth, so the error bound above still holds to within that.

## `terrarium` and `mapbox` encodings (compatible)

These are the standard encodings. The encoder only snaps each height to a step that is a power-of-two multiple of
the encoding's unit, which keeps the low bits of every pixel constant so that WebP compresses them away:

```
unit = 1/256 m (terrarium) or 0.1 m (mapbox)
s    = max(0, floor(log2(2 · eps / unit)))
step = unit · 2^s                    # ≤ 2·eps
v    = round((h + offset) / step) · step      # offset = 32768 (terrarium) or 10000 (mapbox)
```

The result is a valid Terrarium or Terrain-RGB tile; readers need not know it was snapped. Because `step` is
rounded down to a power of two, the error is at most `eps` and usually smaller.

## TileJSON

A tileset is described by [TileJSON 3.0.0](https://github.com/mapbox/tilejson-spec/tree/master/3.0.0) with two
extra members:

```json
{
  "tilejson": "3.0.0",
  "tiles": ["https://example.com/dem/{z}/{x}/{y}.webp"],
  "minzoom": 0,
  "maxzoom": 12,
  "bounds": [5.9, 45.8, 10.5, 47.8],
  "encoding": "adaptive",
  "adaptive_dem": {"version": 1, "base": -11000, "k": 0.02, "eps_min": 0.05, "tile_size": 512}
}
```

`encoding` is the member MapLibre already reads from TileJSON, so a `terrarium` or `mapbox` tileset can be used
as a plain `raster-dem` source. `adaptive_dem` is required for `adaptive` and informative for the other two.

## Reserved for later versions

- A parent-residual mode: a tile stores the difference from its parent tile upsampled 2×, and the decoder adds the
  parent back. It was about 15% smaller than `adaptive` in our measurements, but a client then needs every
  ancestor tile, which costs more than it saves when a map opens directly at a high zoom.
