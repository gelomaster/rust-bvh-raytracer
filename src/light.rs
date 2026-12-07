use glam::Vec3;

/// A light source. With zero `edge_u`/`edge_v` it is a point light (hard
/// shadows). With nonzero edges it is a rectangle centered on `position`
/// spanning `position ± edge_u/2 ± edge_v/2`, and the renderer averages
/// several shadow rays over it to get soft shadows.
#[derive(Clone, Copy, Debug)]
pub struct PointLight {
    pub position: Vec3,
    pub color: Vec3,
    pub intensity: f32,
    pub edge_u: Vec3,
    pub edge_v: Vec3,
}

impl PointLight {
    pub fn new(position: Vec3, color: Vec3, intensity: f32) -> Self {
        Self {
            position,
            color,
            intensity,
            edge_u: Vec3::ZERO,
            edge_v: Vec3::ZERO,
        }
    }

    /// Rectangular area light centered on `center` with sides `edge_u` and `edge_v`.
    pub fn area(center: Vec3, edge_u: Vec3, edge_v: Vec3, color: Vec3, intensity: f32) -> Self {
        Self {
            position: center,
            color,
            intensity,
            edge_u,
            edge_v,
        }
    }

    pub fn is_area(&self) -> bool {
        self.edge_u != Vec3::ZERO || self.edge_v != Vec3::ZERO
    }

    /// Point on the light for the sample (a, b) in [0, 1)^2.
    pub fn sample_point(&self, a: f32, b: f32) -> Vec3 {
        self.position + self.edge_u * (a - 0.5) + self.edge_v * (b - 0.5)
    }
}
