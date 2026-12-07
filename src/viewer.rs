//! Interactive garage viewer (`renderer explore`).
//!
//! While the camera moves, each frame is ray traced at low resolution with no
//! shadows (same materials, glass and reflections as the hero render), then
//! scaled up with big pixels (the pixel size adapts so a frame takes about
//! 60 ms). When the camera stops, a background thread sharpens the image:
//!
//!   1. half resolution, soft shadows, reflections, glass, ambient occlusion
//!   2. full resolution, one jittered ray per pixel per pass, averaged; after
//!      `samples_per_pixel` passes (16) it matches the `garage` render
//!
//! Moving again cancels the refinement (checked per tile) and goes back to
//! fast frames. Tiles are rendered in parallel with rayon, like `render_tiled`.
//!
//! The viewer uses `garage::make_preview_scene`, which wraps every mesh in
//! one bounding box test. The hero render and benchmarks do not, so they stay
//! brute force for the BVH comparison.

use std::error::Error;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use glam::Vec3;
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use rayon::prelude::*;

use crate::camera::Camera;
use crate::garage;
use crate::render::{display_color, make_tiles, radiance_with, Rng};
use crate::scene::{RenderSettings, Scene};

pub struct ViewerConfig {
    pub width: usize,
    pub height: usize,
    pub threads: usize,
    /// Car model folder ("10000", "50000", "full").
    pub detail: String,
}

/// How long the camera must be still before refinement starts.
const SETTLE_TIME: Duration = Duration::from_millis(150);
/// Target time for one fast frame; the fast-frame pixel size adapts to it.
const FAST_FRAME_BUDGET: f64 = 0.06;

const MOVE_SPEED: f32 = 2.0; // meters per second
const TURN_SPEED: f32 = 1.4; // radians per second (arrow keys)
const MOUSE_SENSITIVITY: f32 = 0.004; // radians per pixel of drag

// ---- Fly camera ------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
struct FlyCamera {
    position: Vec3,
    /// 0 looks down -z (toward the back wall), positive turns right.
    yaw: f32,
    pitch: f32,
    fov: f32,
}

impl FlyCamera {
    fn looking_at(eye: Vec3, target: Vec3, fov: f32) -> Self {
        let d = (target - eye).normalize();
        Self { position: eye, yaw: d.x.atan2(-d.z), pitch: d.y.clamp(-1.0, 1.0).asin(), fov }
    }

    fn forward(&self) -> Vec3 {
        Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
    }

    /// Forward direction flattened onto the floor, for walking.
    fn walk_forward(&self) -> Vec3 {
        Vec3::new(self.yaw.sin(), 0.0, -self.yaw.cos())
    }

    fn right(&self) -> Vec3 {
        Vec3::new(self.yaw.cos(), 0.0, self.yaw.sin())
    }

    fn target(&self) -> Vec3 {
        self.position + self.forward() * 3.0
    }

    fn camera(&self, aspect: f32) -> Camera {
        Camera::new(self.position, self.target(), Vec3::Y, aspect, self.fov)
    }

    fn garage_command(&self) -> String {
        let (e, t) = (self.position, self.target());
        format!(
            "cargo run --release -- garage --eye {:.3},{:.3},{:.3} --target {:.3},{:.3},{:.3} --fov {:.1}",
            e.x, e.y, e.z, t.x, t.y, t.z, self.fov
        )
    }
}

// ---- Shared state between the window loop and the refine thread -----------

struct Shared {
    width: usize,
    height: usize,
    /// What the window shows, 0x00RRGGBB per pixel, window resolution.
    display: Mutex<Vec<u32>>,
    /// Bumped every time the camera changes. Work for an older generation
    /// stops at the next tile and never writes to the display.
    generation: AtomicU64,
    /// Refinement status for the title bar: 0 idle/moving, 1-2 pass running, 3 done.
    stage: AtomicUsize,
    tiles_done: AtomicUsize,
    tiles_total: AtomicUsize,
    /// Rays per pixel averaged so far in the full-resolution pass.
    samples: AtomicUsize,
    samples_total: AtomicUsize,
}

