use glam::Vec3;

use crate::aabb::Aabb;
use crate::ray::Ray;
use crate::triangle::{Triangle, TriangleHit};

const LEAF_SIZE: usize = 4;

pub struct Bvh {
    root: Node,
}

struct Node {
    bounds: Aabb,
    kind: NodeKind,
}

enum NodeKind {
    Leaf(Vec<usize>),
    Branch { left: Box<Node>, right: Box<Node> },
}

struct BuildTriangle {
    index: usize,
    min: Vec3,
    max: Vec3,
    centroid: Vec3,
}

impl Bvh {
    pub fn build(vertices: &[Vec3], triangles: &[Triangle]) -> Option<Self> {
        if triangles.is_empty() {
            return None;
        }

        let mut entries: Vec<_> = triangles
            .iter()
            .enumerate()
            .map(|(index, triangle)| {
                let [a, b, c] = triangle.vertex_indices.map(|i| vertices[i]);
                BuildTriangle {
                    index,
                    min: a.min(b).min(c),
                    max: a.max(b).max(c),
                    centroid: (a + b + c) / 3.0,
                }
            })
            .collect();

        Some(Self {
            root: Node::build(&mut entries),
        })
    }

    /// Returns the original triangle index and hit for a mesh-local ray.
    pub fn hit(
        &self,
        ray: &Ray,
        vertices: &[Vec3],
        triangles: &[Triangle],
    ) -> Option<(usize, TriangleHit)> {
        let mut best = None;
        self.root.trace(ray, vertices, triangles, &mut best, &mut [0, 0]);
        best
    }

    /// Same traversal as `hit`, but returns how many boxes and triangles
    /// were tested.
    pub fn ray_cost(&self, ray: &Ray, vertices: &[Vec3], triangles: &[Triangle]) -> (u64, u64) {
        let mut best = None;
        let mut tests = [0, 0];
        self.root.trace(ray, vertices, triangles, &mut best, &mut tests);
        (tests[0], tests[1])
    }
}

impl Node {
    fn build(entries: &mut [BuildTriangle]) -> Self {
        let mut min = entries[0].min;
        let mut max = entries[0].max;
        let mut centroid_min = entries[0].centroid;
        let mut centroid_max = entries[0].centroid;

        for entry in &entries[1..] {
            min = min.min(entry.min);
            max = max.max(entry.max);
            centroid_min = centroid_min.min(entry.centroid);
            centroid_max = centroid_max.max(entry.centroid);
        }

        // Give shared edges and flat bounds room for floating-point rounding.
        let padding = min.abs().max(max.abs()).max(Vec3::ONE) * (8.0 * f32::EPSILON);
        let bounds = Aabb::new(min - padding, max + padding);

        let kind = if entries.len() <= LEAF_SIZE {
            NodeKind::Leaf(entries.iter().map(|entry| entry.index).collect())
        } else {
            let spread = centroid_max - centroid_min;
            let axis = if spread.x >= spread.y && spread.x >= spread.z {
                0
            } else if spread.y >= spread.z {
                1
            } else {
                2
            };

            let middle = entries.len() / 2;
            entries.select_nth_unstable_by(middle, |a, b| {
                a.centroid[axis].total_cmp(&b.centroid[axis])
            });
            let (left, right) = entries.split_at_mut(middle);

            NodeKind::Branch {
                left: Box::new(Self::build(left)),
                right: Box::new(Self::build(right)),
            }
        };

        Self { bounds, kind }
    }

    fn trace(
        &self,
        ray: &Ray,
        vertices: &[Vec3],
        triangles: &[Triangle],
        best: &mut Option<(usize, TriangleHit)>,
        tests: &mut [u64; 2],
    ) {
        tests[0] += 1;
        let t_max = best.as_ref().map_or(f32::INFINITY, |(_, hit)| hit.t);
        if self.bounds.hit(ray, 0.0, t_max).is_none() {
            return;
        }

        match &self.kind {
            NodeKind::Leaf(indices) => {
                tests[1] += indices.len() as u64;
                for &index in indices {
                    let Some(hit) = triangles[index].hit(ray, vertices) else {
                        continue;
                    };

                    // Match brute force by keeping the lowest index on an exact tie.
                    if hit.t.is_finite()
                        && best.as_ref().is_none_or(|(best_index, best_hit)| {
                            hit.t < best_hit.t || (hit.t == best_hit.t && index < *best_index)
                        })
                    {
                        *best = Some((index, hit));
                    }
                }
            }
            NodeKind::Branch { left, right } => {
                left.trace(ray, vertices, triangles, best, tests);
                right.trace(ray, vertices, triangles, best, tests);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_mesh_has_no_tree() {
        assert!(Bvh::build(&[], &[]).is_none());
    }

    #[test]
    fn finds_the_closest_hit_in_the_second_branch() {
        let mut vertices = Vec::new();
        let mut triangles = Vec::new();
        for depth in [6.0, 5.0, 4.0, 3.0, 2.0, 1.0] {
            let first = vertices.len();
            vertices.extend([
                Vec3::new(-1.0, -1.0, -depth),
                Vec3::new(1.0, -1.0, -depth),
                Vec3::new(0.0, 1.0, -depth),
            ]);
            triangles.push(Triangle::new([first, first + 1, first + 2], [0; 3]));
        }

        let bvh = Bvh::build(&vertices, &triangles).unwrap();
        let ray = Ray::new(Vec3::ZERO, -Vec3::Z);
        let (index, hit) = bvh.hit(&ray, &vertices, &triangles).unwrap();

        assert_eq!(index, 5);
        assert_eq!(hit.t, 1.0);

        let miss = Ray::new(Vec3::new(3.0, 0.0, 0.0), -Vec3::Z);
        assert!(bvh.hit(&miss, &vertices, &triangles).is_none());
    }

    #[test]
    fn equal_hits_keep_the_first_triangle_even_if_visited_second() {
        let vertices = [
            Vec3::new(-1.0, -1.0, -2.0),
            Vec3::new(3.0, -1.0, -2.0),
            Vec3::new(0.0, 1.0, -2.0),
            Vec3::new(-3.0, -1.0, -2.0),
            Vec3::new(1.0, -1.0, -2.0),
        ];
        let mut triangles = vec![Triangle::new([0, 1, 2], [0; 3])];
        for _ in 0..4 {
            triangles.push(Triangle::new([3, 4, 2], [0; 3]));
        }

        let bvh = Bvh::build(&vertices, &triangles).unwrap();
        let ray = Ray::new(Vec3::ZERO, -Vec3::Z);
        let (index, hit) = bvh.hit(&ray, &vertices, &triangles).unwrap();

        assert_eq!(index, 0);
        assert_eq!(hit.t, 2.0);
    }
}
