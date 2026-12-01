use std::f32::consts::PI;

use glam::{Mat4, Vec3};

use crate::material::Material;
use crate::polymesh::PolyMesh;
use crate::triangle::Triangle;

/// Builds a unit UV sphere as a triangle mesh (not an analytic sphere).
///
/// segments: slices around the equator, rings: stacks from pole to pole.
/// Triangle count = 2 * segments * (rings - 1).
/// Used to make benchmark scenes with an exact, adjustable triangle count
/// without needing any model files.
pub fn uv_sphere_mesh(segments: u32, rings: u32, transform: Mat4, material: Material) -> PolyMesh {
    let segments = segments.max(3);
    let rings = rings.max(2);

    let mut vertices = Vec::new();

    // North pole, ring vertices, south pole.
    vertices.push(Vec3::Y);
    for r in 1..rings {
        let phi = PI * r as f32 / rings as f32;
        for s in 0..segments {
            let theta = 2.0 * PI * s as f32 / segments as f32;
            vertices.push(Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin()));
        }
    }
    vertices.push(-Vec3::Y);

    // On a unit sphere the smooth normal is the position itself,
    // so normal indices are the same as vertex indices.
    let normals = vertices.clone();

    let north = 0usize;
    let south = vertices.len() - 1;
    let ring_vertex = |r: u32, s: u32| -> usize { 1 + ((r - 1) * segments + (s % segments)) as usize };

    let mut triangles = Vec::new();
    let mut add = |a: usize, b: usize, c: usize| triangles.push(Triangle::new([a, b, c], [a, b, c]));

    for s in 0..segments {
        add(north, ring_vertex(1, s + 1), ring_vertex(1, s));
    }
    for r in 1..rings - 1 {
        for s in 0..segments {
            let a = ring_vertex(r, s);
            let b = ring_vertex(r, s + 1);
            let c = ring_vertex(r + 1, s);
            let d = ring_vertex(r + 1, s + 1);
            add(a, b, c);
            add(b, d, c);
        }
    }
    for s in 0..segments {
        add(south, ring_vertex(rings - 1, s), ring_vertex(rings - 1, s + 1));
    }

    PolyMesh::new(vertices, normals, triangles, transform, material)
}

/// UV sphere with approximately `target` triangles (segments = 2 * rings).
pub fn uv_sphere_with_triangles(target: usize, transform: Mat4, material: Material) -> PolyMesh {
    // 2 * (2r) * (r - 1) = target  =>  r^2 - r - target/4 = 0
    let rings = ((1.0 + (1.0 + target as f64).sqrt()) / 2.0).round().max(2.0) as u32;
    uv_sphere_mesh(rings * 2, rings, transform, material)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_count_formula() {
        let mesh = uv_sphere_mesh(16, 8, Mat4::IDENTITY, Material::lambert(Vec3::ONE));
        assert_eq!(mesh.triangles().len(), 2 * 16 * 7);
    }

    #[test]
    fn target_triangle_count_is_close() {
        for target in [1_000, 10_000, 100_000] {
            let n = uv_sphere_with_triangles(target, Mat4::IDENTITY, Material::lambert(Vec3::ONE))
                .triangles()
                .len();
            let error = (n as f64 - target as f64).abs() / target as f64;
            assert!(error < 0.1, "target {target}, got {n}");
        }
    }
}
