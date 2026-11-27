use glam::Vec3;

use crate::ray::Ray;

/// Perspective camera used to generate viewing rays.
pub struct Camera {
    eye: Vec3,
    u: Vec3,
    v: Vec3,
    w: Vec3,
    half_width: f32,
    half_height: f32,
}

impl Camera {
    /// Creates a perspective camera.
    ///
    /// eye: camera position
    /// target: point the camera looks toward
    /// up: approximate upward direction
    /// aspect: image width / image height
    /// fov_degrees: vertical field of view in degrees
    pub fn new(eye: Vec3, target: Vec3, up: Vec3, aspect: f32, fov_degrees: f32) -> Self {
        // Camera basis.
        // w points backward from the target toward the eye.
        let w = (eye - target).normalize();

        // u points to the camera's right.
        let u = up.cross(w).normalize();

        // v points upward.
        let v = w.cross(u);

        // Convert field of view to the size of the image plane.
        let theta = fov_degrees.to_radians();
        let half_height = (theta / 2.0).tan();
        let half_width = aspect * half_height;

        Self {
            eye,
            u,
            v,
            w,
            half_width,
            half_height,
        }
    }

    /// Returns the camera position.
    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    /// Returns a viewing ray through normalized film coordinates.
    ///
    /// s and t should normally be between 0 and 1.
    pub fn ray(&self, s: f32, t: f32) -> Ray {
        // Convert [0,1] coordinates into camera-plane coordinates.
        let x = (2.0 * s - 1.0) * self.half_width;
        let y = (2.0 * t - 1.0) * self.half_height;

        // Perspective camera:
        // all rays start at eye but point in different directions.
        let direction = (-self.w + x * self.u + y * self.v).normalize();

        Ray::new(self.eye, direction)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f32 = 0.0001;

    #[test]
    fn center_ray_points_forward() {
        let camera = Camera::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y, 1.0, 90.0);

        let ray = camera.ray(0.5, 0.5);

        let expected = Vec3::new(0.0, 0.0, -1.0);

        assert!((ray.origin() - Vec3::ZERO).length() < EPSILON);
        assert!((ray.direction() - expected).length() < EPSILON);
    }

    #[test]
    fn top_right_corner_ray_is_correct() {
        let camera = Camera::new(Vec3::ZERO, Vec3::new(0.0, 0.0, -1.0), Vec3::Y, 1.0, 90.0);

        let ray = camera.ray(1.0, 1.0);

        let expected = Vec3::new(1.0, 1.0, -1.0).normalize();

        assert!((ray.direction() - expected).length() < EPSILON);
    }
}
