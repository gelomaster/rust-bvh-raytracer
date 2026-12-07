use glam::{Vec3, Vec4};
use image::Rgb;
use rayon::prelude::*;

use crate::camera::Camera;
use crate::film::Film;
use crate::scene::{RenderSettings, Scene};
use crate::ray::Ray;
use crate::shape::HitRecord;

/// Base color (linear RGB) and alpha of the surface at the hit point.
/// Car parts multiply their material color by the texture (like glTF's
/// baseColorFactor * baseColorTexture). The Earth texture replaces the color.
pub fn surface_color(hit: &HitRecord, scene: &Scene) -> Vec4 {
    match hit.texture_id {
        Some(id) if scene.textures[id].is_mesh_texture() => {
            hit.material.diffuse.extend(1.0) * scene.textures[id].sample_rgba(hit.u, hit.v)
        }
        Some(id) => scene.textures[id].sample(hit.u, hit.v).extend(1.0),
        None => hit.material.diffuse.extend(1.0),
    }
}

/// True where a cut-out texture (badge, grille mesh) is transparent, so the
/// ray should continue as if nothing was hit.
pub fn is_cut_out(hit: &HitRecord, scene: &Scene) -> bool {
    hit.material.cutout && hit.texture_id.is_some() && surface_color(hit, scene).w < 0.5
}

pub fn shade_pixel(hit: &HitRecord, scene: &Scene, camera_position: Vec3) -> Vec3 {
    shade_pixel_with(hit, scene, camera_position, true)
}

/// Same as `shade_pixel`, with an option to skip shadow rays. The interactive
/// viewer turns shadows off while the camera is moving.
pub fn shade_pixel_with(hit: &HitRecord, scene: &Scene, camera_position: Vec3, shadows: bool) -> Vec3 {
    // Textured objects get their diffuse color from the image.
    // Non-textured objects keep using Material.diffuse.
    let diffuse_color = surface_color(hit, scene).truncate();

    // A small ambient contribution keeps some texture detail visible
    // on the darker side of the Earth.
    let mut final_color = diffuse_color * 0.08;

    let view_direction = (camera_position - hit.point).normalize();

    for light in &scene.lights {
        let to_light = light.position - hit.point;
        let light_direction = to_light.normalize();

        // Hard shadow test.
        if shadows && scene.is_shadowed(hit.point, hit.normal, light.position) {
            continue;
        }

        // Lambert diffuse shading.
        let diffuse_amount = hit.normal.dot(light_direction).max(0.0);
        let diffuse = diffuse_color * light.color * diffuse_amount * light.intensity;

        final_color += diffuse;

        // Blinn-Phong specular shading.
        if diffuse_amount > 0.0 {
            let halfway = light_direction + view_direction;

            if halfway.length_squared() > 0.0 {
                let halfway_direction = halfway.normalize();

                let specular_amount = hit
                    .normal
                    .dot(halfway_direction)
                    .max(0.0)
                    .powf(hit.material.shininess);

                let specular =
                    hit.material.specular * light.color * specular_amount * light.intensity;

                final_color += specular;
            }
        }
    }

    final_color
}

// Deterministic pseudo-random hash used to place stars.
// The same pixel always gets the same result, so the starfield does not flicker.
fn hash_u32(mut value: u32) -> u32 {
    value ^= value >> 16;
    value = value.wrapping_mul(0x7feb352d);
    value ^= value >> 15;
    value = value.wrapping_mul(0x846ca68b);
    value ^= value >> 16;
    value
}

fn starfield_color(x: u32, y: u32) -> Vec3 {
    let seed = x
        .wrapping_mul(73_856_093)
        ^ y.wrapping_mul(19_349_663)
        ^ 0x5a17_2026;

    let h = hash_u32(seed);

    // Roughly several hundred stars at 1024 x 768.
    if h % 2000 >= 2 {
        return Vec3::ZERO;
    }

    let brightness = 0.55 + (((h >> 8) & 255) as f32 / 255.0) * 0.45;

    // Give a few stars a very subtle warm or cool tint.
    let tint = match (h >> 20) % 3 {
        0 => Vec3::new(0.82, 0.88, 1.0),
        1 => Vec3::ONE,
        _ => Vec3::new(1.0, 0.92, 0.82),
    };

    tint * brightness
}

