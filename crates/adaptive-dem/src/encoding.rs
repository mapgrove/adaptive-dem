//! The three pixel encodings of `docs/format.md` and the zoom-adaptive error bound.
//!
//! Every encoding stores a 24-bit integer `n = R·65536 + G·256 + B`; they differ only in what `n` means:
//! - `Adaptive`:  `h = base + n · step(z, y)`
//! - `Terrarium`: `h = n / 256 − 32768`        (snapped to a power-of-two multiple of 1/256 m)
//! - `Mapbox`:    `h = n · 0.1 − 10000`        (snapped to a power-of-two multiple of 0.1 m)

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub const EARTH_CIRCUMFERENCE: f64 = 40_075_016.686;
pub const MAX_N: u32 = (1 << 24) - 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Encoding {
    Adaptive,
    Terrarium,
    Mapbox,
}

impl Encoding {
    pub fn name(self) -> &'static str {
        match self {
            Encoding::Adaptive => "adaptive",
            Encoding::Terrarium => "terrarium",
            Encoding::Mapbox => "mapbox",
        }
    }
}

impl std::str::FromStr for Encoding {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "adaptive" => Ok(Encoding::Adaptive),
            "terrarium" => Ok(Encoding::Terrarium),
            "mapbox" => Ok(Encoding::Mapbox),
            _ => Err(format!("unknown encoding {s:?} (adaptive, terrarium or mapbox)")),
        }
    }
}

/// Tileset parameters: the `adaptive_dem` member of the TileJSON.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Params {
    /// Height of `n = 0` in the adaptive encoding, metres.
    pub base: f64,
    /// Allowed error as a fraction of a pixel's ground size.
    pub k: f64,
    /// Smallest allowed error, metres.
    pub eps_min: f64,
    /// Tile width and height in pixels.
    pub tile_size: u32,
}

impl Default for Params {
    fn default() -> Self {
        Params { base: -11000.0, k: 0.02, eps_min: 0.05, tile_size: 512 }
    }
}

impl Params {
    /// Metres per pixel at the centre row of tile row `y` at zoom `z`.
    pub fn ground_res(&self, z: u8, y: u32) -> f64 {
        let n = (1u64 << z) as f64;
        let t = PI * (1.0 - 2.0 * (y as f64 + 0.5) / n);
        EARTH_CIRCUMFERENCE / (self.tile_size as f64 * n * t.cosh())
    }

    /// The error bound in metres for tiles of row `y` at zoom `z`.
    pub fn eps(&self, z: u8, y: u32) -> f64 {
        (self.k * self.ground_res(z, y)).max(self.eps_min)
    }

    /// Metres per integer step of `n` for tiles of row `y` at zoom `z`.
    pub fn step(&self, enc: Encoding, z: u8, y: u32) -> f64 {
        let two_eps = 2.0 * self.eps(z, y);
        match enc {
            // largest binary32 value not above 2·eps, so step / 2 never exceeds eps
            Encoding::Adaptive => {
                let mut f = two_eps as f32;
                if f as f64 > two_eps {
                    f = f.next_down();
                }
                f as f64
            }
            Encoding::Terrarium | Encoding::Mapbox => {
                let unit = unit(enc);
                let mut s = unit;
                while s * 2.0 <= two_eps {
                    s *= 2.0;
                }
                s
            }
        }
    }
}

fn unit(enc: Encoding) -> f64 {
    match enc {
        Encoding::Terrarium => 1.0 / 256.0,
        Encoding::Mapbox => 0.1,
        Encoding::Adaptive => unreachable!(),
    }
}

/// Converts between heights and the 24-bit `n` of one tile.
#[derive(Clone, Copy, Debug)]
pub struct TileCodec {
    enc: Encoding,
    /// height = offset + n · scale
    offset: f64,
    scale: f64,
    /// compat encodings: n is a multiple of this
    snap: u32,
}

