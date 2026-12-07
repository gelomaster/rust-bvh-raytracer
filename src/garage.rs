//! Hero image scene: a two-car garage with a white Subaru WRX STI and a
//! silver Acura Integra sedan.
//!
//! Units are meters, y is up, and the garage door (behind the camera) is +z.
//! The car OBJ files come from `tools/convert_car.py`, which scales each car
//! to its real length, puts the tires on y = 0, points the car along z and
//! writes one OBJ per original material, listed in materials.txt.

use std::error::Error;
use std::collections::HashMap;
use std::path::Path;

use glam::{Mat4, Vec3};

use crate::camera::Camera;
use crate::light::PointLight;
use crate::material::Material;
use crate::mesh_gen::box_mesh;
use crate::obj_reader::load_obj;
use crate::plane::Plane;
use crate::polymesh::PolyMesh;
use crate::ray::Ray;
use crate::scene::{RenderSettings, Scene};
use crate::shape::{HitRecord, Shape};
use crate::texture::Texture;

/// Root folder of the converted car models.
pub const MODEL_DIR: &str = "models";

// Interior of the garage.
const HALF_WIDTH: f32 = 3.9;
const BACK_WALL_Z: f32 = -3.6;
const DOOR_Z: f32 = 7.5;
const CEILING_Y: f32 = 2.9;

pub struct CarPlacement {
    /// Folder under `MODEL_DIR`, e.g. "sti".
    pub name: &'static str,
    pub position: Vec3,
    pub yaw_degrees: f32,
    /// Paint color (diffuse) of the body panels.
    pub paint: Vec3,
}

// Linear-space paint colors. The tone mapper brightens these on output.
// The owner's STI is white (Crystal White Pearl); the Integra is silver.
const WHITE_PAINT: Vec3 = Vec3::new(0.80, 0.80, 0.78);
const SILVER_PAINT: Vec3 = Vec3::new(0.42, 0.43, 0.45);

pub const CARS: [CarPlacement; 2] = [
    CarPlacement { name: "sti", position: Vec3::new(-1.55, 0.0, 0.0), yaw_degrees: 9.0, paint: WHITE_PAINT },
    CarPlacement { name: "integra", position: Vec3::new(1.6, 0.0, -0.2), yaw_degrees: -9.0, paint: SILVER_PAINT },
];

// ---- Materials -----------------------------------------------------------

/// Glossy clear-coated paint. Silver (metallic) paint reflects more and a
/// little blurrier than solid white paint.
fn car_paint(color: Vec3) -> Material {
    let metallic = color.x < 0.6;
    let (reflectivity, roughness) = if metallic { (0.12, 0.03) } else { (0.05, 0.0) };
    Material::new(color, Vec3::splat(0.6), 250.0).with_reflection(reflectivity, roughness)
}

fn bright_metal() -> Material {
    Material::new(Vec3::splat(0.12), Vec3::splat(0.8), 200.0).with_reflection(0.65, 0.04)
}

fn dark_trim() -> Material {
    Material::new(Vec3::splat(0.03), Vec3::splat(0.15), 30.0).with_reflection(0.03, 0.25)
}

/// Lightly tinted window glass: mostly see-through, reflective at grazing angles.
fn tinted_glass() -> Material {
    Material::new(Vec3::new(0.30, 0.34, 0.36), Vec3::splat(0.9), 400.0)
        .with_reflection(0.04, 0.0)
        .with_transmission(0.55)
}

/// Headlight lens over a chrome reflector.
fn lamp_lens() -> Material {
    Material::new(Vec3::splat(0.35), Vec3::splat(0.9), 300.0).with_reflection(0.45, 0.02)
}

/// One line of a car's materials.txt (see tools/convert_car.py): an OBJ
/// part and the material it had in the original model.
struct PartSpec {
    file: String,
    color: [f32; 4],
    metallic: f32,
    roughness: f32,
    alpha_mode: String,
    transmission: f32,
    texture: Option<String>,
    paint: bool,
}

