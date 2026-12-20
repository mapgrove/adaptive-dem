//! Elevation sources: where the heights of an output tile come from.

use crate::tile::{self, Bounds};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub trait DemSource: Send + Sync {
    /// Heights in metres at the `size × size` pixel centres of tile `(z, x, y)`, row-major, or `None` when the
    /// source has no data anywhere in the tile.
    fn tile(&self, z: u8, x: u32, y: u32, size: u32) -> Option<Vec<f32>>;

    /// Area covered, if known.
    fn bounds(&self) -> Option<Bounds> {
        None
    }
}

fn bilinear(grid: &[f32], w: usize, h: usize, gx: f64, gy: f64) -> f32 {
    let gx = gx.clamp(0.0, (w - 1) as f64);
    let gy = gy.clamp(0.0, (h - 1) as f64);
    let (x0, y0) = (gx.floor() as usize, gy.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = ((gx - x0 as f64) as f32, (gy - y0 as f64) as f32);
    let top = grid[y0 * w + x0] * (1.0 - fx) + grid[y0 * w + x1] * fx;
    let bot = grid[y1 * w + x0] * (1.0 - fx) + grid[y1 * w + x1] * fx;
    top * (1.0 - fy) + bot * fy
}

// ---------------------------------------------------------------------------------------------------------

/// A folder of 256-pixel Terrarium PNG tiles `{zoom}/{x}/{y}.png` at one zoom, such as a download of the
/// AWS open "elevation-tiles-prod/terrarium" set.
pub struct TerrariumDir {
    root: PathBuf,
    zoom: u8,
    cache: Mutex<HashMap<(u32, u32), Option<Arc<Vec<f32>>>>>,
}

const CACHE_LIMIT: usize = 2048;

impl TerrariumDir {
    pub fn new(root: impl Into<PathBuf>, zoom: u8) -> Self {
        TerrariumDir { root: root.into(), zoom, cache: Mutex::new(HashMap::new()) }
    }

    fn load(&self, x: u32, y: u32) -> Option<Arc<Vec<f32>>> {
        if let Some(t) = self.cache.lock().unwrap().get(&(x, y)) {
            return t.clone();
        }
        let t = read_terrarium_png(&self.root.join(format!("{}/{x}/{y}.png", self.zoom))).map(Arc::new);
        let mut c = self.cache.lock().unwrap();
        if c.len() >= CACHE_LIMIT {
            c.clear();
        }
        c.insert((x, y), t.clone());
        t
    }
}

pub fn read_terrarium_png(path: &Path) -> Option<Vec<f32>> {
    let file = std::fs::File::open(path).ok()?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(file));
    dec.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    let ch = info.color_type.samples();
    if ch < 3 || info.width != 256 || info.height != 256 {
        return None;
    }
    Some(
        buf[..info.buffer_size()]
            .chunks_exact(ch)
            .map(|p| p[0] as f32 * 256.0 + p[1] as f32 + p[2] as f32 / 256.0 - 32768.0)
            .collect(),
    )
}

impl DemSource for TerrariumDir {
    fn tile(&self, z: u8, x: u32, y: u32, size: u32) -> Option<Vec<f32>> {
        let n_src = 1u32 << self.zoom;
        let world = 256.0 * n_src as f64; // source pixels around the world
        // source pixel coordinate (pixel centres at integers) of output pixel i
        let gx = |i: u32| tile::world_x(z, x, i, size) * world - 0.5;
        let gy = |j: u32| tile::world_y(z, y, j, size) * world - 0.5;
        let clamp_t = |v: f64| (v / 256.0).floor().clamp(0.0, (n_src - 1) as f64) as u32;
        let (tx0, tx1) = (clamp_t(gx(0).floor()), clamp_t(gx(size - 1).floor() + 1.0));
        let (ty0, ty1) = (clamp_t(gy(0).floor()), clamp_t(gy(size - 1).floor() + 1.0));
        // mosaic of the source tiles this output tile touches
        let (mw, mh) = (((tx1 - tx0 + 1) * 256) as usize, ((ty1 - ty0 + 1) * 256) as usize);
        let mut mosaic = vec![0f32; mw * mh];
        let mut any = false;
        for ty in ty0..=ty1 {
            for tx in tx0..=tx1 {
                if let Some(t) = self.load(tx, ty) {
                    any = true;
                    let (ox, oy) = (((tx - tx0) * 256) as usize, ((ty - ty0) * 256) as usize);
                    for r in 0..256 {
                        mosaic[(oy + r) * mw + ox..(oy + r) * mw + ox + 256].copy_from_slice(&t[r * 256..(r + 1) * 256]);
                    }
                }
            }
        }
        if !any {
            return None;
        }
        let (bx, by) = ((tx0 * 256) as f64, (ty0 * 256) as f64);
        let xs: Vec<f64> = (0..size).map(|i| gx(i) - bx).collect();
        let mut out = Vec::with_capacity((size * size) as usize);
        for j in 0..size {
            let my = gy(j) - by;
            for &mx in &xs {
                out.push(bilinear(&mosaic, mw, mh, mx, my));
            }
        }
        Some(out)
    }
}

