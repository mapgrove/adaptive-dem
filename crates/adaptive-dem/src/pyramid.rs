//! Builds a tileset: samples the source at `maxzoom`, averages 2×2 down to `minzoom`, encodes every tile.

use crate::encoding::{Encoding, Params, TileCodec};
use crate::source::DemSource;
use crate::tile::{self, Bounds};
use crate::webp;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Debug)]
pub struct BuildOptions {
    pub minzoom: u8,
    pub maxzoom: u8,
    pub bounds: Bounds,
    pub encoding: Encoding,
    pub params: Params,
    /// libwebp lossless effort, 0..=9
    pub effort: u8,
    /// Decode every tile again and check the error bound.
    pub verify: bool,
}

pub trait TileSink: Send + Sync {
    fn put(&self, z: u8, x: u32, y: u32, data: &[u8]) -> Result<(), String>;
}

/// Writes `{root}/{z}/{x}/{y}.webp`.
pub struct DirSink {
    pub root: PathBuf,
}

impl TileSink for DirSink {
    fn put(&self, z: u8, x: u32, y: u32, data: &[u8]) -> Result<(), String> {
        let dir = self.root.join(format!("{z}/{x}"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(format!("{y}.webp"));
        std::fs::write(&path, data).map_err(|e| format!("{}: {e}", path.display()))
    }
}

#[derive(Debug, Default)]
pub struct Stats {
    pub tiles: AtomicU64,
    pub bytes: AtomicU64,
    /// Largest |decoded − source| seen, in units of eps (with `verify`), as f64 bits.
    pub worst_error_ratio: AtomicU64,
}

/// Encodes one tile of heights.
pub fn encode_tile(heights: &[f32], z: u8, y: u32, enc: Encoding, params: &Params, effort: u8) -> Result<Vec<u8>, String> {
    let codec = TileCodec::new(enc, params, z, y);
    let rgb = codec.encode(heights);
    webp::encode_lossless_rgb(&rgb, params.tile_size, params.tile_size, effort)
}

/// Decodes one tile to heights.
pub fn decode_tile(data: &[u8], z: u8, y: u32, enc: Encoding, params: &Params) -> Result<Vec<f32>, String> {
    let (rgb, w, h) = webp::decode_rgb(data)?;
    if w != params.tile_size || h != params.tile_size {
        return Err(format!("tile is {w}×{h}, tileset says {}", params.tile_size));
    }
    Ok(TileCodec::new(enc, params, z, y).decode(&rgb, 3))
}

fn downsample(children: [Option<Vec<f32>>; 4], size: usize) -> Vec<f32> {
    let half = size / 2;
    let mut out = vec![0f32; size * size];
    for (q, child) in children.iter().enumerate() {
        let Some(c) = child else { continue };
        let (ox, oy) = ((q % 2) * half, (q / 2) * half);
        for j in 0..half {
            for i in 0..half {
                let (sx, sy) = (2 * i, 2 * j);
                let v = (c[sy * size + sx] + c[sy * size + sx + 1] + c[(sy + 1) * size + sx] + c[(sy + 1) * size + sx + 1]) * 0.25;
                out[(oy + j) * size + ox + i] = v;
            }
        }
    }
    out
}

pub fn build(source: &dyn DemSource, opts: &BuildOptions, sink: &dyn TileSink, stats: &Stats) -> Result<(), String> {
    if opts.minzoom > opts.maxzoom {
        return Err("minzoom is greater than maxzoom".into());
    }
    use rayon::prelude::*;
    tile::tiles_in(opts.minzoom, &opts.bounds)
        .into_par_iter()
        .try_for_each(|(x, y)| node(source, opts, sink, stats, opts.minzoom, x, y).map(|_| ()))
}

fn node(source: &dyn DemSource, opts: &BuildOptions, sink: &dyn TileSink, stats: &Stats, z: u8, x: u32, y: u32) -> Result<Option<Vec<f32>>, String> {
    if !tile::intersects(&tile::tile_bounds(z, x, y), &opts.bounds) {
        return Ok(None);
    }
    let size = opts.params.tile_size;
    let grid = if z == opts.maxzoom {
        source.tile(z, x, y, size)
    } else {
        let kids = [(0, 0), (1, 0), (0, 1), (1, 1)];
        let res: Vec<Result<Option<Vec<f32>>, String>> = {
            use rayon::prelude::*;
            kids.par_iter().map(|&(dx, dy)| node(source, opts, sink, stats, z + 1, 2 * x + dx, 2 * y + dy)).collect()
        };
        let mut children: [Option<Vec<f32>>; 4] = Default::default();
        for (k, r) in res.into_iter().enumerate() {
            children[k] = r?;
        }
        if children.iter().all(|c| c.is_none()) {
            None
        } else {
            Some(downsample(children, size as usize))
        }
    };
    if let Some(g) = &grid {
        if z >= opts.minzoom {
            let data = encode_tile(g, z, y, opts.encoding, &opts.params, opts.effort)?;
            if opts.verify {
                let (rgb, _, _) = webp::decode_rgb(&data)?;
                let back = TileCodec::new(opts.encoding, &opts.params, z, y).decode_f64(&rgb, 3);
                let eps = opts.params.eps(z, y);
                let worst = g.iter().zip(&back).map(|(&a, b)| (a as f64 - b).abs() / eps).fold(0.0, f64::max);
                stats.worst_error_ratio.fetch_max(worst.to_bits(), Ordering::Relaxed);
            }
            sink.put(z, x, y, &data)?;
            stats.tiles.fetch_add(1, Ordering::Relaxed);
            stats.bytes.fetch_add(data.len() as u64, Ordering::Relaxed);
        }
    }
    Ok(grid)
}

/// TileJSON 3.0.0 for a built tileset.
pub fn tilejson(opts: &BuildOptions, tiles_url: &str, name: &str) -> serde_json::Value {
    serde_json::json!({
        "tilejson": "3.0.0",
        "name": name,
        "tiles": [tiles_url],
        "minzoom": opts.minzoom,
        "maxzoom": opts.maxzoom,
        "bounds": opts.bounds,
        "tileSize": opts.params.tile_size,
        "encoding": opts.encoding.name(),
        "adaptive_dem": {
            "version": 1,
            "base": opts.params.base,
            "k": opts.params.k,
            "eps_min": opts.params.eps_min,
            "tile_size": opts.params.tile_size,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A smooth synthetic mountain range.
    struct Synthetic;
    impl DemSource for Synthetic {
        fn tile(&self, z: u8, x: u32, y: u32, size: u32) -> Option<Vec<f32>> {
            let mut out = Vec::new();
            for j in 0..size {
                let la = tile::lat(tile::world_y(z, y, j, size));
                for i in 0..size {
                    let lo = tile::lon(tile::world_x(z, x, i, size));
                    out.push((2000.0 * (lo * 40.0).to_radians().sin() * (la * 30.0).to_radians().cos() + 1500.0) as f32);
                }
            }
            Some(out)
        }
    }

    struct MemSink(Mutex<Vec<(u8, u32, u32, Vec<u8>)>>);
    impl TileSink for MemSink {
        fn put(&self, z: u8, x: u32, y: u32, data: &[u8]) -> Result<(), String> {
            self.0.lock().unwrap().push((z, x, y, data.to_vec()));
            Ok(())
        }
    }

    #[test]
    fn builds_a_pyramid_within_the_error_bound() {
        for enc in [Encoding::Adaptive, Encoding::Terrarium, Encoding::Mapbox] {
            let opts = BuildOptions {
                minzoom: 8,
                maxzoom: 10,
                bounds: [7.5, 45.9, 7.9, 46.1],
                encoding: enc,
                params: Params { tile_size: 64, ..Params::default() },
                effort: 1,
                verify: true,
            };
            let sink = MemSink(Mutex::new(Vec::new()));
            let stats = Stats::default();
            build(&Synthetic, &opts, &sink, &stats).unwrap();
            let tiles = sink.0.lock().unwrap();
            let zooms: Vec<u8> = tiles.iter().map(|t| t.0).collect();
            assert!(zooms.contains(&8) && zooms.contains(&9) && zooms.contains(&10));
            let worst = f64::from_bits(stats.worst_error_ratio.load(Ordering::Relaxed));
            assert!(worst <= 1.0 + 1e-6, "{enc:?}: error {worst} eps");
        }
    }
}