/// What a pass traces for each pixel.
#[derive(Clone, Copy)]
enum PassKind {
    /// One ray through the block center with the given settings, shown as is.
    Single,
    /// One jittered ray per pixel (sample number `k`), added to the running
    /// average in the accumulation buffer, so the image gets less noisy with
    /// every pass. This converges to the same look as the `garage` render.
    Accumulate(u32),
}

struct Pass<'a> {
    scene: &'a Scene,
    settings: RenderSettings,
    /// Each traced pixel covers `block` x `block` window pixels.
    block: usize,
    kind: PassKind,
}

/// Traces one pass into the shared display. Returns false if the camera
/// moved before the pass finished. `accum` holds the running sum of linear
/// colors for `Accumulate` passes (window resolution).
fn render_pass(
    shared: &Shared,
    pool: &rayon::ThreadPool,
    cam: &FlyCamera,
    pass: &Pass,
    accum: Option<&Mutex<Vec<Vec3>>>,
    generation: u64,
) -> bool {
    let (w, h) = (shared.width, shared.height);
    let rw = w.div_ceil(pass.block);
    let rh = h.div_ceil(pass.block);
    let camera = cam.camera(w as f32 / h as f32);
    let tiles = make_tiles(rw as u32, rh as u32, 16);

    shared.tiles_done.store(0, Ordering::Relaxed);
    shared.tiles_total.store(tiles.len(), Ordering::Relaxed);

    pool.install(|| {
        tiles.par_iter().for_each(|tile| {
            if shared.generation.load(Ordering::Acquire) != generation {
                return;
            }

            let mut colors = Vec::with_capacity((tile.width * tile.height) as usize);
            for y in tile.y0..tile.y0 + tile.height {
                for x in tile.x0..tile.x0 + tile.width {
                    let (jx, jy, mut rng) = match pass.kind {
                        PassKind::Single => (0.5, 0.5, Rng::for_pixel(x, y)),
                        PassKind::Accumulate(k) => {
                            let mut rng = Rng::for_sample(x, y, k);
                            let (jx, jy) = if k == 0 { (0.5, 0.5) } else { (rng.next_f32(), rng.next_f32()) };
                            (jx, jy, rng)
                        }
                    };
                    // Sample inside the block in window coordinates so coarse
                    // and fine passes line up.
                    let cx = (x as f32 + jx) * pass.block as f32;
                    let cy = (y as f32 + jy) * pass.block as f32;
                    let ray = camera.ray(cx / w as f32, 1.0 - cy / h as f32);
                    colors.push(radiance_with(&ray, pass.scene, &pass.settings, 0, &mut rng));
                }
            }

            // Running average for accumulation passes.
            if let (Some(accum), PassKind::Accumulate(k)) = (accum, pass.kind) {
                let mut sum = accum.lock().unwrap();
                let mut i = 0;
                for y in tile.y0..tile.y0 + tile.height {
                    for x in tile.x0..tile.x0 + tile.width {
                        let idx = y as usize * w + x as usize;
                        if k == 0 {
                            sum[idx] = colors[i];
                        } else {
                            sum[idx] += colors[i];
                        }
                        colors[i] = sum[idx] / (k + 1) as f32;
                        i += 1;
                    }
                }
            }

            let mut display = shared.display.lock().unwrap();
            if shared.generation.load(Ordering::Acquire) != generation {
                return;
            }
            let mut i = 0;
            for y in tile.y0..tile.y0 + tile.height {
                for x in tile.x0..tile.x0 + tile.width {
                    let rgb = display_color(pass.scene, colors[i]).0;
                    let c = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32;
                    i += 1;
                    let (px, py) = (x as usize * pass.block, y as usize * pass.block);
                    for dy in 0..pass.block.min(h - py) {
                        let row = (py + dy) * w;
                        display[row + px..row + (px + pass.block).min(w)].fill(c);
                    }
                }
            }
            drop(display);
            shared.tiles_done.fetch_add(1, Ordering::Relaxed);
        })
    });

    shared.generation.load(Ordering::Acquire) == generation
}

/// Cheap settings for frames while the camera moves: no shadows or ambient
/// occlusion, one reflection / glass bounce. Colors and glass match the
/// final render.
fn moving_settings(scene: &Scene) -> RenderSettings {
    RenderSettings { shadows: false, ao_samples: 0, max_depth: 1, light_samples: 1, ..scene.settings }
}