/// Small deterministic random number generator. Each pixel seeds its own
/// from its coordinates, so the image is identical no matter how many
/// threads or which tile size render it.
pub struct Rng(u32);

impl Rng {
    pub fn for_pixel(x: u32, y: u32) -> Self {
        Rng(hash_u32(x.wrapping_mul(0x9E37_79B1) ^ y.wrapping_mul(0x85EB_CA77) ^ 0x2545_F491))
    }

    /// Separate stream for sample number `k` of a pixel (progressive rendering).
    pub fn for_sample(x: u32, y: u32, k: u32) -> Self {
        Rng(hash_u32(Rng::for_pixel(x, y).0 ^ k.wrapping_mul(0x27D4_EB2F)))
    }

    /// Uniform number in [0, 1).
    pub fn next_f32(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9E37_79B9);
        (hash_u32(self.0) >> 8) as f32 / (1u32 << 24) as f32
    }
}

/// Builds two unit vectors that, with `n`, form an orthonormal basis.
fn basis(n: Vec3) -> (Vec3, Vec3) {
    let helper = if n.x.abs() > 0.9 { Vec3::Y } else { Vec3::X };
    let t = n.cross(helper).normalize();
    (t, n.cross(t))
}

/// Cosine-weighted direction on the hemisphere around `n`.
fn cosine_direction(n: Vec3, a: f32, b: f32) -> Vec3 {
    let (t, bt) = basis(n);
    let r = a.sqrt();
    let phi = std::f32::consts::TAU * b;
    (t * (r * phi.cos()) + bt * (r * phi.sin()) + n * (1.0 - a).max(0.0).sqrt()).normalize()
}

fn reflect(d: Vec3, n: Vec3) -> Vec3 {
    d - 2.0 * d.dot(n) * n
}

/// Schlick's approximation of Fresnel reflectance.
fn fresnel(f0: f32, cos_theta: f32) -> f32 {
    f0 + (1.0 - f0) * (1.0 - cos_theta.clamp(0.0, 1.0)).powi(5)
}

/// Direct lighting (Lambert + Blinn-Phong) with soft shadows from area lights.
fn direct_light(hit: &HitRecord, scene: &Scene, base: Vec3, view_direction: Vec3, light_samples: u32, shadows: bool, rng: &mut Rng) -> Vec3 {
    let mut color = Vec3::ZERO;

    for light in &scene.lights {
        let n = if light.is_area() { light_samples.max(1) } else { 1 };
        let mut sum = Vec3::ZERO;

        for _ in 0..n {
            let light_position = if light.is_area() {
                light.sample_point(rng.next_f32(), rng.next_f32())
            } else {
                light.position
            };

            let light_direction = (light_position - hit.point).normalize();
            let diffuse_amount = hit.normal.dot(light_direction).max(0.0);
            if diffuse_amount <= 0.0 {
                continue;
            }

            let visibility = if shadows {
                scene.light_transmittance(hit.point, hit.normal, light_position)
            } else {
                Vec3::ONE
            };
            if visibility == Vec3::ZERO {
                continue;
            }

            let mut c = base * diffuse_amount;
            let halfway = light_direction + view_direction;
            if halfway.length_squared() > 0.0 {
                let specular_amount = hit.normal.dot(halfway.normalize()).max(0.0).powf(hit.material.shininess);
                c += hit.material.specular * specular_amount;
            }
            sum += c * visibility;
        }

        color += sum / n as f32 * light.color * light.intensity;
    }

    color
}