fn parse_parts(path: &Path) -> Result<Vec<PartSpec>, Box<dyn Error>> {
    let text = std::fs::read_to_string(path)?;
    let mut parts = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let mut spec = PartSpec {
            file: String::new(),
            color: [1.0; 4],
            metallic: 0.0,
            roughness: 1.0,
            alpha_mode: "OPAQUE".into(),
            transmission: 0.0,
            texture: None,
            paint: false,
        };
        for field in line.split('\t') {
            let Some((key, value)) = field.split_once('=') else { continue };
            match key {
                "file" => spec.file = value.to_string(),
                "color" => {
                    for (i, c) in value.split(',').take(4).enumerate() {
                        spec.color[i] = c.parse()?;
                    }
                }
                "metallic" => spec.metallic = value.parse()?,
                "roughness" => spec.roughness = value.parse()?,
                "alpha" => spec.alpha_mode = value.to_string(),
                "transmission" => spec.transmission = value.parse()?,
                "texture" if value != "-" => spec.texture = Some(value.to_string()),
                "paint" => spec.paint = value == "yes",
                _ => {}
            }
        }
        if spec.file.is_empty() {
            return Err(format!("{}: line without file=", path.display()).into());
        }
        parts.push(spec);
    }
    Ok(parts)
}

/// Turns a glTF metallic-roughness material into the ray tracer's
/// Phong + Fresnel material.
fn part_material(spec: &PartSpec, paint: Vec3) -> Material {
    if spec.paint {
        return car_paint(paint);
    }

    let color = Vec3::new(spec.color[0], spec.color[1], spec.color[2]);
    let alpha = spec.color[3];
    let blend = spec.alpha_mode != "OPAQUE";

    // Windows and light covers: untextured and transparent.
    if spec.texture.is_none() && (spec.transmission > 0.0 || (blend && alpha < 1.0)) {
        // Windows should read as see-through even when the model's preview
        // material was nearly opaque, so let at least 60% of the light pass.
        let see_through = if blend { 1.0 - alpha } else { spec.transmission }.max(0.6);
        // A black base color means untinted glass. The glass surface itself
        // is dark; its look comes from the reflection and what is behind it.
        let tint = if color.max_element() < 0.02 { Vec3::splat(0.02) } else { color };
        return Material::new(tint, Vec3::splat(0.9), 400.0)
            .with_reflection(0.04, 0.0)
            .with_transmission(see_through.clamp(0.0, 0.95));
    }

    let r = spec.roughness.clamp(0.02, 1.0);
    let m = spec.metallic.clamp(0.0, 1.0);
    // Smoother surfaces get tighter, stronger highlights.
    let shininess = (2.0 / (r * r * r * r) - 2.0).clamp(8.0, 1000.0);
    let specular = Vec3::splat((0.04 + 0.6 * m) * (1.0 - r).max(0.1));
    let mut material = Material::new(color, specular, shininess).with_metallic(m);

    // Mirror-like reflection only for fairly smooth surfaces; rough ones
    // just keep the highlight.
    if r < 0.6 {
        material = material.with_reflection(0.04 + 0.86 * m, r * r);
    }
    if blend && spec.texture.is_some() {
        material = material.with_cutout();
    }
    material
}

/// Loads every part listed in `dir/materials.txt`, with its own material
/// and texture. Returns the number of triangles.
fn add_car_parts(
    scene: &mut Scene,
    dir: &Path,
    car_dir: &Path,
    transform: Mat4,
    paint: Vec3,
    mode: MeshMode,
) -> Result<usize, Box<dyn Error>> {
    let mut triangles = 0;
    let mut textures: HashMap<String, usize> = HashMap::new();

    for spec in parse_parts(&dir.join("materials.txt"))? {
        let mut mesh = load_obj(dir.join(&spec.file), transform, part_material(&spec, paint))?;
        if let (Some(name), false) = (&spec.texture, spec.paint) {
            let id = match textures.get(name) {
                Some(&id) => id,
                None => {
                    let id = scene.add_texture(Texture::load_srgb(car_dir.join("textures").join(name))?);
                    textures.insert(name.clone(), id);
                    id
                }
            };
            mesh = mesh.with_texture(id);
        }
        triangles += mesh.triangles().len();
        add_mesh(scene, mesh, mode);
    }

    Ok(triangles)
}

