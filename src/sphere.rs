use std::f32::consts::PI;

use glam::Mat4;

use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};

pub struct Sphere {
    transform: Mat4,
    inverse_transform: Mat4,
    material: Material,
    texture_id: Option<usize>,
}

impl Sphere {
    pub fn new(transform: Mat4, material: Material) -> Self {
        Self {
            transform,
            inverse_transform: transform.inverse(),
            material,
            texture_id: None,
        }
    }

    pub fn with_texture(mut self, texture_id: usize) -> Self {
        self.texture_id = Some(texture_id);
        self
    }
}

impl Shape for Sphere {
    fn hit(&self, ray: &Ray) -> Option<HitRecord> {
        let local_origin = self.inverse_transform.transform_point3(ray.origin());
        let local_direction = self.inverse_transform.transform_vector3(ray.direction());

        let a = local_direction.dot(local_direction);
        let half_b = local_origin.dot(local_direction);
        let c = local_origin.dot(local_origin) - 1.0;

        let discriminant = half_b * half_b - a * c;

        if discriminant < 0.0 {
            return None;
        }

        let sqrt_d = discriminant.sqrt();
        let mut t = (-half_b - sqrt_d) / a;

        if t <= 0.001 {
            t = (-half_b + sqrt_d) / a;

            if t <= 0.001 {
                return None;
            }
        }

        let local_point = local_origin + t * local_direction;
        let local_normal = local_point.normalize();

        // Convert the sphere hit point to spherical texture coordinates.
        // u runs around the sphere (longitude).
        // v runs from the north pole to the south pole (latitude).
        let u = (0.5 - local_point.z.atan2(local_point.x) / (2.0 * PI)).rem_euclid(1.0);
        let v = 0.5 - local_point.y.clamp(-1.0, 1.0).asin() / PI;

        let world_point = self.transform.transform_point3(local_point);

        let world_normal = self
            .inverse_transform
            .transpose()
            .transform_vector3(local_normal)
            .normalize();

        Some(HitRecord::new_textured(
            ray,
            t,
            world_point,
            world_normal,
            self.material,
            u,
            v,
            self.texture_id,
        ))
    }

    fn transform(&self) -> Mat4 {
        self.transform
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    const EPSILON: f32 = 0.0001;

    fn test_material() -> Material {
        Material::new(Vec3::new(1.0, 0.0, 0.0), Vec3::ONE, 32.0)
    }

    #[test]
    fn ray_hits_sphere() {
        let sphere = Sphere::new(Mat4::IDENTITY, test_material());

        let ray = Ray::new(Vec3::new(0.0, 0.0, 5.0), Vec3::new(0.0, 0.0, -1.0));

        let hit = sphere.hit(&ray).unwrap();

        assert!((hit.t - 4.0).abs() < EPSILON);
    }

    #[test]
    fn ray_misses_sphere() {
        let sphere = Sphere::new(Mat4::IDENTITY, test_material());

        let ray = Ray::new(Vec3::new(0.0, 3.0, 5.0), Vec3::new(0.0, 0.0, -1.0));

        assert!(sphere.hit(&ray).is_none());
    }
}