/// Color seen along `ray`: direct light, ambient occlusion, emission, and
/// recursive Fresnel reflection and glass transmission.
pub fn radiance(ray: &Ray, scene: &Scene, depth: u32, rng: &mut Rng) -> Vec3 {
    radiance_with(ray, scene, &scene.settings, depth, rng)
}

/// `radiance` with explicit settings (the viewer uses cheaper ones while moving).
pub fn radiance_with(ray: &Ray, scene: &Scene, settings: &RenderSettings, depth: u32, rng: &mut Rng) -> Vec3 {
    let Some(hit) = scene.closest_visible_hit(ray) else {
        return scene.background;
    };
    let m = hit.material;
    let d = ray.direction().normalize();
    let view_direction = -d;
    let cos_theta = hit.normal.dot(view_direction);

    let surface_rgba = surface_color(&hit, scene);
    // Metals have almost no diffuse color: their color shows up in the reflection.
    let base = surface_rgba.truncate() * (1.0 - m.metallic);
    let reflection_tint = Vec3::ONE.lerp(surface_rgba.truncate(), m.metallic);

    // Ambient term, darkened in creases and under the cars by ambient occlusion.
    let mut ambient = settings.ambient;
    if settings.ao_samples > 0 && depth == 0 && m.transmission <= 0.0 {
        let origin = hit.point + hit.normal * 0.001;
        let mut open = 0;
        for _ in 0..settings.ao_samples {
            let dir = cosine_direction(hit.normal, rng.next_f32(), rng.next_f32());
            if !scene.occluded_within(&Ray::new(origin, dir), settings.ao_distance) {
                open += 1;
            }
        }
        ambient *= open as f32 / settings.ao_samples as f32;
    }

    // Deeper bounces get one shadow ray per light to keep render time down.
    let light_samples = if depth == 0 { settings.light_samples } else { 1 };
    let surface = base * ambient + direct_light(&hit, scene, base, view_direction, light_samples, settings.shadows, rng);

    let can_bounce = depth < settings.max_depth;
    let f = if m.reflectivity > 0.0 { fresnel(m.reflectivity, cos_theta) } else { 0.0 };

    // After the first bounce, only strong mirrors (chrome, glass) keep
    // reflecting. Faint clear-coat reflections of reflections are not
    // visible but would double the render time.
    let worth_reflecting = depth == 0 || m.reflectivity >= 0.3 || m.transmission > 0.0;
    let reflected = if can_bounce && f > 0.0 && worth_reflecting {
        let mut dir = reflect(d, hit.normal);
        if m.roughness > 0.0 {
            let jitter = Vec3::new(rng.next_f32() - 0.5, rng.next_f32() - 0.5, rng.next_f32() - 0.5);
            let blurred = (dir + jitter * 2.0 * m.roughness).normalize();
            if blurred.dot(hit.normal) > 0.0 {
                dir = blurred;
            }
        }
        radiance_with(&Ray::new(hit.point + hit.normal * 0.001, dir), scene, settings, depth + 1, rng) * reflection_tint
    } else {
        Vec3::ZERO
    };

    let mut color = m.emission;

    if m.transmission > 0.0 {
        // Thin glass: light passes straight through (no bending), tinted,
        // plus a Fresnel reflection on top and a bit of surface shading.
        let through = if can_bounce {
            radiance_with(&Ray::new(hit.point - hit.normal * 0.001, d), scene, settings, depth + 1, rng)
        } else {
            scene.background
        };
        let transmitted = through * m.diffuse_tint() * m.transmission;
        color += (1.0 - f) * (transmitted + surface * (1.0 - m.transmission)) + f * reflected;
    } else {
        // Clear coat / metal: Fresnel blends the painted surface with the mirror image.
        color += (1.0 - f) * surface + f * reflected;
    }

    color
}

/// Filmic tone curve (Narkowicz's ACES fit) followed by sRGB gamma.
fn tone_map(color: Vec3, exposure: f32) -> Vec3 {
    let x = color * exposure;
    let mapped = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let c = mapped.clamp(Vec3::ZERO, Vec3::ONE);
    Vec3::new(srgb(c.x), srgb(c.y), srgb(c.z))
}