// ---------------------------------------------------------------------------------------------------------

/// One single-band GeoTIFF in geographic coordinates (EPSG:4326), such as a Copernicus DEM tile.
pub struct GeoRaster {
    pub width: usize,
    pub height: usize,
    pub data: Vec<f32>,
    /// Longitude of the west edge and latitude of the north edge of pixel (0, 0).
    pub west: f64,
    pub north: f64,
    /// Pixel size in degrees.
    pub dlon: f64,
    pub dlat: f64,
    pub nodata: Option<f32>,
}

impl GeoRaster {
    pub fn bounds(&self) -> Bounds {
        [self.west, self.north - self.dlat * self.height as f64, self.west + self.dlon * self.width as f64, self.north]
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        use tiff::decoder::{Decoder, DecodingResult};
        use tiff::tags::Tag;
        let err = |e: tiff::TiffError| format!("{}: {e}", path.display());
        let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut dec = Decoder::new(std::io::BufReader::new(file)).map_err(err)?;
        let (w, h) = dec.dimensions().map_err(err)?;
        let scale = dec.get_tag_f64_vec(Tag::ModelPixelScaleTag).map_err(|_| format!("{}: no ModelPixelScale tag (not a GeoTIFF?)", path.display()))?;
        let tie = dec.get_tag_f64_vec(Tag::ModelTiepointTag).map_err(|_| format!("{}: no ModelTiepoint tag", path.display()))?;
        let keys = dec.get_tag_u16_vec(Tag::GeoKeyDirectoryTag).unwrap_or_default();
        let key = |id: u16| keys.chunks_exact(4).skip(1).find(|k| k[0] == id && k[1] == 0).map(|k| k[3]);
        if key(1024).is_some_and(|m| m != 2) || key(3072).is_some() {
            return Err(format!("{}: only geographic (EPSG:4326) GeoTIFFs are supported; reproject first, e.g. gdalwarp -t_srs EPSG:4326", path.display()));
        }
        if let Some(gcs) = key(2048) {
            if gcs != 4326 {
                return Err(format!("{}: geographic CRS EPSG:{gcs} is not supported, only EPSG:4326", path.display()));
            }
        }
        let pixel_is_point = key(1025) == Some(2);
        let nodata = match dec.find_tag(Tag::GdalNodata) {
            Ok(Some(v)) => v.into_string().ok().and_then(|s| s.trim().trim_end_matches('\0').parse::<f64>().ok()).map(|v| v as f32),
            _ => None,
        };
        let data: Vec<f32> = match dec.read_image().map_err(err)? {
            DecodingResult::F32(v) => v,
            DecodingResult::F64(v) => v.into_iter().map(|x| x as f32).collect(),
            DecodingResult::I16(v) => v.into_iter().map(f32::from).collect(),
            DecodingResult::U16(v) => v.into_iter().map(f32::from).collect(),
            DecodingResult::I32(v) => v.into_iter().map(|x| x as f32).collect(),
            DecodingResult::U8(v) => v.into_iter().map(f32::from).collect(),
            _ => return Err(format!("{}: unsupported sample type", path.display())),
        };
        if data.len() != (w * h) as usize {
            return Err(format!("{}: expected one band, found {} samples per pixel", path.display(), data.len() / (w * h) as usize));
        }
        let (dlon, dlat) = (scale[0], scale[1]);
        // tiepoint: raster (i, j) -> model (x, y)
        let (mut west, mut north) = (tie[3] - tie[0] * dlon, tie[4] + tie[1] * dlat);
        if pixel_is_point {
            west -= dlon / 2.0;
            north += dlat / 2.0;
        }
        Ok(GeoRaster { width: w as usize, height: h as usize, data, west, north, dlon, dlat, nodata })
    }

