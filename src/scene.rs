use glam::Vec3;

use crate::light::PointLight;
use crate::ray::Ray;
use crate::shape::{HitRecord, Shape};
use crate::texture::Texture;

pub struct Scene {
    pub shapes: Vec<Box<dyn Shape>>,
    pub lights: Vec<PointLight>,
    pub textures: Vec<Texture>,
    pub background: Vec3,
}

impl Scene {
    pub fn new(background: Vec3) -> Self {
        Self {
            shapes: Vec::new(),
            lights: Vec::new(),
            textures: Vec::new(),
            background,
        }
    }

    pub fn add_shape<T: Shape + 'static>(&mut self, shape: T) {
        self.shapes.push(Box::new(shape));
    }

    pub fn add_light(&mut self, light: PointLight) {
        self.lights.push(light);
    }

    pub fn add_texture(&mut self, texture: Texture) -> usize {
        let id = self.textures.len();
        self.textures.push(texture);
        id
    }

    pub fn closest_hit(&self, ray: &Ray) -> Option<HitRecord> {
        let mut closest_t = f32::INFINITY;
        let mut closest_hit = None;

        for shape in &self.shapes {
            if let Some(hit) = shape.hit(ray) {
                if hit.t < closest_t {
                    closest_t = hit.t;
                    closest_hit = Some(hit);
                }
            }
        }

        closest_hit
    }

    pub fn is_shadowed(&self, point: Vec3, normal: Vec3, light_position: Vec3) -> bool {
        let offset_point = point + normal * 0.001;
        let to_light = light_position - offset_point;
        let light_distance = to_light.length();
        let light_direction = to_light.normalize();
        let shadow_ray = Ray::new(offset_point, light_direction);

        if let Some(hit) = self.closest_hit(&shadow_ray) {
            return hit.t < light_distance;
        }

        false
    }
}