fn srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }
}

/// Converts a linear color to what goes in the image file, using the
/// scene's tone mapping setting.
pub fn display_color(scene: &Scene, color: Vec3) -> Rgb<u8> {
    if scene.settings.tone_map {
        vec3_to_rgb(tone_map(color, scene.settings.exposure))
    } else {
        vec3_to_rgb(color)
    }
}

/// Traces one pixel and returns its final color.
///
/// Both the single-threaded and the tiled renderer call this, so they
/// produce exactly the same image. With the default settings this is the
/// original renderer: one ray through the pixel center and Phong shading.
pub fn trace_pixel(camera: &Camera, scene: &Scene, x: u32, y: u32, width: u32, height: u32) -> Rgb<u8> {
    let settings = &scene.settings;
    let grid = (settings.samples_per_pixel.max(1) as f32).sqrt() as u32;

    if grid <= 1 && settings.max_depth == 0 && settings.ao_samples == 0 && !scene.lights.iter().any(|l| l.is_area()) {
        let s = (x as f32 + 0.5) / width as f32;
        let t = 1.0 - (y as f32 + 0.5) / height as f32;

        let ray = camera.ray(s, t);

        let color = if let Some(hit) = scene.closest_hit(&ray) {
            shade_pixel(&hit, scene, camera.eye())
        } else {
            scene.background + starfield_color(x, y)
        };

        return display_color(scene, color);
    }

    // Antialiasing: a jittered grid x grid set of rays inside the pixel.
    let mut rng = Rng::for_pixel(x, y);
    let mut sum = Vec3::ZERO;
    for i in 0..grid {
        for j in 0..grid {
            let (jx, jy) = if grid > 1 {
                ((i as f32 + rng.next_f32()) / grid as f32, (j as f32 + rng.next_f32()) / grid as f32)
            } else {
                (0.5, 0.5)
            };
            let s = (x as f32 + jx) / width as f32;
            let t = 1.0 - (y as f32 + jy) / height as f32;
            sum += radiance(&camera.ray(s, t), scene, 0, &mut rng);
        }
    }

    display_color(scene, sum / (grid * grid) as f32)
}

/// Original single-threaded renderer: one pixel at a time, row by row.
/// Kept as the reference that the tiled renderer is checked against.
pub fn render(camera: &Camera, scene: &Scene, film: &mut Film) {
    let width = film.width();
    let height = film.height();

    for y in 0..height {
        for x in 0..width {
            film.set_pixel(x, y, trace_pixel(camera, scene, x, y, width, height));
        }
    }
}

/// A rectangular block of the image. Edge tiles may be smaller than tile_size.
#[derive(Clone, Copy, Debug)]
pub struct Tile {
    pub x0: u32,
    pub y0: u32,
    pub width: u32,
    pub height: u32,
}

/// Splits a width x height image into tiles of at most tile_size x tile_size.
pub fn make_tiles(width: u32, height: u32, tile_size: u32) -> Vec<Tile> {
    let tile_size = tile_size.max(1);
    let mut tiles = Vec::new();

    for y0 in (0..height).step_by(tile_size as usize) {
        for x0 in (0..width).step_by(tile_size as usize) {
            tiles.push(Tile {
                x0,
                y0,
                width: tile_size.min(width - x0),
                height: tile_size.min(height - y0),
            });
        }
    }

    tiles
}