fn car_part_material(part: &str, paint: Vec3) -> Material {
    match part {
        "body" => car_paint(paint),
        "metal" => bright_metal(),
        "glass" => tinted_glass(),
        "lamp" => lamp_lens(),
        _ => dark_trim(),
    }
}

// ---- Scene ---------------------------------------------------------------

/// Total triangle count of the meshes in the scene (cars + props).
pub struct GarageInfo {
    pub car_triangles: usize,
    pub prop_triangles: usize,
}

/// How the garage's meshes are intersected.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeshMode {
    /// Each mesh uses its BVH (the normal hero render).
    Bvh,
    /// Each mesh tests every triangle (`PolyMesh::without_bvh`), for the
    /// brute-force half of the before/after timing (`garage --no-bvh`).
    BruteForce,
    /// BVH plus one bounding box per mesh around it (`BoundedMesh`), so rays
    /// that miss a mesh skip it without touching its tree. The viewer uses this.
    Bounded,
}

/// Builds the garage. `detail` picks the model folder: "full" or a
/// decimated version such as "10000" or "50000" (see tools/convert_car.py).
pub fn make_garage_scene(detail: &str, mode: MeshMode) -> Result<(Scene, GarageInfo), Box<dyn Error>> {
    build_garage(detail, mode)
}

/// The garage for the interactive viewer (`MeshMode::Bounded`).
pub fn make_preview_scene(detail: &str) -> Result<(Scene, GarageInfo), Box<dyn Error>> {
    build_garage(detail, MeshMode::Bounded)
}

fn add_mesh(scene: &mut Scene, mesh: PolyMesh, mode: MeshMode) {
    match mode {
        MeshMode::Bvh => scene.add_shape(mesh),
        MeshMode::BruteForce => scene.add_shape(mesh.without_bvh()),
        MeshMode::Bounded => scene.add_shape(BoundedMesh::new(mesh)),
    }
}

fn build_garage(detail: &str, mode: MeshMode) -> Result<(Scene, GarageInfo), Box<dyn Error>> {
    let mut scene = Scene::new(Vec3::new(0.02, 0.02, 0.025));
    let mut info = GarageInfo { car_triangles: 0, prop_triangles: 0 };

    add_room(&mut scene);
    info.prop_triangles = add_props(&mut scene, mode);

    for car in &CARS {
        let mut dir = Path::new(MODEL_DIR).join(car.name).join(detail);
        if !dir.exists() {
            // A car with fewer triangles than the requested level only has "full".
            let full = Path::new(MODEL_DIR).join(car.name).join("full");
            if full.exists() {
                println!("{}: no {detail} version, using full", car.name);
                dir = full;
            }
        }
        if !dir.exists() {
            return Err(format!(
                "Missing {}. Convert the car first (see tools/convert_car.py).",
                dir.display()
            )
            .into());
        }

        let transform = Mat4::from_translation(car.position)
            * Mat4::from_rotation_y(car.yaw_degrees.to_radians());

        let car_dir = Path::new(MODEL_DIR).join(car.name);
        if dir.join("materials.txt").exists() {
            info.car_triangles += add_car_parts(&mut scene, &dir, &car_dir, transform, car.paint, mode)?;
        } else {
            // Older conversions: five material groups.
            for part in ["body", "metal", "dark", "glass", "lamp"] {
                let path = dir.join(format!("{part}.obj"));
                if !path.exists() {
                    continue;
                }
                let mesh = load_obj(&path, transform, car_part_material(part, car.paint))?;
                info.car_triangles += mesh.triangles().len();
                add_mesh(&mut scene, mesh, mode);
            }
        }
    }

    add_lights(&mut scene);
    scene.settings = hero_settings();
    Ok((scene, info))
}

