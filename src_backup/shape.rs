use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::ray::Ray;

#[derive(Clone, Copy, Debug)]
pub struct HitRecord {
    pub t: f32,
    pub point: Vec3,
    pub normal: Vec3,
    pub material: Material,
    pub front_face: bool,
}

impl HitRecord {
    pub fn new(ray: &Ray, t: f32, point: Vec3, outward_normal: Vec3, material: Material) -> Self {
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
            front_face,
        }
    }
}

pub trait Shape {
    fn hit(&self, ray: &Ray) -> Option<HitRecord>;
    fn transform(&self) -> Mat4;
}
