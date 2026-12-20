//! Web Mercator XYZ tile geometry.

use std::f64::consts::PI;

/// West, south, east, north in degrees.
pub type Bounds = [f64; 4];

pub const MAX_LAT: f64 = 85.051_128_779_806_59;

/// Normalised Mercator x (0 at 180°W, 1 at 180°E) of pixel centre `i` in column `x` at zoom `z`.
pub fn world_x(z: u8, x: u32, i: u32, size: u32) -> f64 {
    (x as f64 * size as f64 + i as f64 + 0.5) / (size as f64 * (1u64 << z) as f64)
}

/// Normalised Mercator y (0 at the north edge, 1 at the south edge).
pub fn world_y(z: u8, y: u32, j: u32, size: u32) -> f64 {
    world_x(z, y, j, size)
}

pub fn lon(wx: f64) -> f64 {
    wx * 360.0 - 180.0
}

pub fn lat(wy: f64) -> f64 {
    (PI * (1.0 - 2.0 * wy)).sinh().atan().to_degrees()
}

pub fn wx_of(lon: f64) -> f64 {
    (lon + 180.0) / 360.0
}

pub fn wy_of(lat: f64) -> f64 {
    let lat = lat.clamp(-MAX_LAT, MAX_LAT).to_radians();
    (1.0 - (lat.tan() + 1.0 / lat.cos()).ln() / PI) / 2.0
}

pub fn tile_bounds(z: u8, x: u32, y: u32) -> Bounds {
    let n = (1u64 << z) as f64;
    [lon(x as f64 / n), lat((y + 1) as f64 / n), lon((x + 1) as f64 / n), lat(y as f64 / n)]
}

pub fn intersects(a: &Bounds, b: &Bounds) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// All tiles at zoom `z` that intersect `bounds`.
pub fn tiles_in(z: u8, bounds: &Bounds) -> Vec<(u32, u32)> {
    let n = 1u64 << z;
    let max = (n - 1) as f64;
    let x0 = (wx_of(bounds[0]) * n as f64).floor().clamp(0.0, max) as u32;
    let x1 = (wx_of(bounds[2]) * n as f64).ceil().clamp(1.0, n as f64) as u32 - 1;
    let y0 = (wy_of(bounds[3]) * n as f64).floor().clamp(0.0, max) as u32;
    let y1 = (wy_of(bounds[1]) * n as f64).ceil().clamp(1.0, n as f64) as u32 - 1;
    let mut out = Vec::new();
    for y in y0..=y1 {
        for x in x0..=x1 {
            if intersects(&tile_bounds(z, x, y), bounds) {
                out.push((x, y));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lat_and_wy_are_inverse() {
        for l in [-80.0, -45.0, 0.0, 12.5, 60.0, 85.0] {
            assert!((lat(wy_of(l)) - l).abs() < 1e-9);
        }
    }

    #[test]
    fn tiles_in_finds_the_tile_of_a_point() {
        // Zermatt is in z10 tile 534/364
        let b = [7.74, 46.0, 7.76, 46.02];
        assert_eq!(tiles_in(10, &b), vec![(534, 364)]);
    }
}