/// Quality settings for the hero render: 16 rays per pixel (antialiasing),
/// soft shadows, reflections and see-through glass, ambient occlusion and
/// filmic tone mapping. `garage --spp N` changes the ray count.
pub fn hero_settings() -> RenderSettings {
    RenderSettings {
        samples_per_pixel: 16,
        light_samples: 1,
        max_depth: 3,
        ao_samples: 1,
        ao_distance: 0.9,
        ambient: 0.10,
        tone_map: true,
        exposure: 0.8,
        shadows: true,
    }
}

fn plane(position: Vec3, rotation: Mat4, material: Material) -> Plane {
    Plane::new(Mat4::from_translation(position) * rotation, material)
}

fn add_room(scene: &mut Scene) {
    use std::f32::consts::FRAC_PI_2;

    // Sealed concrete / epoxy floor with a soft sheen.
    scene.add_shape(plane(Vec3::ZERO, Mat4::IDENTITY, Material::new(Vec3::new(0.30, 0.30, 0.31), Vec3::splat(0.1), 24.0).with_reflection(0.05, 0.12)));

    // Ceiling (plane normal flipped downward).
    scene.add_shape(plane(Vec3::new(0.0, CEILING_Y, 0.0), Mat4::from_rotation_x(std::f32::consts::PI), Material::lambert(Vec3::splat(0.6))));

    let wall = Material::lambert(Vec3::new(0.55, 0.53, 0.49));

    // Back wall (normal +z), side walls, and the closed garage door behind the camera.
    scene.add_shape(plane(Vec3::new(0.0, 0.0, BACK_WALL_Z), Mat4::from_rotation_x(FRAC_PI_2), wall));
    scene.add_shape(plane(Vec3::new(-HALF_WIDTH, 0.0, 0.0), Mat4::from_rotation_z(-FRAC_PI_2), wall));
    scene.add_shape(plane(Vec3::new(HALF_WIDTH, 0.0, 0.0), Mat4::from_rotation_z(FRAC_PI_2), wall));
    scene.add_shape(plane(Vec3::new(0.0, 0.0, DOOR_Z), Mat4::from_rotation_x(-FRAC_PI_2), Material::lambert(Vec3::splat(0.8))));
}

/// Adds a box given its min and max corners in world space.
fn add_box(scene: &mut Scene, mode: MeshMode, min: Vec3, max: Vec3, material: Material) -> usize {
    add_mesh(scene, box_mesh(min, max, Mat4::IDENTITY, material), mode);
    12
}

