use adaptive_dem::{build, decode_tile, tilejson, BuildOptions, DemSource, DirSink, Encoding, GeoTiffSet, Params, Stats, TerrariumDir};
use anyhow::{anyhow, bail, Context, Result};
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Instant;

#[derive(Parser)]
#[command(name = "adaptive-dem", version, about = "Build zoom-adaptive elevation tilesets (lossless WebP).")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Build a tileset from a DEM.
    Build(BuildArgs),
    /// Print the heights a tile holds.
    Inspect {
        /// The .webp tile
        tile: PathBuf,
        /// TileJSON of the tileset (gives encoding and parameters)
        #[arg(long)]
        tilejson: PathBuf,
        #[arg(long)]
        z: u8,
        #[arg(long)]
        y: u32,
    },
    /// Print the step table used to check other implementations (JSON).
    Steps,
}

#[derive(clap::Args)]
struct BuildArgs {
    /// Folder of 256-px Terrarium PNG tiles laid out {z}/{x}/{y}.png at --terrarium-zoom
    #[arg(long, conflicts_with = "geotiff", requires = "terrarium_zoom")]
    terrarium: Option<PathBuf>,
    #[arg(long)]
    terrarium_zoom: Option<u8>,
    /// Single-band GeoTIFF(s) in EPSG:4326, e.g. Copernicus DEM tiles (repeat the option for several)
    #[arg(long, num_args = 1..)]
    geotiff: Vec<PathBuf>,
    /// Output folder; tiles go to {out}/{z}/{x}/{y}.webp and the TileJSON to {out}/tiles.json
    #[arg(long)]
    out: PathBuf,
    #[arg(long, default_value_t = 0)]
    minzoom: u8,
    #[arg(long)]
    maxzoom: u8,
    /// west,south,east,north in degrees (default: the GeoTIFFs' extent)
    #[arg(long, value_delimiter = ',', allow_hyphen_values = true)]
    bounds: Option<Vec<f64>>,
    /// adaptive (smallest, needs the plugin), terrarium or mapbox (read by any map as they are)
    #[arg(long, default_value = "adaptive")]
    encoding: Encoding,
    /// Allowed error as a fraction of a pixel's ground size. 0.02 looks like the source even when overzoomed;
    /// 0.05 is about a quarter smaller but can show faint contour-like bands on flat ground when overzoomed
    #[arg(long, default_value_t = 0.02)]
    k: f64,
    /// Smallest allowed error in metres
    #[arg(long, default_value_t = 0.05)]
    eps_min: f64,
    #[arg(long, default_value_t = 512)]
    tile_size: u32,
    /// libwebp lossless effort 0 (fast) to 9 (smallest)
    #[arg(long, default_value_t = 6)]
    effort: u8,
    /// Decode every tile again and check the error bound
    #[arg(long)]
    verify: bool,
    /// Tile URL template written to the TileJSON (relative URLs are resolved against the TileJSON's URL)
    #[arg(long, default_value = "{z}/{x}/{y}.webp")]
    url: String,
    #[arg(long, default_value = "adaptive-dem")]
    name: String,
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::Build(a) => run_build(a),
        Cmd::Inspect { tile, tilejson, z, y } => inspect(tile, tilejson, z, y),
        Cmd::Steps => {
            println!("{}", serde_json::to_string_pretty(&steps_table())?);
            Ok(())
        }
    }
}

