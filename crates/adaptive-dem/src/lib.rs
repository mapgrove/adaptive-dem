//! Zoom-adaptive elevation tiles.
//!
//! An adaptive-dem tileset stores at each zoom level only the height precision its pixels can show
//! (`docs/format.md`). Tiles are lossless WebP in one of three encodings: the standard Terrarium and
//! Terrain-RGB ("mapbox") encodings, which any MapLibre or Mapbox map reads as they are, and the `adaptive`
//! encoding, which is smaller and needs the JavaScript plugin.
//!
//! ```no_run
//! use adaptive_dem::{build, BuildOptions, DirSink, Encoding, Params, Stats, TerrariumDir};
//! let source = TerrariumDir::new("terrarium", 12);
//! let opts = BuildOptions {
//!     minzoom: 0, maxzoom: 12, bounds: [5.9, 45.8, 10.5, 47.8],
//!     encoding: Encoding::Adaptive, params: Params::default(), effort: 6, verify: false,
//! };
//! build(&source, &opts, &DirSink { root: "out".into() }, &Stats::default()).unwrap();
//! ```

pub mod encoding;
pub mod pyramid;
pub mod source;
pub mod tile;
pub mod webp;

pub use encoding::{Encoding, Params, TileCodec};
pub use pyramid::{build, decode_tile, encode_tile, tilejson, BuildOptions, DirSink, Stats, TileSink};
pub use source::{DemSource, GeoRaster, GeoTiffSet, TerrariumDir};
