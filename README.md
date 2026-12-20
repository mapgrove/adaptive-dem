# adaptive-dem

Elevation tiles for MapLibre GL JS and Mapbox GL JS at less than half the size of Terrain-RGB, with an error
bound you choose.

![3D terrain of the Matterhorn area from adaptive tiles](docs/media/matterhorn.jpg)

Terrain-RGB stores every height to 0.1 m at every zoom. A z8 pixel covers about 300 m of ground, so most of
those bits encode noise that no hillshade or 3D mesh can show, and lossless compression cannot drop them.
adaptive-dem rounds each tile's heights to a step tied to its pixel size, `eps = max(0.05 m, k × ground size)`,
and stores the result as lossless WebP. Every height stays within `eps` of the source.

| Matterhorn area, z8–12 | size | needs |
|---|---:|---|
| Terrain-RGB, 0.1 m everywhere | 11.2 MB (100%) | |
| `terrarium` encoding | 5.8 MB (52%) | nothing: plain Terrarium tiles |
| `adaptive` encoding | 4.7 MB (42%) | the plugin, 1 ms per tile |

[docs/tiles.md](docs/tiles.md) walks through a tile byte by byte and shows where the savings come from.
Measurements are in [docs/benchmark.md](docs/benchmark.md) and the specification in [docs/format.md](docs/format.md).

## Encodings

- **`terrarium`** and **`mapbox`** are ordinary Terrarium and Terrain-RGB tiles whose heights are rounded to
  power-of-two steps. Every map, server and tool that reads those formats reads them unchanged.
- **`adaptive`** uses the exact step for each zoom and latitude. It is smaller, and the plugin turns its pixels
  into Terrarium pixels before the map sees them.

## Make tiles

The CLI is in Rust: install it with `cargo install --path crates/adaptive-dem-cli`.

```sh
# from Terrarium PNG tiles (for example AWS Terrain Tiles, see demo/fetch_dem.mjs)
adaptive-dem build --terrarium dem/ --terrarium-zoom 13 --bounds 7.5,45.85,8.1,46.15 \
    --minzoom 0 --maxzoom 12 --out tiles/ --verify

# from GeoTIFFs in EPSG:4326, for example Copernicus DEM
adaptive-dem build --geotiff Copernicus_DSM_*.tif --maxzoom 12 --out tiles/
```

Tiles go to `tiles/{z}/{x}/{y}.webp`, 512 px by default, with a TileJSON at `tiles/tiles.json`. Options:

- `--encoding adaptive | terrarium | mapbox` (default `adaptive`).
- `--k` sets the error as a fraction of a pixel's ground size. The default 0.02 looks the same as the source
  even when a map overzooms the last level. 0.05 is about a quarter smaller, but flat ground can show faint
  contour-like bands when overzoomed.
- `--url` sets the tile URL written into the TileJSON. Maps resolve relative URLs differently, so for
  `terrarium` and `mapbox` tilesets read without the plugin give an absolute URL.
- `--effort 0–9` trades encoding time for size; `--verify` decodes every tile again and checks the bound.

A projected GeoTIFF needs `gdalwarp -t_srs EPSG:4326` first.

The Rust crate `adaptive-dem` does the same from code: implement `DemSource` for your data and pass a
`TileSink` to `build`.

## Show tiles

`terrarium` and `mapbox` tilesets need nothing: use them as a `raster-dem` source with that `encoding`.
For `adaptive` tilesets, install the npm package `adaptive-dem` and give the source an `adem://` URL.

### MapLibre GL JS 6

```js
import * as maplibregl from 'maplibre-gl';
import {installAdaptiveDem} from 'adaptive-dem';

installAdaptiveDem(maplibregl);
map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/tiles/tiles.json'});
map.setTerrain({source: 'dem'});
```

The plugin reads the encoding and its parameters from the TileJSON, and passes `terrarium` and `mapbox`
tilesets through untouched, so one `adem://` URL works for any of the three.

### Mapbox GL JS 3

```js
import {adaptiveDemTransformRequest} from 'adaptive-dem';

const map = new mapboxgl.Map({container, style, transformRequest: adaptiveDemTransformRequest()});
map.addSource('dem', {type: 'raster-dem', url: 'adem://https://example.com/tiles/tiles.json', encoding: 'terrarium'});
```

Mapbox has no protocol hook, so the plugin wraps `transformRequest` (pass your own as
`adaptiveDemTransformRequest({transformRequest})`). The source must say `encoding: 'terrarium'`.
**This path is covered by unit tests but not yet verified on a live Mapbox map.**

## Demo

```sh
demo/build.sh          # downloads 21 MB of AWS Terrain Tiles, builds three tilesets
node demo/serve.mjs    # then open http://localhost:8457/demo/
```

The page switches between Terrain-RGB, `terrarium` and `adaptive` tiles of the Matterhorn area and shows what
each view downloaded.

## Repository

- `crates/adaptive-dem`: encoder library (Rust).
- `crates/adaptive-dem-cli`: the `adaptive-dem` command.
- `js`: the npm package with the MapLibre and Mapbox plugins.
- `demo`: download script, build script and demo page.
- `docs`: format and measurements.

Elevation data in the demo: [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/) on AWS open data.

## License

BSD-3-Clause.
