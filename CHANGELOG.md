# Changelog

## 0.1.0 (2026-12-20)

- Tile format version 1 (docs/format.md): `adaptive` encoding plus zoom-adaptive `terrarium` and `mapbox`
  encodings that existing readers load unchanged.
- Rust crate `adaptive-dem` and CLI `adaptive-dem build | inspect | steps`; sources: Terrarium PNG tile folders
  and EPSG:4326 GeoTIFFs.
- npm package `adaptive-dem`: `installAdaptiveDem(maplibregl)` for MapLibre GL JS 6.x and
  `adaptiveDemTransformRequest()` for Mapbox GL JS 3.x (the Mapbox path is not yet verified on a live map).
- Demo of the Matterhorn area comparing Terrain-RGB with both new encodings.
