use glam::Vec3;

use crate::ray::Ray;

#[derive(Clone, Debug)]
pub struct Triangle {
    pub vertex_indices: [usize; 3],
    pub normal_indices: [usize; 3],
    /// Texture coordinate (`vt`) indices, if the OBJ face had them.
    pub uv_indices: Option<[usize; 3]>,
}

#[derive(Clone, Copy, Debug)]
pub struct TriangleHit {
    pub t: f32,
    pub u: f32,
    pub v: f32,
}

impl Triangle {
    pub fn new(vertex_indices: [usize; 3], normal_indices: [usize; 3]) -> Self {
        Self {
            vertex_indices,
            normal_indices,
            uv_indices: None,
        }
    }

    pub fn with_uvs(mut self, uv_indices: [usize; 3]) -> Self {
        self.uv_indices = Some(uv_indices);
        self
    }

    pub fn hit(&self, ray: &Ray, vertices: &[Vec3]) -> Option<TriangleHit> {
        let v0 = vertices[self.vertex_indices[0]];
        let v1 = vertices[self.vertex_indices[1]];
        let v2 = vertices[self.vertex_indices[2]];

        let edge1 = v1 - v0;
        let edge2 = v2 - v0;

        let h = ray.direction().cross(edge2);
        let a = edge1.dot(h);

        // Ray is parallel to triangle.
        if a.abs() < 0.000001 {
            return None;
        }

        let f = 1.0 / a;
        let s = ray.origin() - v0;

        let u = f * s.dot(h);

        if !(0.0..=1.0).contains(&u) {
            return None;
        }

        let q = s.cross(edge1);

        let v = f * ray.direction().dot(q);

        if v < 0.0 || u + v > 1.0 {
            return None;
        }

        let t = f * edge2.dot(q);

        if t <= 0.001 {
            return None;
        }

        Some(TriangleHit { t, u, v })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ray_hits_triangle() {
        let vertices = vec![
            Vec3::new(-1.0, -1.0, -5.0),
            Vec3::new(1.0, -1.0, -5.0),
            Vec3::new(0.0, 1.0, -5.0),
        ];

        let triangle = Triangle::new([0, 1, 2], [0, 0, 0]);

        let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0));

        let hit = triangle.hit(&ray, &vertices);

        assert!(hit.is_some());
    }

    #[test]
    fn ray_misses_triangle() {
        let vertices = vec![
            Vec3::new(-1.0, -1.0, -5.0),
            Vec3::new(1.0, -1.0, -5.0),
            Vec3::new(0.0, 1.0, -5.0),
        ];

        let triangle = Triangle::new([0, 1, 2], [0, 0, 0]);

        let ray = Ray::new(Vec3::new(3.0, 3.0, 0.0), Vec3::new(0.0, 0.0, -1.0));

        assert!(triangle.hit(&ray, &vertices).is_none());
    }
}