fn add_props(scene: &mut Scene, mode: MeshMode) -> usize {
    let mut tris = 0;
    let z = BACK_WALL_Z;

    let wood = Material::new(Vec3::new(0.42, 0.28, 0.16), Vec3::splat(0.1), 16.0);
    let steel = Material::new(Vec3::new(0.25, 0.26, 0.28), Vec3::splat(0.5), 60.0);
    let red = Material::new(Vec3::new(0.62, 0.05, 0.04), Vec3::splat(0.55), 70.0);
    let pegboard = Material::lambert(Vec3::new(0.55, 0.45, 0.32));
    let cardboard = Material::lambert(Vec3::new(0.55, 0.42, 0.26));
    let rubber = Material::new(Vec3::splat(0.04), Vec3::splat(0.1), 12.0);
    let stripe = Material::lambert(Vec3::new(0.85, 0.7, 0.1));

    // Workbench on the back wall, left side: top, two legs, lower shelf.
    tris += add_box(scene, mode, Vec3::new(-3.6, 0.88, z), Vec3::new(-1.4, 0.95, z + 0.7), wood);
    tris += add_box(scene, mode, Vec3::new(-3.55, 0.0, z + 0.05), Vec3::new(-3.45, 0.88, z + 0.65), steel);
    tris += add_box(scene, mode, Vec3::new(-1.55, 0.0, z + 0.05), Vec3::new(-1.45, 0.88, z + 0.65), steel);
    tris += add_box(scene, mode, Vec3::new(-3.5, 0.25, z + 0.05), Vec3::new(-1.5, 0.29, z + 0.65), wood);
    // Pegboard above the bench.
    tris += add_box(scene, mode, Vec3::new(-3.6, 1.15, z), Vec3::new(-1.4, 2.1, z + 0.03), pegboard);
    // A couple of things on the bench.
    tris += add_box(scene, mode, Vec3::new(-3.2, 0.95, z + 0.15), Vec3::new(-2.75, 1.2, z + 0.45), red);
    tris += add_box(scene, mode, Vec3::new(-2.3, 0.95, z + 0.2), Vec3::new(-2.15, 1.15, z + 0.35), steel);

    // Red rolling tool chest against the back wall, between the cars.
    tris += add_box(scene, mode, Vec3::new(-0.55, 0.1, z + 0.05), Vec3::new(0.55, 1.05, z + 0.6), red);
    tris += add_box(scene, mode, Vec3::new(-0.5, 1.05, z + 0.1), Vec3::new(0.5, 1.5, z + 0.55), red);
    for i in 0..4 {
        // Drawer handles.
        let y = 0.3 + i as f32 * 0.22;
        tris += add_box(scene, mode, Vec3::new(-0.35, y, z + 0.6), Vec3::new(0.35, y + 0.025, z + 0.63), steel);
    }

    // Steel shelving unit in the right back corner with storage boxes.
    let (sx0, sx1) = (2.55, 3.8);
    for (i, y) in [0.15f32, 0.85, 1.55, 2.25].into_iter().enumerate() {
        tris += add_box(scene, mode, Vec3::new(sx0, y, z + 0.02), Vec3::new(sx1, y + 0.04, z + 0.55), steel);
        if i < 3 {
            tris += add_box(scene, mode, Vec3::new(sx0 + 0.1, y + 0.04, z + 0.08), Vec3::new(sx0 + 0.6, y + 0.4, z + 0.5), cardboard);
            tris += add_box(scene, mode, Vec3::new(sx0 + 0.7, y + 0.04, z + 0.1), Vec3::new(sx1 - 0.1, y + 0.32, z + 0.48), cardboard);
        }
    }
    for x in [sx0, sx1 - 0.04] {
        tris += add_box(scene, mode, Vec3::new(x, 0.0, z + 0.02), Vec3::new(x + 0.04, 2.35, z + 0.06), steel);
        tris += add_box(scene, mode, Vec3::new(x, 0.0, z + 0.51), Vec3::new(x + 0.04, 2.35, z + 0.55), steel);
    }

    // Stack of spare tires on the left wall.
    for i in 0..3 {
        let y = i as f32 * 0.22;
        tris += add_box(scene, mode, Vec3::new(-3.85, y, 2.0), Vec3::new(-3.2, y + 0.2, 2.65), rubber);
    }

    // Yellow parking stop blocks in front of each car.
    for x in [-1.55f32, 1.6] {
        tris += add_box(scene, mode, Vec3::new(x - 0.6, 0.0, -3.0), Vec3::new(x + 0.6, 0.1, -2.8), stripe);
    }

    // Long LED tube fixtures on the ceiling. They glow (emission), so the
    // paint and glass reflect them, and an area light sits just below each one.
    let fixture = Material::new(Vec3::splat(0.95), Vec3::ZERO, 1.0).with_emission(Vec3::new(6.0, 5.8, 5.5));
    for x in [-1.6f32, 1.6] {
        tris += add_box(scene, mode, Vec3::new(x - 0.12, CEILING_Y - 0.06, -1.2), Vec3::new(x + 0.12, CEILING_Y, 1.2), fixture);
    }

    tris
}

