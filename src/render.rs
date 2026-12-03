use glam::Vec3;
use image::Rgb;
use rayon::prelude::*;

use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shape::HitRecord;

pub fn shade_pixel(hit: &HitRecord, scene: &Scene, camera_position: Vec3) -> Vec3 {
    shade_pixel_with(hit, scene, camera_position, true)
}

/// Same as `shade_pixel`, with an option to skip shadow rays. The interactive
/// viewer turns shadows off while the camera is moving.
pub fn shade_pixel_with(hit: &HitRecord, scene: &Scene, camera_position: Vec3, shadows: bool) -> Vec3 {
    // Textured objects get their diffuse color from the image.
    // Non-textured objects keep using Material.diffuse.
    let diffuse_color = if let Some(texture_id) = hit.texture_id {
        scene.textures[texture_id].sample(hit.u, hit.v)
    } else {
        hit.material.diffuse
    };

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

/// Traces one pixel and returns its final color.
///
/// Both the single-threaded and the tiled renderer call this, so they
/// produce exactly the same image.
pub fn trace_pixel(camera: &Camera, scene: &Scene, x: u32, y: u32, width: u32, height: u32) -> Rgb<u8> {
    let s = (x as f32 + 0.5) / width as f32;
    let t = 1.0 - (y as f32 + 0.5) / height as f32;

    let ray = camera.ray(s, t);

    let color = if let Some(hit) = scene.closest_hit(&ray) {
        shade_pixel(&hit, scene, camera.eye())
    } else {
        scene.background + starfield_color(x, y)
    };

    vec3_to_rgb(color)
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
}
