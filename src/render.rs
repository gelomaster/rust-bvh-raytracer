use glam::Vec3;
use image::Rgb;

use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shape::HitRecord;

pub fn shade_pixel(hit: &HitRecord, scene: &Scene, camera_position: Vec3) -> Vec3 {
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
        if scene.is_shadowed(hit.point, hit.normal, light.position) {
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

pub fn render(camera: &Camera, scene: &Scene, film: &mut Film) {
    let width = film.width();
    let height = film.height();

    for y in 0..height {
        for x in 0..width {
            let s = (x as f32 + 0.5) / width as f32;
            let t = 1.0 - (y as f32 + 0.5) / height as f32;

            let ray = camera.ray(s, t);

            let color = if let Some(hit) = scene.closest_hit(&ray) {
                shade_pixel(&hit, scene, camera.eye())
            } else {
                scene.background + starfield_color(x, y)
            };

            film.set_pixel(x, y, vec3_to_rgb(color));
        }
    }
}

fn vec3_to_rgb(color: Vec3) -> Rgb<u8> {
    let r = color.x.clamp(0.0, 1.0);
    let g = color.y.clamp(0.0, 1.0);
    let b = color.z.clamp(0.0, 1.0);

    Rgb([(r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8])
}