impl TileCodec {
    pub fn new(enc: Encoding, params: &Params, z: u8, y: u32) -> Self {
        let step = params.step(enc, z, y);
        match enc {
            Encoding::Adaptive => TileCodec { enc, offset: params.base, scale: step, snap: 1 },
            Encoding::Terrarium => TileCodec { enc, offset: -32768.0, scale: 1.0 / 256.0, snap: (step * 256.0).round() as u32 },
            Encoding::Mapbox => TileCodec { enc, offset: -10000.0, scale: 0.1, snap: (step / 0.1).round() as u32 },
        }
    }

    pub fn encoding(&self) -> Encoding {
        self.enc
    }

    /// Metres between neighbouring representable heights.
    pub fn step(&self) -> f64 {
        self.scale * self.snap as f64
    }

    pub fn to_n(&self, h: f32) -> u32 {
        let units = ((h as f64 - self.offset) / self.step()).round();
        let n = units.clamp(0.0, (MAX_N / self.snap) as f64) as u32;
        n * self.snap
    }

    pub fn to_height(&self, n: u32) -> f64 {
        self.offset + n as f64 * self.scale
    }

    /// Heights (row-major) to RGB bytes.
    pub fn encode(&self, heights: &[f32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(heights.len() * 3);
        for &h in heights {
            let n = self.to_n(h);
            out.extend_from_slice(&[(n >> 16) as u8, (n >> 8) as u8, n as u8]);
        }
        out
    }

    /// RGB or RGBA bytes to heights in full precision.
    pub fn decode_f64(&self, pixels: &[u8], channels: usize) -> Vec<f64> {
        pixels.chunks_exact(channels).map(|p| self.to_height((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32)).collect()
    }

    /// RGB or RGBA bytes to heights.
    pub fn decode(&self, pixels: &[u8], channels: usize) -> Vec<f32> {
        pixels
            .chunks_exact(channels)
            .map(|p| self.to_height((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32) as f32)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_bound_holds_for_every_encoding() {
        let p = Params::default();
        for enc in [Encoding::Adaptive, Encoding::Terrarium, Encoding::Mapbox] {
            for (z, y) in [(0u8, 0u32), (5, 10), (10, 400), (13, 2900), (16, 30000)] {
                let c = TileCodec::new(enc, &p, z, y);
                let eps = p.eps(z, y);
                for i in 0..2000 {
                    let h = -430.0 + i as f32 * 4.4321;
                    let back = c.decode_f64(&c.encode(&[h]), 3)[0];
                    assert!((back - h as f64).abs() <= eps + 1e-9, "{enc:?} z{z} y{y} h{h} back{back} eps{eps}");
                }
            }
        }
    }

    #[test]
    fn compat_steps_are_power_of_two_multiples() {
        let p = Params::default();
        for z in 0..18 {
            for enc in [Encoding::Terrarium, Encoding::Mapbox] {
                let c = TileCodec::new(enc, &p, z, 1 << z.saturating_sub(1));
                assert!(c.snap.is_power_of_two());
                assert!(c.step() <= 2.0 * p.eps(z, 1 << z.saturating_sub(1)) + 1e-9);
            }
        }
    }

    #[test]
    fn terrarium_layout_matches_the_standard_formula() {
        let c = TileCodec::new(Encoding::Terrarium, &Params::default(), 16, 1 << 15);
        for h in [-12.5f32, 0.0, 1234.25, 8848.0] {
            let px = c.encode(&[h]);
            let standard = px[0] as f64 * 256.0 + px[1] as f64 + px[2] as f64 / 256.0 - 32768.0;
            assert!((standard - h as f64).abs() <= c.step() / 2.0 + 1e-9);
        }
    }

    #[test]
    fn mapbox_layout_matches_the_standard_formula() {
        let c = TileCodec::new(Encoding::Mapbox, &Params::default(), 14, 1 << 13);
        for h in [-12.5f32, 0.0, 1234.25, 8848.0] {
            let px = c.encode(&[h]);
            let standard = -10000.0 + ((px[0] as u32) << 16 | (px[1] as u32) << 8 | px[2] as u32) as f64 * 0.1;
            assert!((standard - h as f64).abs() <= c.step() / 2.0 + 1e-6);
        }
    }
}
