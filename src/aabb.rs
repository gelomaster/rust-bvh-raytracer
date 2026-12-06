use glam::Vec3;

use crate::ray::Ray;

#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    min: Vec3,
    max: Vec3,
}

impl Aabb {
    pub fn new(min: Vec3, max: Vec3) -> Self {
        Self { min, max }
    }

    /// Returns the first ray parameter inside both the box and `[t_min, t_max]`.
    pub fn hit(&self, ray: &Ray, mut t_min: f32, mut t_max: f32) -> Option<f32> {
        if t_min > t_max {
            return None;
        }

        let origin = ray.origin();
        let direction = ray.direction();

        for axis in 0..3 {
            let start = origin[axis];
            let step = direction[axis];
            let low = self.min[axis];
            let high = self.max[axis];

            if step == 0.0 {
                if start < low || start > high {
                    return None;
                }
                continue;
            }

            let mut enter = (low - start) / step;
            let mut exit = (high - start) / step;
            if step < 0.0 {
                std::mem::swap(&mut enter, &mut exit);
            }

            t_min = t_min.max(enter);
            t_max = t_max.min(exit);
            // Equality still counts, including for flat triangle bounds.
            if t_min > t_max {
                return None;
            }
        }

        Some(t_min)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_hits_from_the_positive_side_with_a_non_unit_direction() {
        let bounds = Aabb::new(Vec3::ZERO, Vec3::ONE);
        let ray = Ray::new(Vec3::new(0.5, 0.5, 5.0), -2.0 * Vec3::Z);

        assert_eq!(bounds.hit(&ray, 0.0, f32::INFINITY), Some(2.0));
        assert_eq!(bounds.hit(&ray, 0.0, 1.9), None);
    }

    #[test]
    fn ray_parallel_to_a_face_misses_when_outside_that_axis() {
        let bounds = Aabb::new(Vec3::ZERO, Vec3::ONE);
        let ray = Ray::new(Vec3::new(1.5, 0.5, -1.0), Vec3::Z);

        assert_eq!(bounds.hit(&ray, 0.0, f32::INFINITY), None);
    }

    #[test]
    fn ray_starting_inside_enters_at_the_lower_limit() {
        let bounds = Aabb::new(Vec3::ZERO, Vec3::ONE);
        let ray = Ray::new(Vec3::splat(0.5), Vec3::X);

        assert_eq!(bounds.hit(&ray, 0.1, f32::INFINITY), Some(0.1));
    }

    #[test]
    fn ray_on_an_edge_hits_a_flat_box() {
        let bounds = Aabb::new(Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0));
        let ray = Ray::new(Vec3::new(0.0, 0.5, -2.0), Vec3::Z);

        assert_eq!(bounds.hit(&ray, 0.0, 2.0), Some(2.0));
    }
}