// ---- Main loop -------------------------------------------------------------

pub fn run(config: ViewerConfig) -> Result<(), Box<dyn Error>> {
    let (w, h) = (config.width.max(64), config.height.max(64));

    println!("Loading the garage with the {} cars...", config.detail);
    let (scene, info) = garage::make_preview_scene(&config.detail)?;
    println!("Cars: {} triangles", info.car_triangles);
    print_controls();

    let scene = Arc::new(scene);
    let pool = Arc::new(rayon::ThreadPoolBuilder::new().num_threads(config.threads.max(1)).build()?);

    let shared = Arc::new(Shared {
        width: w,
        height: h,
        display: Mutex::new(vec![0; w * h]),
        generation: AtomicU64::new(0),
        stage: AtomicUsize::new(0),
        tiles_done: AtomicUsize::new(0),
        tiles_total: AtomicUsize::new(1),
        samples: AtomicUsize::new(0),
        samples_total: AtomicUsize::new(1),
    });

    // Refine thread: waits for "camera stopped" jobs and sharpens the image.
    let (jobs, job_rx) = mpsc::channel::<(FlyCamera, u64)>();
    {
        let (shared, pool, scene) = (shared.clone(), pool.clone(), scene.clone());
        thread::spawn(move || {
            while let Ok(mut job) = job_rx.recv() {
                // Skip to the newest job if several queued up.
                while let Ok(newer) = job_rx.try_recv() {
                    job = newer;
                }
                let (cam, generation) = job;
                let total = scene.settings.samples_per_pixel.max(1);
                let single = RenderSettings { light_samples: 1, ..scene.settings };

                // 1: quick half-resolution preview with shadows and reflections.
                shared.stage.store(1, Ordering::Relaxed);
                let half = Pass { scene: &scene, settings: single, block: 2, kind: PassKind::Single };
                if !render_pass(&shared, &pool, &cam, &half, None, generation) {
                    continue;
                }

                // 2: full resolution, one more ray per pixel each pass, averaged.
                let accum = Mutex::new(vec![Vec3::ZERO; shared.width * shared.height]);
                let mut finished = true;
                for k in 0..total {
                    shared.stage.store(2, Ordering::Relaxed);
                    shared.samples.store(k as usize + 1, Ordering::Relaxed);
                    shared.samples_total.store(total as usize, Ordering::Relaxed);
                    let pass = Pass { scene: &scene, settings: single, block: 1, kind: PassKind::Accumulate(k) };
                    if !render_pass(&shared, &pool, &cam, &pass, Some(&accum), generation) {
                        finished = false;
                        break;
                    }
                }
                if finished {
                    shared.stage.store(3, Ordering::Relaxed);
                }
            }
        });
    }

    let mut window = Window::new(
        "Garage explorer",
        w,
        h,
        WindowOptions::default(),
    )?;
    window.set_target_fps(60);

    let home = FlyCamera::looking_at(garage::DEFAULT_EYE, garage::DEFAULT_TARGET, garage::DEFAULT_FOV);
    let (bounds_lo, bounds_hi) = garage::camera_bounds();
    let mut cam = home;
    let mut needs_frame = true;
    let mut last_change = Instant::now();
    let mut refine_requested_for = u64::MAX;
    let mut fast_block: usize = 4;
    let mut fast_ms = 0.0;
    let mut prev_mouse: Option<(f32, f32)> = None;
    let mut last_tick = Instant::now();
    let mut saved = 0;

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let dt = last_tick.elapsed().as_secs_f32().min(0.1);
        last_tick = Instant::now();
        let before = cam;

        // Movement.
        let speed = MOVE_SPEED * if window.is_key_down(Key::LeftShift) { 2.5 } else { 1.0 } * dt;
        let mut step = Vec3::ZERO;
        if window.is_key_down(Key::W) { step += cam.walk_forward(); }
        if window.is_key_down(Key::S) { step -= cam.walk_forward(); }
        if window.is_key_down(Key::D) { step += cam.right(); }
        if window.is_key_down(Key::A) { step -= cam.right(); }
        if window.is_key_down(Key::E) { step += Vec3::Y; }
        if window.is_key_down(Key::Q) { step -= Vec3::Y; }
        if step != Vec3::ZERO {
            cam.position = (cam.position + step.normalize() * speed).clamp(bounds_lo, bounds_hi);
        }

        // Looking: arrow keys or left-drag with the mouse.
        let turn = TURN_SPEED * dt;
        if window.is_key_down(Key::Left) { cam.yaw -= turn; }
        if window.is_key_down(Key::Right) { cam.yaw += turn; }
        if window.is_key_down(Key::Up) { cam.pitch += turn; }
        if window.is_key_down(Key::Down) { cam.pitch -= turn; }

        let mouse = window.get_mouse_pos(MouseMode::Pass);
        if window.get_mouse_down(MouseButton::Left) {
            if let (Some((px, py)), Some((mx, my))) = (prev_mouse, mouse) {
                cam.yaw += (mx - px) * MOUSE_SENSITIVITY;
                cam.pitch -= (my - py) * MOUSE_SENSITIVITY;
            }
            prev_mouse = mouse;
        } else {
            prev_mouse = None;
        }
        cam.pitch = cam.pitch.clamp(-1.45, 1.45);

        // Zoom: scroll wheel or Z / X.
        if let Some((_, scroll)) = window.get_scroll_wheel() {
            cam.fov -= scroll.signum() * 2.0;
        }
        if window.is_key_down(Key::Z) { cam.fov -= 30.0 * dt; }
        if window.is_key_down(Key::X) { cam.fov += 30.0 * dt; }
        cam.fov = cam.fov.clamp(15.0, 100.0);

        if window.is_key_pressed(Key::R, KeyRepeat::No) {
            cam = home;
        }

        if window.is_key_pressed(Key::P, KeyRepeat::No) {
            let command = cam.garage_command();
            println!("\nCamera:\n  {command}");
            match std::fs::write("camera.txt", format!("{command}\n")) {
                Ok(()) => println!("  (saved to camera.txt)"),
                Err(e) => println!("  (could not write camera.txt: {e})"),
            }
        }

        if window.is_key_pressed(Key::Enter, KeyRepeat::No) {
            saved += 1;
            let name = format!("explore_{saved}.png");
            let display = shared.display.lock().unwrap();
            let mut img = image::RgbImage::new(w as u32, h as u32);
            for (i, c) in display.iter().enumerate() {
                img.put_pixel((i % w) as u32, (i / w) as u32, image::Rgb([(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
            }
            drop(display);
            match img.save(&name) {
                Ok(()) => println!("\nSaved {name} (wait for the title to say 'sharp' for the best quality)\n  {}", cam.garage_command()),
                Err(e) => println!("\nCould not save {name}: {e}"),
            }
        }

        if cam != before || needs_frame {
            needs_frame = false;
            last_change = Instant::now();
            let generation = shared.generation.fetch_add(1, Ordering::AcqRel) + 1;
            shared.stage.store(0, Ordering::Relaxed);

            let start = Instant::now();
            let fast = Pass { scene: &scene, settings: moving_settings(&scene), block: fast_block, kind: PassKind::Single };
            render_pass(&shared, &pool, &cam, &fast, None, generation);

            // Keep moving frames near the time budget by changing pixel size.
            let took = start.elapsed().as_secs_f64();
            fast_ms = took * 1000.0;
            if took > FAST_FRAME_BUDGET * 1.5 && fast_block < 12 {
                fast_block += 1;
            } else if took < FAST_FRAME_BUDGET * 0.5 && fast_block > 2 {
                fast_block -= 1;
            }
        } else if last_change.elapsed() >= SETTLE_TIME {
            let generation = shared.generation.load(Ordering::Acquire);
            if refine_requested_for != generation {
                refine_requested_for = generation;
                let _ = jobs.send((cam, generation));
            }
        }

        window.set_title(&title(&shared, fast_block, fast_ms));

        let display = shared.display.lock().unwrap().clone();
        window.update_with_buffer(&display, w, h)?;
    }

    println!("\nLast camera:\n  {}", cam.garage_command());
    Ok(())
}

fn title(shared: &Shared, fast_block: usize, fast_ms: f64) -> String {
    let progress = || {
        let done = shared.tiles_done.load(Ordering::Relaxed);
        let total = shared.tiles_total.load(Ordering::Relaxed).max(1);
        100 * done / total
    };
    let status = match shared.stage.load(Ordering::Relaxed) {
        0 => format!("moving: 1/{fast_block} res, no shadows, {fast_ms:.0} ms/frame"),
        1 => format!("sharpening: half res preview {}%", progress()),
        2 => format!(
            "sharpening: full res, ray {}/{} per pixel {}%",
            shared.samples.load(Ordering::Relaxed),
            shared.samples_total.load(Ordering::Relaxed),
            progress()
        ),
        _ => "sharp (same quality as garage)".to_string(),
    };
    format!("Garage explorer | {status} | WASD move, drag/arrows look, P print camera, Enter save")
}

fn print_controls() {
    println!(
        "\nControls:
  W A S D        move (Shift = faster)
  Q / E          down / up
  mouse drag     look around (or arrow keys)
  scroll, Z / X  zoom in / out (field of view)
  R              reset to the hero camera
  P              print the camera as a `garage` command (saved to camera.txt)
  Enter          save what the window shows as explore_N.png
  Esc            quit
Stop moving and the image sharpens: a half-res preview, then full res that
gets less noisy with each pass (16 rays per pixel, same as `garage`).
The window title shows the progress.\n"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fly_camera_round_trips_look_direction() {
        let eye = Vec3::new(1.3, 1.25, 6.5);
        let target = Vec3::new(-0.15, 0.6, -0.2);
        let cam = FlyCamera::looking_at(eye, target, 40.0);
        let expected = (target - eye).normalize();
        assert!((cam.forward() - expected).length() < 1e-5);
        assert!(cam.right().dot(cam.forward()).abs() < 1e-5);
    }

    /// Accumulated passes must average to the same colors the window shows,
    /// and the fast and refine passes must fill every pixel.
    #[test]
    fn refine_passes_fill_and_average() {
        use crate::light::PointLight;
        use crate::material::Material;
        use crate::mesh_gen::uv_sphere_mesh;
        use glam::Mat4;

        let mut scene = Scene::new(Vec3::splat(0.3));
        scene.settings = garage::hero_settings();
        scene.add_shape(uv_sphere_mesh(16, 8, Mat4::IDENTITY, Material::lambert(Vec3::new(0.8, 0.3, 0.2)).with_reflection(0.05, 0.0)));
        scene.add_light(PointLight::area(Vec3::new(-2.0, 3.0, 3.0), Vec3::X, Vec3::Z, Vec3::ONE, 1.0));

        let (w, h) = (40, 30);
        let shared = Shared {
            width: w,
            height: h,
            display: Mutex::new(vec![0; w * h]),
            generation: AtomicU64::new(1),
            stage: AtomicUsize::new(0),
            tiles_done: AtomicUsize::new(0),
            tiles_total: AtomicUsize::new(1),
            samples: AtomicUsize::new(0),
            samples_total: AtomicUsize::new(1),
        };
        let pool = rayon::ThreadPoolBuilder::new().num_threads(2).build().unwrap();
        let cam = FlyCamera::looking_at(Vec3::new(0.0, 0.0, 4.0), Vec3::ZERO, 40.0);

        let fast = Pass { scene: &scene, settings: moving_settings(&scene), block: 3, kind: PassKind::Single };
        assert!(render_pass(&shared, &pool, &cam, &fast, None, 1));
        assert!(shared.display.lock().unwrap().iter().all(|&c| c != 0));

        let accum = Mutex::new(vec![Vec3::ZERO; w * h]);
        for k in 0..4 {
            let pass = Pass { scene: &scene, settings: scene.settings, block: 1, kind: PassKind::Accumulate(k) };
            assert!(render_pass(&shared, &pool, &cam, &pass, Some(&accum), 1));
        }
        let display = shared.display.lock().unwrap();
        let sums = accum.lock().unwrap();
        for i in 0..w * h {
            let rgb = display_color(&scene, sums[i] / 4.0).0;
            let c = ((rgb[0] as u32) << 16) | ((rgb[1] as u32) << 8) | rgb[2] as u32;
            assert_eq!(display[i], c);
        }
    }
}
