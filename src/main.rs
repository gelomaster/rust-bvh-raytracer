mod bench;
mod camera;
mod film;
mod garage;
#[cfg(feature = "viewer")]
mod viewer;
mod light;
mod material;
mod mesh_gen;
mod obj_reader;
mod plane;
mod polymesh;
mod ray;
mod render;
mod scene;
mod shape;
mod texture;
mod triangle;
mod aabb;
mod bvh;

use std::error::Error;
use std::time::Instant;

use glam::Vec3;

use film::Film;
use render::render_tiled;

const DEFAULT_TILE: u32 = 32;

const USAGE: &str = "\
Usage:
  renderer bench [--threads 1,2,4,8] [--tris 1000,5000,10000]
                 [--obj a.obj,b.obj] [--size 400x300] [--runs 3]
                 [--tile 32] [--csv bench_results.csv] [--save] [--brute-max 20000]
      Time the tiled renderer for each thread count on each scene and check
      that every image matches the single-threaded reference.
      --tris makes tessellated-sphere scenes with those triangle counts.
      --obj adds OBJ models (e.g. the car meshes), auto-scaled to fit.
      --save writes the reference image of each scene as bench_<scene>.png.
      Each scene is also rendered brute force (no BVH) and compared with the
      BVH image. Above --brute-max triangles the brute-force timing is
      skipped and the comparison runs on a 64x48 image instead.

  renderer garage [--threads N] [--tile PX] [--size 1280x720]
                  [--detail full|10000|50000] [--out garage.png]
                  [--eye X,Y,Z --target X,Y,Z --fov DEG] [--spp 16] [--fast] [--no-bvh]
      Render the hero image: both cars in the garage. --detail picks the
      model folder under models/<car>/ (default full, the original cars;
      10000 and 50000 are simplified copies).
      --spp sets rays per pixel for antialiasing and soft shadows (rounded
      down to a square: 1, 4, 9, 16, 25...). --fast renders the quick
      preview look (1 ray per pixel, hard shadows, no reflections).
      --no-bvh tests every triangle (brute force), for before/after timing;
      use it with --fast --detail 10000 or it takes hours.
      --eye/--target/--fov set the camera (the explore viewer prints these).
      With no command, renderer runs `garage`.

  renderer explore [--size 960x540] [--detail full] [--threads N]
      Interactive garage viewer. Fly the camera around with WASD + mouse,
      stop moving to let the image sharpen, press P to print the camera as
      a garage command (also saved to camera.txt), Enter to save a PNG.

Always build with --release, e.g.  cargo run --release -- bench";

/// Tiny `--flag value` parser so we do not need an extra dependency.
struct Args {
    command: String,
    flags: Vec<(String, Option<String>)>,
}

impl Args {
    fn parse() -> Result<Self, String> {
        let mut raw = std::env::args().skip(1).peekable();
        let command = match raw.peek() {
            Some(a) if !a.starts_with("--") => raw.next().unwrap(),
            _ => "garage".to_string(),
        };

        let mut flags = Vec::new();
        while let Some(flag) = raw.next() {
            if !flag.starts_with("--") {
                return Err(format!("Unexpected argument: {flag}"));
            }
            let value = match raw.peek() {
                Some(v) if !v.starts_with("--") => raw.next(),
                _ => None,
            };
            flags.push((flag[2..].to_string(), value));
        }

        Ok(Self { command, flags })
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.flags
            .iter()
            .find(|(f, _)| f == name)
            .map(|(_, v)| v.as_deref().unwrap_or(""))
    }

    fn has(&self, name: &str) -> bool {
        self.get(name).is_some()
    }

    fn list<T: std::str::FromStr>(&self, name: &str, default: Vec<T>) -> Result<Vec<T>, String> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => v
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.trim().replace('_', "").parse::<T>().map_err(|_| format!("Bad value for --{name}: {s}")))
                .collect(),
        }
    }

    fn one<T: std::str::FromStr>(&self, name: &str, default: T) -> Result<T, String> {
        match self.get(name) {
            None => Ok(default),
            Some(v) => v.parse().map_err(|_| format!("Bad value for --{name}: {v}")),
        }
    }
}

fn all_cores() -> usize {
    std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
}

