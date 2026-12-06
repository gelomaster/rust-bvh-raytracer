//! Benchmark harness: render time vs. thread count and triangle count.
//!
//! For every scene, the single-threaded `render` is run once as the
//! reference image. Then `render_tiled` is timed for each thread count
//! (median of several runs) and its output is compared pixel-for-pixel
//! against the reference.

use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::time::{Duration, Instant};

use glam::{Mat4, Vec3};

use crate::camera::Camera;
use crate::film::Film;
use crate::light::PointLight;
use crate::material::Material;
use crate::mesh_gen::uv_sphere_with_triangles;
use crate::obj_reader::load_obj;
use crate::plane::Plane;
use crate::polymesh::PolyMesh;
use crate::render::{render, render_tiled};
use crate::scene::Scene;
use crate::shape::Shape;

pub struct BenchConfig {
    pub width: u32,
    pub height: u32,
    pub threads: Vec<usize>,
    pub triangle_counts: Vec<usize>,
    pub obj_files: Vec<String>,
    pub runs: usize,
    pub tile_size: u32,
    pub csv_path: String,
    pub save_images: bool,
}

pub struct BenchRow {
    pub scene: String,
    pub triangles: usize,
    pub threads: usize,
    pub median: Duration,
    pub speedup: f64,
    pub matches_reference: bool,
}

fn mesh_material() -> Material {
    Material::new(Vec3::new(0.75, 0.12, 0.10), Vec3::splat(0.5), 48.0)
}

/// Uniformly scales and centers a loaded mesh so it fits a unit box sitting
/// on the ground plane, whatever units the OBJ was authored in.
fn fit_obj(path: &str) -> Result<PolyMesh, Box<dyn Error>> {
    let mesh = load_obj(path, Mat4::IDENTITY, mesh_material())?;

    let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
    for &v in mesh.vertices() {
        lo = lo.min(v);
        hi = hi.max(v);
    }

    let size = (hi - lo).max_element().max(1e-6);
    let center = (lo + hi) * 0.5;
    let scale = 2.0 / size;

    // Center in x/z, put the lowest point on y = -1 (the ground plane).
    let transform = Mat4::from_translation(Vec3::new(0.0, -1.0 + (center.y - lo.y) * scale, 0.0))
        * Mat4::from_scale(Vec3::splat(scale))
        * Mat4::from_translation(-center);

    Ok(PolyMesh::new(
        mesh.vertices().to_vec(),
        mesh.normals().to_vec(),
        mesh.triangles().to_vec(),
        transform,
        mesh_material(),
    ))
}

/// Same lights, ground plane and camera for every benchmark scene,
/// so only the mesh (triangle count) changes between rows.
fn bench_scene(mesh: PolyMesh) -> Scene {
    let mut scene = Scene::new(Vec3::new(0.05, 0.05, 0.07));
    scene.add_shape(mesh);
    scene.add_shape(Plane::new(
        Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)),
        Material::lambert(Vec3::splat(0.6)),
    ));
    scene.add_light(PointLight::new(Vec3::new(-3.0, 4.0, 4.0), Vec3::ONE, 0.85));
    scene.add_light(PointLight::new(
        Vec3::new(4.0, 2.0, 2.0),
        Vec3::new(0.6, 0.7, 1.0),
        0.25,
    ));
    scene
}

fn bench_camera(width: u32, height: u32) -> Camera {
    Camera::new(
        Vec3::new(0.0, 0.6, 4.2),
        Vec3::new(0.0, -0.1, 0.0),
        Vec3::Y,
        width as f32 / height as f32,
        45.0,
    )
}

fn median(mut times: Vec<Duration>) -> Duration {
    times.sort();
    times[times.len() / 2]
}

