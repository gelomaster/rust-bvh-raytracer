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
mod triangle;

use glam::{Mat4, Quat, Vec3};

use camera::Camera;
use film::Film;
use light::PointLight;
use material::Material;
use obj_reader::load_obj;
use render::render;
use scene::Scene;

const WIDTH: u32 = 1024;
const HEIGHT: u32 = 768;

fn make_scene() -> Scene {
    let mut scene = Scene::new(
        Vec3::new(0.025, 0.025, 0.035),
    );

    let mesh_material = Material::new(
        Vec3::new(0.68, 0.56, 0.44),
        Vec3::new(0.75, 0.75, 0.75),
        48.0,
    );

    let mesh_transform =
        Mat4::from_scale_rotation_translation(
            Vec3::splat(1.0),
            Quat::IDENTITY,
            Vec3::ZERO,
        );

    println!("Loading vase_scene.obj...");

    let mesh = load_obj(
        "vase_scene.obj",
        mesh_transform,
        mesh_material,
    )
    .expect("Could not load vase_scene.obj");

    scene.add_shape(mesh);

    // Warm key light.
    scene.add_light(
        PointLight::new(
            Vec3::new(-2.5, 5.5, 4.0),
            Vec3::new(1.0, 0.88, 0.75),
            0.48,
        ),
    );

    // Cooler fill light.
    scene.add_light(
        PointLight::new(
            Vec3::new(4.0, 3.8, 2.5),
            Vec3::new(0.55, 0.70, 1.0),
            0.24,
        ),
    );

    scene
}

fn render_view(
    scene: &Scene,
    eye: Vec3,
    target: Vec3,
    fov: f32,
    filename: &str,
) -> Result<(), image::ImageError> {
    let aspect =
        WIDTH as f32 / HEIGHT as f32;

    let camera = Camera::new(
        eye,
        target,
        Vec3::Y,
        aspect,
        fov,
    );

    let mut film =
        Film::new(WIDTH, HEIGHT);

    println!("Rendering {filename}...");

    render(
        &camera,
        scene,
        &mut film,
    );

    film.save(filename)?;

    println!("Saved {filename}");

    Ok(())
}

fn main() -> Result<(), image::ImageError> {
    let scene = make_scene();

    // -----------------------------------
    // VIEW 1
    // Front / three-quarter view
    // -----------------------------------
    render_view(
        &scene,
        Vec3::new(-1.0, 3.0, 4.5),
        Vec3::new(-0.8, 2.0, 0.0),
        34.0,
        "vase_view1.png",
    )?;

    // -----------------------------------
    // VIEW 2
    // More side-oriented but aimed toward
    // the vase so it appears more centered.
    // -----------------------------------
    render_view(
        &scene,
        Vec3::new(-3.4, 3.1, 4.6),
        Vec3::new(-1.4, 2.0, 0.0),
        34.0,
        "vase_view2.png",
    )?;

    // -----------------------------------
    // VIEW 3
    // Higher camera looking downward.
    // Shows more of the tabletop.
    // -----------------------------------
    render_view(
        &scene,
        Vec3::new(0.5, 5.8, 4.2),
        Vec3::new(-0.7, 2.3, 0.0),
        32.0,
        "vase_view3.png",
)?;

    println!("Finished all 3 test renders.");

    Ok(())
}