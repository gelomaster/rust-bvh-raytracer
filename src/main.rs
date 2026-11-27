mod camera;
mod film;
mod light;
mod material;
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

use glam::{Mat4, Vec3};

use camera::Camera;
use film::Film;
use light::PointLight;
use material::Material;
use render::render;
use scene::Scene;
use sphere::Sphere;
use texture::Texture;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 768;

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

fn main() -> Result<(), image::ImageError> {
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

    println!("Rendering final textured Earth scene...");
    render(&camera, &scene, &mut film);
    film.save("earth_final.png")?;
    println!("Saved earth_final.png");

    Ok(())
}
