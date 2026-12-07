use glam::{Mat4, Vec2, Vec3};

use crate::bvh::Bvh;
use crate::material::Material;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};
use crate::triangle::{Triangle, TriangleHit};

pub struct PolyMesh {
    vertices: Vec<Vec3>,
    normals: Vec<Vec3>,
    uvs: Vec<Vec2>,
    triangles: Vec<Triangle>,
    texture_id: Option<usize>,
    bvh: Option<Bvh>,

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
        let bvh = Bvh::build(&vertices, &triangles);
        Self {
            vertices,
            normals,
            uvs: Vec::new(),
            triangles,
            texture_id: None,
            bvh,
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

    /// Adds texture coordinates (indexed by `Triangle::uv_indices`).
    pub fn with_uvs(mut self, uvs: Vec<Vec2>) -> Self {
        self.uvs = uvs;
        self
    }

    /// Image (in `Scene::textures`) that gives this mesh its color.
    pub fn with_texture(mut self, texture_id: usize) -> Self {
        self.texture_id = Some(texture_id);
        self
    }

    pub fn without_bvh(mut self) -> Self {
        self.bvh = None;
        self
    }

    fn hit_brute_force(&self, local_ray: &Ray) -> Option<(usize, TriangleHit)> {
        let mut closest_t = f32::INFINITY;
        let mut closest = None;

        for (index, triangle) in self.triangles.iter().enumerate() {
            if let Some(hit) = triangle.hit(local_ray, &self.vertices) {
                if hit.t < closest_t {
                    closest_t = hit.t;
                    closest = Some((index, hit));
                }
            }
        }

        closest
    }
}

impl Shape for PolyMesh {
    fn triangle_tests(&self, ray: &Ray) -> u64 {
        let local_ray = Ray::new(
            self.inverse_transform.transform_point3(ray.origin()),
            self.inverse_transform.transform_vector3(ray.direction()),
        );
        match &self.bvh {
            Some(bvh) => bvh.triangle_tests(&local_ray, &self.vertices, &self.triangles),
            None => self.triangles.len() as u64,
        }
    }

    fn hit(&self, ray: &Ray) -> Option<HitRecord> {
        // Transform world-space ray into mesh local space.
        let local_origin = self.inverse_transform.transform_point3(ray.origin());

        let local_direction = self.inverse_transform.transform_vector3(ray.direction());

        let local_ray = Ray::new(local_origin, local_direction);

        let (index, hit) = match &self.bvh {
            Some(bvh) => bvh.hit(&local_ray, &self.vertices, &self.triangles),
            None => self.hit_brute_force(&local_ray),
        }?;
        let triangle = &self.triangles[index];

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

        // Interpolate the texture coordinates the same way.
        let uv = match triangle.uv_indices {
            Some([a, b, c]) if !self.uvs.is_empty() => {
                weight0 * self.uvs[a] + weight1 * self.uvs[b] + weight2 * self.uvs[c]
            }
            _ => Vec2::ZERO,
        };

        Some(HitRecord::new_textured(
            ray,
            hit.t,
            world_point,
            world_normal,
            self.material,
            uv.x,
            uv.y,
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

    #[test]
    fn bvh_matches_brute_force_on_a_transformed_mesh() {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for z in [-5.0, -4.0, -3.0, -2.0, -1.0] {
            let first = vertices.len();
            vertices.extend([
                Vec3::new(-1.0, -1.0, z),
                Vec3::new(1.0, -1.0, z),
                Vec3::new(0.0, 1.0, z),
            ]);
            triangles.push(Triangle::new([first, first + 1, first + 2], [0; 3]));
        }

        let transform = Mat4::from_translation(Vec3::new(4.0, 3.0, 0.0))
            * Mat4::from_scale(Vec3::new(2.0, 1.0, 4.0));
        let mesh = PolyMesh::new(
            vertices,
            vec![Vec3::Z],
            triangles,
            transform,
            Material::lambert(Vec3::ONE),
        );
        let ray = Ray::new(Vec3::new(4.0, 3.0, 0.0), -Vec3::Z);
        let miss = Ray::new(Vec3::new(8.0, 3.0, 0.0), -Vec3::Z);
        let accelerated = mesh.hit(&ray).unwrap();
        assert!(mesh.hit(&miss).is_none());

        let brute_force = mesh.without_bvh();
        let reference = brute_force.hit(&ray).unwrap();
        assert!(brute_force.hit(&miss).is_none());

        assert_eq!(accelerated.t, 4.0);
        assert_eq!(accelerated.t, reference.t);
        assert_eq!(accelerated.point, reference.point);
        assert_eq!(accelerated.normal, reference.normal);
    }
}
