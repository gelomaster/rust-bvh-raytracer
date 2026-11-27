use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};

pub struct Plane {
    transform: Mat4,
    inverse_transform: Mat4,
    material: Material,
}

impl Plane {
    pub fn new(transform: Mat4, material: Material) -> Self {
        Self {
            transform,
            inverse_transform: transform.inverse(),
            material,
        }
    }
}

impl Shape for Plane {
    fn hit(&self, ray: &Ray) -> Option<HitRecord> {
        let local_origin = self.inverse_transform.transform_point3(ray.origin());

        let local_direction = self.inverse_transform.transform_vector3(ray.direction());

        if local_direction.y.abs() < 0.0001 {
            return None;
        }

        let t = -local_origin.y / local_direction.y;

        if t <= 0.001 {
            return None;
        }

        let local_point = local_origin + t * local_direction;

        let local_normal = Vec3::Y;

        let world_point = self.transform.transform_point3(local_point);

        let world_normal = self
            .inverse_transform
            .transpose()
            .transform_vector3(local_normal)
            .normalize();

        Some(HitRecord::new(
            ray,
            t,
            world_point,
            world_normal,
            self.material,
        ))
    }

    fn transform(&self) -> Mat4 {
        self.transform
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_hits_plane() {
        let material = Material::lambert(Vec3::ONE);

        let plane = Plane::new(Mat4::IDENTITY, material);

        let ray = Ray::new(Vec3::new(0.0, 1.0, 0.0), Vec3::new(0.0, -1.0, 0.0));

        let hit = plane.hit(&ray).unwrap();

        assert!((hit.t - 1.0).abs() < 0.0001);
    }

    #[test]
    fn parallel_ray_misses_plane() {
        let material = Material::lambert(Vec3::ONE);

        let plane = Plane::new(Mat4::IDENTITY, material);

        let ray = Ray::new(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.0, 0.0, 0.0));

        assert!(plane.hit(&ray).is_none());
    }
}