/// Multithreaded tile-based renderer.
///
/// The image is cut into tiles and rayon hands tiles to `threads` worker
/// threads (work stealing, so fast tiles do not leave threads idle).
/// Each tile is rendered into its own private pixel buffer, so threads never
/// write to shared memory. After all tiles finish, the buffers are copied
/// into the film on the calling thread.
pub fn render_tiled(camera: &Camera, scene: &Scene, film: &mut Film, threads: usize, tile_size: u32) {
    let width = film.width();
    let height = film.height();
    let tiles = make_tiles(width, height, tile_size);

    // A dedicated pool lets us pick the exact thread count for benchmarking,
    // instead of rayon's global default (one thread per core).
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .expect("Could not build rayon thread pool");

    let rendered: Vec<(Tile, Vec<Rgb<u8>>)> = pool.install(|| {
        tiles
            .par_iter()
            .map(|tile| {
                let mut pixels = Vec::with_capacity((tile.width * tile.height) as usize);

                for y in tile.y0..tile.y0 + tile.height {
                    for x in tile.x0..tile.x0 + tile.width {
                        pixels.push(trace_pixel(camera, scene, x, y, width, height));
                    }
                }

                (*tile, pixels)
            })
            .collect()
    });

    for (tile, pixels) in rendered {
        for (i, color) in pixels.into_iter().enumerate() {
            let i = i as u32;
            film.set_pixel(tile.x0 + i % tile.width, tile.y0 + i / tile.width, color);
        }
    }
}

/// Color left in pixels that a time-limited render did not reach.
pub const UNFINISHED: Rgb<u8> = Rgb([24, 24, 28]);

/// Like `render_tiled`, but stops when `limit` runs out and returns the
/// fraction of pixels finished. Threads take tiles in reading order (top
/// left first) from a shared counter, so the finished part grows from the
/// top of the image like a progress bar. Pixels not reached are `UNFINISHED`.
/// Used for the equal-time comparison of brute force and the BVH.
pub fn render_tiled_until(
    camera: &Camera,
    scene: &Scene,
    film: &mut Film,
    threads: usize,
    tile_size: u32,
    limit: std::time::Duration,
) -> f64 {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    let width = film.width();
    let height = film.height();
    let tiles = make_tiles(width, height, tile_size);
    let next = AtomicUsize::new(0);
    let deadline = Instant::now() + limit;
    let threads = threads.max(1);

    let rendered: Vec<Vec<(Tile, Vec<Rgb<u8>>)>> = std::thread::scope(|s| {
        let workers: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut done = Vec::new();
                    loop {
                        if Instant::now() >= deadline {
                            break;
                        }
                        let index = next.fetch_add(1, Ordering::Relaxed);
                        let Some(tile) = tiles.get(index) else { break };
                        let mut pixels = Vec::with_capacity((tile.width * tile.height) as usize);
                        'tile: for y in tile.y0..tile.y0 + tile.height {
                            for x in tile.x0..tile.x0 + tile.width {
                                if Instant::now() >= deadline {
                                    break 'tile;
                                }
                                pixels.push(trace_pixel(camera, scene, x, y, width, height));
                            }
                        }
                        done.push((*tile, pixels));
                    }
                    done
                })
            })
            .collect();
        workers.into_iter().map(|w| w.join().expect("render thread panicked")).collect()
    });

    for y in 0..height {
        for x in 0..width {
            film.set_pixel(x, y, UNFINISHED);
        }
    }
    let mut finished = 0usize;
    for (tile, pixels) in rendered.into_iter().flatten() {
        finished += pixels.len();
        for (i, color) in pixels.into_iter().enumerate() {
            let i = i as u32;
            film.set_pixel(tile.x0 + i % tile.width, tile.y0 + i / tile.width, color);
        }
    }
    finished as f64 / (width as f64 * height as f64)
}