pub fn run(config: &BenchConfig) -> Result<Vec<BenchRow>, Box<dyn Error>> {
    let mut scenes: Vec<(String, PolyMesh)> = Vec::new();
    for &n in &config.triangle_counts {
        scenes.push((
            format!("sphere_{n}"),
            uv_sphere_with_triangles(n, Mat4::IDENTITY, mesh_material()),
        ));
    }
    for path in &config.obj_files {
        let name = std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.clone());
        scenes.push((name, fit_obj(path)?));
    }

    let camera = bench_camera(config.width, config.height);
    let mut rows = Vec::new();

    println!(
        "Benchmark: {}x{}, tile {}px, median of {} run(s), machine has {} logical cores",
        config.width,
        config.height,
        config.tile_size,
        config.runs,
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
    );

    for (name, mesh) in scenes {
        let triangles = mesh.triangles().len();
        let brute_mesh = PolyMesh::new(
            mesh.vertices().to_vec(),
            mesh.normals().to_vec(),
            mesh.triangles().to_vec(),
            mesh.transform(),
            mesh_material(),
        )
        .without_bvh();

        let brute_scene = bench_scene(brute_mesh);
        let scene = bench_scene(mesh);

        println!("\n== {name}: {triangles} triangles ==");

        // Reference image from the original single-threaded renderer.
        let mut reference = Film::new(config.width, config.height);
        let start = Instant::now();
        render(&camera, &scene, &mut reference);
        let serial_time = start.elapsed();
        println!(
            "  serial reference      {:>9.3} s",
            serial_time.as_secs_f64()
        );

        if config.save_images {
            reference.save(format!("bench_{name}.png"))?;
        }

        let mut one_thread_time = None;

        for &threads in &config.threads {
            let mut times = Vec::new();
            let mut matches = true;
            let mut brute_times = Vec::new();
            let mut bvh_diff_pixels = 0;

            for _ in 0..config.runs.max(1) {
                let mut film = Film::new(config.width, config.height);
                let start = Instant::now();
                render_tiled(&camera, &scene, &mut film, threads, config.tile_size);
                times.push(start.elapsed());
                matches &= film.diff_count(&reference) == 0;
                let mut brute_film = Film::new(config.width, config.height);
                let start = Instant::now();
                render_tiled(
                    &camera,
                    &brute_scene,
                    &mut brute_film,
                    threads,
                    config.tile_size,
                );
                brute_times.push(start.elapsed());

                bvh_diff_pixels = bvh_diff_pixels.max(film.diff_count(&brute_film));
            }

            let med = median(times);
            let brute_med = median(brute_times);
            let bvh_speedup = brute_med.as_secs_f64() / med.as_secs_f64();

            println!(
                "  {threads} thread(s): brute force {:.3} s, BVH {:.3} s, \
     BVH speedup {:.2}x, {bvh_diff_pixels} differing pixels",
                brute_med.as_secs_f64(),
                med.as_secs_f64(),
                bvh_speedup,
            );
            // Speedup is relative to the tiled renderer on 1 thread if that
            // was measured, otherwise to the serial reference.
            let base = *one_thread_time.get_or_insert(if threads == 1 { med } else { serial_time });
            let speedup = base.as_secs_f64() / med.as_secs_f64();

            println!(
                "  {threads:>2} thread(s)          {:>9.3} s   speedup {speedup:>5.2}x   {}",
                med.as_secs_f64(),
                if matches {
                    "image matches"
                } else {
                    "IMAGE DIFFERS"
                },
            );

            rows.push(BenchRow {
                scene: name.clone(),
                triangles,
                threads,
                median: med,
                speedup,
                matches_reference: matches,
            });
        }
    }

    let mut csv = File::create(&config.csv_path)?;
    writeln!(
        csv,
        "scene,triangles,threads,width,height,tile_size,median_seconds,speedup,matches_reference"
    )?;
    for r in &rows {
        writeln!(
            csv,
            "{},{},{},{},{},{},{:.6},{:.3},{}",
            r.scene,
            r.triangles,
            r.threads,
            config.width,
            config.height,
            config.tile_size,
            r.median.as_secs_f64(),
            r.speedup,
            r.matches_reference,
        )?;
    }
    println!("\nWrote {}", config.csv_path);

    Ok(rows)
}