fn parse_vec3(value: Option<&str>, default: Vec3, name: &str) -> Result<Vec3, String> {
    let Some(text) = value else { return Ok(default) };
    let parts: Vec<f32> = text
        .split(',')
        .map(|p| p.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .map_err(|_| format!("--{name} must look like 1.0,2.0,3.0"))?;
    match parts.as_slice() {
        [x, y, z] => Ok(Vec3::new(*x, *y, *z)),
        _ => Err(format!("--{name} must have 3 numbers")),
    }
}

fn parse_size(args: &Args, default: (u32, u32)) -> Result<(u32, u32), Box<dyn Error>> {
    match args.get("size") {
        None => Ok(default),
        Some(s) => {
            let (w, h) = s.split_once('x').ok_or("--size must look like 1280x720")?;
            Ok((w.parse()?, h.parse()?))
        }
    }
}

#[cfg(feature = "viewer")]
fn run_explore(args: &Args) -> Result<(), Box<dyn Error>> {
    let (width, height) = parse_size(args, (960, 540))?;
    viewer::run(viewer::ViewerConfig {
        width: width as usize,
        height: height as usize,
        threads: args.one("threads", all_cores())?,
        detail: args.one("detail", "full".to_string())?,
    })
}

#[cfg(not(feature = "viewer"))]
fn run_explore(_args: &Args) -> Result<(), Box<dyn Error>> {
    Err("This build has no viewer. Build with the default features (the minifb window).".into())
}

fn run_garage(args: &Args) -> Result<(), Box<dyn Error>> {
    let threads = args.one("threads", all_cores())?;
    let tile = args.one("tile", DEFAULT_TILE)?;
    let detail = args.one("detail", "full".to_string())?;
    let out = args.one("out", "garage.png".to_string())?;
    let (width, height) = parse_size(args, (1280, 720))?;

    let mode = if args.has("no-bvh") { garage::MeshMode::BruteForce } else { garage::MeshMode::Bvh };
    let (mut scene, info) = garage::make_garage_scene(&detail, mode)?;
    scene.settings.samples_per_pixel = args.one("spp", scene.settings.samples_per_pixel)?;
    if args.has("fast") {
        // The old look: one ray per pixel, hard point lights, no reflections.
        scene.settings = scene::RenderSettings::default();
        for light in &mut scene.lights {
            light.edge_u = Vec3::ZERO;
            light.edge_v = Vec3::ZERO;
        }
    }
    let eye = parse_vec3(args.get("eye"), garage::DEFAULT_EYE, "eye")?;
    let target = parse_vec3(args.get("target"), garage::DEFAULT_TARGET, "target")?;
    let fov = args.one("fov", garage::DEFAULT_FOV)?;
    let camera = garage::garage_camera(width, height, eye, target, fov);
    println!(
        "Garage scene: {} car triangles + {} prop triangles, {} lights, {} rays/pixel",
        info.car_triangles,
        info.prop_triangles,
        scene.lights.len(),
        scene.settings.samples_per_pixel
    );

    let mut film = Film::new(width, height);
    println!("Rendering {width}x{height} on {threads} thread(s), {tile}px tiles...");
    let start = Instant::now();
    render_tiled(&camera, &scene, &mut film, threads, tile);
    println!("Render time: {:.3} s", start.elapsed().as_secs_f64());

    film.save(&out)?;
    println!("Saved {out}");
    Ok(())
}

fn run_bench(args: &Args) -> Result<(), Box<dyn Error>> {
    let (width, height) = match args.get("size") {
        None => (400, 300),
        Some(s) => {
            let (w, h) = s.split_once('x').ok_or("--size must look like 640x480")?;
            (w.parse()?, h.parse()?)
        }
    };

    let obj_files: Vec<String> = args.list("obj", Vec::new())?;
    // If only OBJ files are given, skip the default sphere scenes.
    let default_tris = if obj_files.is_empty() { vec![1_000, 5_000, 10_000] } else { Vec::new() };

    let config = bench::BenchConfig {
        width,
        height,
        threads: args.list("threads", vec![1, 2, 4, 8])?,
        triangle_counts: args.list("tris", default_tris)?,
        obj_files,
        runs: args.one("runs", 3)?,
        tile_size: args.one("tile", DEFAULT_TILE)?,
        csv_path: args.one("csv", "bench_results.csv".to_string())?,
        save_images: args.has("save"),
        brute_max: args.one("brute-max", 20_000)?,
    };

    let rows = bench::run(&config)?;
    if rows.iter().any(|r| !r.matches_reference) {
        return Err("A tiled render did not match the single-threaded reference".into());
    }
    if rows.iter().any(|r| r.bvh_vs_brute_diff != 0) {
        return Err("A BVH render did not match the brute-force render".into());
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("Error: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let args = Args::parse().map_err(|e| format!("{e}\n\n{USAGE}"))?;

    match args.command.as_str() {
        "bench" => run_bench(&args),
        "garage" => run_garage(&args),
        "explore" => run_explore(&args),
        "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("Unknown command: {other}\n\n{USAGE}").into()),
    }
}
