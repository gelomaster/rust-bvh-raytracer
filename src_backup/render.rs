use glam::Vec3;
use image::Rgb;

use crate::camera::Camera;
use crate::film::Film;
use crate::scene::Scene;
use crate::shape::HitRecord;

pub fn shade_pixel(hit: &HitRecord, scene: &Scene, camera_position: Vec3) -> Vec3 {
    // Small ambient amount so shadows are not completely black.
    let mut final_color = hit.material.diffuse * 0.05;

    let view_direction = (camera_position - hit.point).normalize();

    for light in &scene.lights {
        let to_light = light.position - hit.point;
        let light_direction = to_light.normalize();

        // Hard shadow test.
        if scene.is_shadowed(hit.point, hit.normal, light.position) {
            continue;
        }

        // Lambert diffuse shading
        let diffuse_amount = hit.normal.dot(light_direction).max(0.0);

        let diffuse = hit.material.diffuse * light.color * diffuse_amount * light.intensity;

        final_color += diffuse;

        // Blinn-Phong specular shading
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
                scene.background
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
