use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::ray::Ray;

#[derive(Clone, Copy, Debug)]
pub struct HitRecord {
    pub t: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub material: Material,
    pub u: f32,
    pub v: f32,
    pub texture_id: Option<usize>,
}

impl HitRecord {
    pub fn new(ray: &Ray, t: f32, point: Vec3, outward_normal: Vec3, material: Material) -> Self {
        // Back faces: if the ray hits the back of the surface, flip the
        // normal toward the ray so shading and the shadow-ray offset work on
        // both sides (car panels are single-sided, open meshes).
        let front_face = ray.direction().dot(outward_normal) < 0.0;

        let normal = if front_face {
            outward_normal
        } else {
            -outward_normal
        };

        Self {
            t,
            point,
            normal,
            material,
            u: 0.0,
            v: 0.0,
            texture_id: None,
        }
    }

    pub fn new_textured(
        ray: &Ray,
        t: f32,
        point: Vec3,
        outward_normal: Vec3,
        material: Material,
        u: f32,
        v: f32,
        texture_id: Option<usize>,
    ) -> Self {
        // Back faces: if the ray hits the back of the surface, flip the
        // normal toward the ray so shading and the shadow-ray offset work on
        // both sides (car panels are single-sided, open meshes).
        let front_face = ray.direction().dot(outward_normal) < 0.0;

        let normal = if front_face {
            outward_normal
        } else {
            -outward_normal
        };

        Self {
            t,
            point,
            normal,
            material,
            u,
            v,
            texture_id,
        }
    }
}

// Send + Sync lets the scene be shared by reference across render threads.
pub trait Shape: Send + Sync {
    fn hit(&self, ray: &Ray) -> Option<HitRecord>;
    fn transform(&self) -> Mat4;

    /// How much work `hit` does for this ray, as (box tests, triangle
    /// tests), for the benchmark. Shapes that are not meshes count as one
    /// test.
    fn ray_cost(&self, _ray: &Ray) -> (u64, u64) {
        (0, 1)
    }
}