fn add_lights(scene: &mut Scene) {
    let warm = Vec3::new(1.0, 0.96, 0.9);

    // One long area light under each ceiling fixture: soft shadows that
    // stretch front to back, like real tube lights.
    for x in [-1.6f32, 1.6] {
        scene.add_light(PointLight::area(
            Vec3::new(x, CEILING_Y - 0.08, 0.0),
            Vec3::new(0.24, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 2.4),
            warm,
            0.55,
        ));
    }

    // Big soft key light from the front left (like daylight through the
    // open door side), so the car fronts are lit.
    scene.add_light(PointLight::area(
        Vec3::new(-2.6, 2.1, 5.6),
        Vec3::new(1.4, 0.0, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        Vec3::new(0.92, 0.95, 1.0),
        0.55,
    ));
}

/// Default hero camera. `garage --eye/--target/--fov` and the interactive
/// viewer (`explore`) override it.
pub const DEFAULT_EYE: Vec3 = Vec3::new(1.3, 1.25, 6.5);
pub const DEFAULT_TARGET: Vec3 = Vec3::new(-0.15, 0.6, -0.2);
pub const DEFAULT_FOV: f32 = 40.0;

/// Where the viewer camera may go: inside the walls, above the floor and
/// below the ceiling, with a small margin.
pub fn camera_bounds() -> (Vec3, Vec3) {
    let m = 0.15;
    (
        Vec3::new(-HALF_WIDTH + m, 0.2, BACK_WALL_Z + m),
        Vec3::new(HALF_WIDTH - m, CEILING_Y - m, DOOR_Z - m),
    )
}

pub fn garage_camera(width: u32, height: u32, eye: Vec3, target: Vec3, fov: f32) -> Camera {
    Camera::new(eye, target, Vec3::Y, width as f32 / height as f32, fov)
}

// ---- Bounding box wrapper (viewer only) ------------------------------------

/// A mesh plus its world-space axis-aligned bounding box. A ray that misses
/// the box cannot hit any triangle, so the linear triangle search is skipped.
/// This is one box per mesh, not a hierarchy: a ray that enters the box still
/// tests every triangle.
pub struct BoundedMesh {
    mesh: PolyMesh,
    lo: Vec3,
    hi: Vec3,
}

impl BoundedMesh {
    pub fn new(mesh: PolyMesh) -> Self {
        let m = mesh.transform();
        let (mut lo, mut hi) = (Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY));
        for &v in mesh.vertices() {
            let w = m.transform_point3(v);
            lo = lo.min(w);
            hi = hi.max(w);
        }
        // Pad a little so flat boxes (e.g. a thin panel) still have volume.
        let pad = Vec3::splat(1e-3);
        Self { mesh, lo: lo - pad, hi: hi + pad }
    }

    fn ray_hits_box(&self, ray: &Ray) -> bool {
        let inv = ray.direction().recip();
        let t0 = (self.lo - ray.origin()) * inv;
        let t1 = (self.hi - ray.origin()) * inv;
        let t_near = t0.min(t1).max_element();
        let t_far = t0.max(t1).min_element();
        t_far >= t_near.max(0.0)
    }
}

impl Shape for BoundedMesh {
    fn hit(&self, ray: &Ray) -> Option<HitRecord> {
        if !self.ray_hits_box(ray) {
            return None;
        }
        self.mesh.hit(ray)
    }

    fn transform(&self) -> Mat4 {
        self.mesh.transform()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_gen::uv_sphere_mesh;

    /// The bounding box wrapper must never change what a ray hits.
    #[test]
    fn bounded_mesh_matches_plain_mesh() {
        let material = Material::lambert(Vec3::ONE);
        let transform = Mat4::from_translation(Vec3::new(0.5, 1.0, -2.0)) * Mat4::from_scale(Vec3::splat(0.7));
        let plain = uv_sphere_mesh(16, 8, transform, material);
        let bounded = BoundedMesh::new(uv_sphere_mesh(16, 8, transform, material));

        let origin = Vec3::new(0.0, 0.8, 3.0);
        for i in 0..40 {
            for j in 0..40 {
                let target = Vec3::new(-1.5 + i as f32 * 0.075, -0.5 + j as f32 * 0.075, -2.0);
                let ray = Ray::new(origin, (target - origin).normalize());
                let a = plain.hit(&ray).map(|h| h.t);
                let b = bounded.hit(&ray).map(|h| h.t);
                assert_eq!(a, b);
            }
        }
    }
}