    /// Bilinear height at a point, `None` outside the raster or where a neighbour is nodata.
    fn sample(&self, lon: f64, lat: f64) -> Option<f32> {
        let gx = (lon - self.west) / self.dlon - 0.5;
        let gy = (self.north - lat) / self.dlat - 0.5;
        if gx < -0.5 || gy < -0.5 || gx > self.width as f64 - 0.5 || gy > self.height as f64 - 0.5 {
            return None;
        }
        let v = bilinear(&self.data, self.width, self.height, gx, gy);
        match self.nodata {
            Some(nd) => {
                // any nodata neighbour: fall back to the nearest pixel, or none
                let (cx, cy) = (gx.round().clamp(0.0, (self.width - 1) as f64) as usize, gy.round().clamp(0.0, (self.height - 1) as f64) as usize);
                let (x0, y0) = (gx.floor().max(0.0) as usize, gy.floor().max(0.0) as usize);
                let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
                let bad = [(x0, y0), (x1, y0), (x0, y1), (x1, y1)].iter().any(|&(x, y)| self.data[y * self.width + x] == nd);
                if !bad {
                    Some(v)
                } else {
                    let c = self.data[cy * self.width + cx];
                    (c != nd).then_some(c)
                }
            }
            None => Some(v),
        }
    }
}

/// Several geographic GeoTIFFs used as one source; where they overlap the first listed wins.
pub struct GeoTiffSet {
    rasters: Vec<GeoRaster>,
}

impl GeoTiffSet {
    pub fn open(paths: &[PathBuf]) -> Result<Self, String> {
        Ok(GeoTiffSet { rasters: paths.iter().map(|p| GeoRaster::open(p)).collect::<Result<_, _>>()? })
    }
    pub fn from_rasters(rasters: Vec<GeoRaster>) -> Self {
        GeoTiffSet { rasters }
    }
}

impl DemSource for GeoTiffSet {
    fn tile(&self, z: u8, x: u32, y: u32, size: u32) -> Option<Vec<f32>> {
        let tb = tile::tile_bounds(z, x, y);
        let rs: Vec<&GeoRaster> = self.rasters.iter().filter(|r| tile::intersects(&r.bounds(), &tb)).collect();
        if rs.is_empty() {
            return None;
        }
        let lons: Vec<f64> = (0..size).map(|i| tile::lon(tile::world_x(z, x, i, size))).collect();
        let mut out = Vec::with_capacity((size * size) as usize);
        let mut any = false;
        for j in 0..size {
            let la = tile::lat(tile::world_y(z, y, j, size));
            for &lo in &lons {
                let v = rs.iter().find_map(|r| r.sample(lo, la));
                any |= v.is_some();
                out.push(v.unwrap_or(0.0));
            }
        }
        any.then_some(out)
    }

    fn bounds(&self) -> Option<Bounds> {
        self.rasters.iter().map(|r| r.bounds()).reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn geotiff_sampling_follows_the_georeference() {
        // 1°×1° raster over 7..8°E, 46..47°N whose height is 1000·lon + lat
        let n = 120;
        let d = 1.0 / n as f64;
        let data = (0..n * n)
            .map(|k| {
                let (i, j) = (k % n, k / n);
                let lon = 7.0 + (i as f64 + 0.5) * d;
                let lat = 47.0 - (j as f64 + 0.5) * d;
                (1000.0 * lon + lat) as f32
            })
            .collect();
        let set = GeoTiffSet::from_rasters(vec![GeoRaster { width: n, height: n, data, west: 7.0, north: 47.0, dlon: d, dlat: d, nodata: None }]);
        let (z, x, y) = (12u8, 2131u32, 1452u32);
        let t = set.tile(z, x, y, 64).expect("tile inside raster");
        for (i, j) in [(0u32, 0u32), (31, 40), (63, 63)] {
            let lon = tile::lon(tile::world_x(z, x, i, 64));
            let lat = tile::lat(tile::world_y(z, y, j, 64));
            let expect = 1000.0 * lon + lat;
            assert!((t[(j * 64 + i) as usize] as f64 - expect).abs() < 0.5, "{} vs {expect}", t[(j * 64 + i) as usize]);
        }
        assert!(set.tile(12, 0, 0, 64).is_none());
    }
}