fn run_build(a: BuildArgs) -> Result<()> {
    if ![256, 512].contains(&a.tile_size) {
        bail!("--tile-size must be 256 or 512");
    }
    let source: Box<dyn DemSource> = if let Some(dir) = &a.terrarium {
        Box::new(TerrariumDir::new(dir, a.terrarium_zoom.unwrap()))
    } else if !a.geotiff.is_empty() {
        Box::new(GeoTiffSet::open(&a.geotiff).map_err(|e| anyhow!(e))?)
    } else {
        bail!("give a source: --terrarium DIR --terrarium-zoom Z, or --geotiff FILE...");
    };
    let bounds: [f64; 4] = match &a.bounds {
        Some(b) if b.len() == 4 && b[0] < b[2] && b[1] < b[3] => [b[0], b[1], b[2], b[3]],
        Some(_) => bail!("--bounds takes west,south,east,north with west < east and south < north"),
        None => source.bounds().ok_or_else(|| anyhow!("--bounds is required for this source"))?,
    };
    let opts = BuildOptions {
        minzoom: a.minzoom,
        maxzoom: a.maxzoom,
        bounds,
        encoding: a.encoding,
        params: Params { k: a.k, eps_min: a.eps_min, tile_size: a.tile_size, ..Params::default() },
        effort: a.effort,
        verify: a.verify,
    };
    std::fs::create_dir_all(&a.out).with_context(|| a.out.display().to_string())?;
    let stats = Stats::default();
    let t = Instant::now();
    build(source.as_ref(), &opts, &DirSink { root: a.out.clone() }, &stats).map_err(|e| anyhow!(e))?;
    let tj = tilejson(&opts, &a.url, &a.name);
    std::fs::write(a.out.join("tiles.json"), serde_json::to_string_pretty(&tj)? + "\n")?;
    let (n, bytes) = (stats.tiles.load(Ordering::Relaxed), stats.bytes.load(Ordering::Relaxed));
    eprintln!(
        "{n} tiles, {:.1} MB ({:.1} KB/tile) in {:.1} s, encoding {}",
        bytes as f64 / 1e6,
        if n > 0 { bytes as f64 / n as f64 / 1024.0 } else { 0.0 },
        t.elapsed().as_secs_f64(),
        a.encoding.name()
    );
    if a.verify {
        let worst = f64::from_bits(stats.worst_error_ratio.load(Ordering::Relaxed));
        eprintln!("verify: largest error {worst:.3} × eps");
        if worst > 1.0 + 1e-6 {
            bail!("error bound exceeded");
        }
    }
    Ok(())
}

fn inspect(tile: PathBuf, tilejson: PathBuf, z: u8, y: u32) -> Result<()> {
    let tj: serde_json::Value = serde_json::from_slice(&std::fs::read(&tilejson)?)?;
    let enc: Encoding = tj["encoding"].as_str().unwrap_or("mapbox").parse().map_err(|e: String| anyhow!(e))?;
    let params: Params = match tj.get("adaptive_dem") {
        Some(p) => serde_json::from_value(p.clone())?,
        None => Params { tile_size: tj["tileSize"].as_u64().unwrap_or(512) as u32, ..Params::default() },
    };
    let h = decode_tile(&std::fs::read(&tile)?, z, y, enc, &params).map_err(|e| anyhow!(e))?;
    let (mn, mx) = h.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let mean = h.iter().map(|&v| v as f64).sum::<f64>() / h.len() as f64;
    println!("encoding  {}", enc.name());
    println!("eps       {:.4} m", params.eps(z, y));
    println!("step      {:.4} m", params.step(enc, z, y));
    println!("heights   min {mn:.2}  max {mx:.2}  mean {mean:.2} m");
    Ok(())
}

fn steps_table() -> serde_json::Value {
    let params = Params::default();
    let mut rows = Vec::new();
    for z in 0u8..=20 {
        let n = 1u64 << z;
        let mut ys: Vec<u32> = vec![0, (n / 7) as u32, (n / 3) as u32, (n / 2) as u32, (n - 1) as u32];
        ys.dedup();
        for y in ys {
            for tile_size in [256u32, 512] {
                let p = Params { tile_size, ..params };
                rows.push(serde_json::json!({
                    "z": z, "y": y, "tile_size": tile_size,
                    "adaptive": p.step(Encoding::Adaptive, z, y),
                    "terrarium": p.step(Encoding::Terrarium, z, y),
                    "mapbox": p.step(Encoding::Mapbox, z, y),
                }));
            }
        }
    }
    serde_json::json!({"params": params, "steps": rows})
}