pub fn vec3_to_rgb(color: Vec3) -> Rgb<u8> {
    let r = color.x.clamp(0.0, 1.0);
    let g = color.y.clamp(0.0, 1.0);
    let b = color.z.clamp(0.0, 1.0);

    Rgb([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::light::PointLight;
    use crate::material::Material;
    use crate::mesh_gen::uv_sphere_mesh;
    use crate::plane::Plane;
    use glam::Mat4;

    #[test]
    fn tiles_cover_image_exactly_once() {
        let (w, h) = (101, 67);
        let mut count = vec![0u32; (w * h) as usize];

        for tile in make_tiles(w, h, 16) {
            for y in tile.y0..tile.y0 + tile.height {
                for x in tile.x0..tile.x0 + tile.width {
                    count[(y * w + x) as usize] += 1;
                }
            }
        }

        assert!(count.iter().all(|&c| c == 1));
    }

    #[test]
    fn tiled_render_matches_single_threaded() {
        let mut scene = Scene::new(Vec3::ZERO);
        scene.add_shape(uv_sphere_mesh(24, 12, Mat4::IDENTITY, Material::new(Vec3::new(0.8, 0.2, 0.2), Vec3::splat(0.4), 32.0)));
        scene.add_shape(Plane::new(Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)), Material::lambert(Vec3::splat(0.7))));
        scene.add_light(PointLight::new(Vec3::new(-3.0, 4.0, 4.0), Vec3::ONE, 0.9));

        let (w, h) = (97, 61);
        let camera = Camera::new(Vec3::new(0.0, 0.5, 4.0), Vec3::ZERO, Vec3::Y, w as f32 / h as f32, 45.0);

        let mut serial = Film::new(w, h);
        render(&camera, &scene, &mut serial);

        for threads in [1, 2, 4] {
            for tile_size in [1, 7, 16, 200] {
                let mut tiled = Film::new(w, h);
                render_tiled(&camera, &scene, &mut tiled, threads, tile_size);
                assert_eq!(serial.diff_count(&tiled), 0, "threads={threads} tile={tile_size}");
            }
        }
    }

    /// The hero settings (antialiasing, soft shadows, reflections, glass)
    /// use random numbers, but they are seeded per pixel, so the tiled
    /// renderer must still match the single-threaded one exactly.
    #[test]
    fn tiled_render_matches_single_threaded_with_hero_settings() {
        let mut scene = Scene::new(Vec3::splat(0.02));
        scene.settings = crate::scene::RenderSettings {
            samples_per_pixel: 4,
            light_samples: 2,
            max_depth: 2,
            ao_samples: 1,
            ao_distance: 1.0,
            ambient: 0.1,
            tone_map: true,
            exposure: 1.0,
            shadows: true,
        };
        let paint = Material::new(Vec3::new(0.8, 0.2, 0.2), Vec3::splat(0.4), 64.0).with_reflection(0.05, 0.0);
        let glass = Material::new(Vec3::splat(0.02), Vec3::splat(0.9), 400.0).with_reflection(0.04, 0.0).with_transmission(0.7);
        scene.add_shape(uv_sphere_mesh(24, 12, Mat4::IDENTITY, paint));
        scene.add_shape(uv_sphere_mesh(16, 8, Mat4::from_translation(Vec3::new(1.2, 0.0, 1.0)) * Mat4::from_scale(Vec3::splat(0.4)), glass));
        scene.add_shape(Plane::new(Mat4::from_translation(Vec3::new(0.0, -1.0, 0.0)), Material::lambert(Vec3::splat(0.7)).with_reflection(0.05, 0.1)));
        scene.add_light(PointLight::area(Vec3::new(-3.0, 4.0, 4.0), Vec3::X, Vec3::Z, Vec3::ONE, 0.9));

        let (w, h) = (48, 32);
        let camera = Camera::new(Vec3::new(0.0, 0.5, 4.0), Vec3::ZERO, Vec3::Y, w as f32 / h as f32, 45.0);

        let mut serial = Film::new(w, h);
        render(&camera, &scene, &mut serial);

        for (threads, tile_size) in [(1, 8), (4, 7), (3, 16)] {
            let mut tiled = Film::new(w, h);
            render_tiled(&camera, &scene, &mut tiled, threads, tile_size);
            assert_eq!(serial.diff_count(&tiled), 0, "threads={threads} tile={tile_size}");
        }
    }
}
