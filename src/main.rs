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
mod sphere;
mod texture;
mod triangle;
mod aabb;
mod bvh;

use std::error::Error;
use std::time::Instant;

use glam::{Mat4, Vec3};

use camera::Camera;
use film::Film;
use light::PointLight;
use material::Material;
use render::render_tiled;
use scene::Scene;
use sphere::Sphere;
use texture::Texture;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 768;
const DEFAULT_TILE: u32 = 32;

const USAGE: &str = "\
Usage:
  renderer earth [--threads N] [--tile PX]
      Render the textured Earth scene from the earlier assignment (needs
      earth-map.jpg in the current folder) with N threads (default: all cores).
      With no command, renderer runs `garage`.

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
  renderer heatmap [--no-bvh] [--detail full] [--size 1280x720] [--out heatmap.png]
      Render the hero image: both cars in the garage. --detail picks the
      model folder under models/<car>/ (default full, the original cars;
      10000 and 50000 are simplified copies).
      --spp sets rays per pixel for antialiasing and soft shadows (rounded
      down to a square: 1, 4, 9, 16, 25...). --fast renders the quick
      preview look (1 ray per pixel, hard shadows, no reflections).
      --no-bvh tests every triangle (brute force), for before/after timing;
      use it with --fast --detail 10000 or it takes hours.
      --eye/--target/--fov set the camera (the explore viewer prints these).

  renderer explore [--size 960x540] [--detail full] [--threads N]
      Interactive garage viewer. Fly the camera around with WASD + mouse,
      stop moving to let the image sharpen, press P to print the camera as
      a garage command (also saved to camera.txt), Enter to save a PNG.

Always build with --release, e.g.  cargo run --release -- bench";

fn make_scene() -> Scene {
    // Black space background. Stars are generated in render.rs.
    let mut scene = Scene::new(Vec3::ZERO);

    // Load the Earth texture provided with the assignment.
    let earth_texture =
        Texture::load("earth-map.jpg").expect("Could not load earth-map.jpg");
    let earth_texture_id = scene.add_texture(earth_texture);

    // The texture supplies the diffuse color.
    // Specular remains separate for the Phong highlight.
    let earth_material = Material::new(
        Vec3::ONE,
        Vec3::new(0.28, 0.28, 0.28),
        36.0,
    );

    let earth = Sphere::new(
        Mat4::from_scale(Vec3::splat(1.4)),
        earth_material,
    )
    .with_texture(earth_texture_id);

    scene.add_shape(earth);

    // Main white key light from the upper-left/front.
    scene.add_light(PointLight::new(
        Vec3::new(-3.2, 3.0, 4.5),
        Vec3::ONE,
        0.82,
    ));

    // Soft cool fill from the right/front.
    // This keeps the night-side edge readable without flattening the sphere.
    scene.add_light(PointLight::new(
        Vec3::new(4.0, 0.8, 3.0),
        Vec3::new(0.55, 0.68, 1.0),
        0.20,
    ));

    scene
}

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

fn run_earth(args: &Args) -> Result<(), Box<dyn Error>> {
    let threads = args.one("threads", all_cores())?;
    let tile = args.one("tile", DEFAULT_TILE)?;

    let scene = make_scene();
    let aspect = WIDTH as f32 / HEIGHT as f32;

    // Slightly farther back than the test render so the starfield is visible.
    let camera = Camera::new(
        Vec3::new(0.0, 0.1, 5.5),
        Vec3::ZERO,
        Vec3::Y,
        aspect,
        38.0,
    );

    let mut film = Film::new(WIDTH, HEIGHT);

    println!("Rendering final textured Earth scene on {threads} thread(s), {tile}px tiles...");
    let start = Instant::now();
    render_tiled(&camera, &scene, &mut film, threads, tile);
    println!("Render time: {:.3} s", start.elapsed().as_secs_f64());

    film.save("earth_final.png")?;
    println!("Saved earth_final.png");

    Ok(())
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

/// Cost heatmap: for each pixel, how many ray-triangle tests the camera ray
/// needs, with the BVH or brute force (`--no-bvh`). Same camera as `garage`.
/// Colors use a log scale from 1 to 1,000,000 tests so both images compare.
fn run_heatmap(args: &Args) -> Result<(), Box<dyn Error>> {
    let detail = args.one("detail", "full".to_string())?;
    let out = args.one("out", "heatmap.png".to_string())?;
    let (width, height) = parse_size(args, (1280, 720))?;
    let mode = if args.has("no-bvh") { garage::MeshMode::BruteForce } else { garage::MeshMode::Bvh };
    let (scene, info) = garage::make_garage_scene(&detail, mode)?;
    let camera = garage::garage_camera(width, height, garage::DEFAULT_EYE, garage::DEFAULT_TARGET, garage::DEFAULT_FOV);

    let mut film = Film::new(width, height);
    let (mut total, mut most, mut least) = (0u64, 0u64, u64::MAX);
    for y in 0..height {
        for x in 0..width {
            let s = (x as f32 + 0.5) / width as f32;
            let t = 1.0 - (y as f32 + 0.5) / height as f32;
            let ray = camera.ray(s, t);
            let tests: u64 = scene.shapes.iter().map(|shape| shape.triangle_tests(&ray)).sum();
            total += tests;
            most = most.max(tests);
            least = least.min(tests);
            film.set_pixel(x, y, heat_color(tests));
        }
    }
    println!(
        "{} triangles: ray-triangle tests per camera ray: mean {:.0}, min {least}, max {most}",
        info.car_triangles + info.prop_triangles,
        total as f64 / (width * height) as f64
    );
    film.save(&out)?;
    println!("Saved {out}");
    Ok(())
}

/// Log-scale color for a test count: 1 test is near black, 1,000,000 is
/// bright yellow, through red and orange (one warm ramp).
fn heat_color(tests: u64) -> image::Rgb<u8> {
    let f = ((tests.max(1) as f32).log10() / 6.0).clamp(0.0, 1.0);
    let stops = [(0.0, [12.0, 10.0, 20.0]), (0.35, [120.0, 28.0, 60.0]), (0.65, [230.0, 90.0, 40.0]), (1.0, [255.0, 235.0, 120.0])];
    let mut c = stops[stops.len() - 1].1;
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if f <= b {
            let k = (f - a) / (b - a);
            c = [0, 1, 2].map(|i| ca[i] + (cb[i] - ca[i]) * k);
            break;
        }
    }
    image::Rgb(c.map(|v| v.round() as u8))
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
        "earth" => run_earth(&args),
        "bench" => run_bench(&args),
        "garage" => run_garage(&args),
        "heatmap" => run_heatmap(&args),
        "explore" => run_explore(&args),
        "help" => {
            println!("{USAGE}");
            Ok(())
        }
        other => Err(format!("Unknown command: {other}\n\n{USAGE}").into()),
    }
}
