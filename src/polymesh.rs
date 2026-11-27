use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};
use crate::triangle::Triangle;

pub struct PolyMesh {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    triangles: Vec<Triangle>,

    transform: Mat4,
    inverse_transform: Mat4,

    material: Material,
}

impl PolyMesh {
    pub fn new(
        vertices: Vec<Vec3>,
        normals: Vec<Vec3>,
        triangles: Vec<Triangle>,
        transform: Mat4,
        material: Material,
    ) -> Self {
        Self {
            vertices,
            normals,
            triangles,
            transform,
            inverse_transform: transform.inverse(),
            material,
        }
    }

    pub fn vertices(&self) -> &[Vec3] {
        &self.vertices
    }

    pub fn normals(&self) -> &[Vec3] {
        &self.normals
    }

    pub fn triangles(&self) -> &[Triangle] {
        &self.triangles
    }
}

impl Shape for PolyMesh {
    fn hit(&self, ray: &Ray) -> Option<HitRecord> {
        // Transform world-space ray into mesh local space.
        let local_origin = self.inverse_transform.transform_point3(ray.origin());

        let local_direction = self.inverse_transform.transform_vector3(ray.direction());

        let local_ray = Ray::new(local_origin, local_direction);

        let mut closest_t = f32::INFINITY;

        let mut closest_triangle = None;

        // Assignment requires a linear search.
        for triangle in &self.triangles {
            if let Some(hit) = triangle.hit(&local_ray, &self.vertices) {
                if hit.t < closest_t {
                    closest_t = hit.t;

                    closest_triangle = Some((triangle, hit));
                }
            }
        }

        let (triangle, hit) = closest_triangle?;

        // Barycentric weights.
        let weight0 = 1.0 - hit.u - hit.v;

        let weight1 = hit.u;
        let weight2 = hit.v;

        let local_point = local_ray.at(hit.t);

        // Fetch each vertex normal.
        let n0 = self.normals[triangle.normal_indices[0]];

        let n1 = self.normals[triangle.normal_indices[1]];

        let n2 = self.normals[triangle.normal_indices[2]];

        // Interpolate the vertex normals.
        let local_normal = (weight0 * n0 + weight1 * n1 + weight2 * n2).normalize();

        // Transform hit point into world space.
        let world_point = self.transform.transform_point3(local_point);

        // Normals use inverse transpose.
        let world_normal = self
            .inverse_transform
            .transpose()
            .transform_vector3(local_normal)
            .normalize();

        Some(HitRecord::new(
            ray,
            hit.t,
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
    fn mesh_can_be_hit() {
        let vertices = vec![
            Vec3::new(-1.0, -1.0, -5.0),
            Vec3::new(1.0, -1.0, -5.0),
            Vec3::new(0.0, 1.0, -5.0),
        ];

        let normals = vec![Vec3::new(0.0, 0.0, 1.0)];

        let triangles = vec![Triangle::new([0, 1, 2], [0, 0, 0])];

        let material = Material::lambert(Vec3::ONE);

        let mesh = PolyMesh::new(vertices, normals, triangles, Mat4::IDENTITY, material);

        let ray = Ray::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0));

        assert!(mesh.hit(&ray).is_some());
    }
}
