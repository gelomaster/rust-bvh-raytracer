use glam::Vec3;

use crate::light::PointLight;
use crate::ray::Ray;
use crate::render::is_cut_out;
use crate::shape::{HitRecord, Shape};
use crate::texture::Texture;

/// Quality settings for `render::trace_pixel`.
///
/// The defaults reproduce the original renderer exactly (one ray through
/// each pixel center, hard shadows, no reflections, linear output), so the
/// Earth scene, the benchmarks and the BVH checks are unchanged. The garage
/// hero render turns the extra features on.
#[derive(Clone, Copy, Debug)]
pub struct RenderSettings {
    /// Camera rays per pixel (antialiasing). Rounded down to a square
    /// number so the samples form a jittered n x n grid.
    pub samples_per_pixel: u32,
    /// Shadow rays per area light at each shading point.
    pub light_samples: u32,
    /// How many reflection / glass bounces a ray may take.
    pub max_depth: u32,
    /// Ambient occlusion rays per shading point (0 = flat ambient).
    pub ao_samples: u32,
    /// How far an ambient occlusion ray looks for blockers (meters).
    pub ao_distance: f32,
    /// Strength of the ambient term, relative to the diffuse color.
    pub ambient: f32,
    /// Filmic tone mapping + sRGB gamma instead of a plain clamp.
    pub tone_map: bool,
    /// Brightness multiplier applied before tone mapping.
    pub exposure: f32,
    /// Trace shadow rays (the viewer turns them off while moving).
    pub shadows: bool,
}

impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            samples_per_pixel: 1,
            light_samples: 1,
            max_depth: 0,
            ao_samples: 0,
            ao_distance: 1.0,
            ambient: 0.08,
            tone_map: false,
            exposure: 1.0,
            shadows: true,
        }
    }
}

pub struct Scene {
    pub shapes: Vec<Box<dyn Shape>>,
    pub lights: Vec<PointLight>,
    pub textures: Vec<Texture>,
    pub background: Vec3,
    pub settings: RenderSettings,
}

impl Scene {
    pub fn new(background: Vec3) -> Self {
        Self {
            shapes: Vec::new(),
            lights: Vec::new(),
            textures: Vec::new(),
            background,
            settings: RenderSettings::default(),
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

    /// Like `closest_hit`, but steps through the transparent parts of
    /// cut-out textures (badges, grille mesh).
    pub fn closest_visible_hit(&self, ray: &Ray) -> Option<HitRecord> {
        let direction = ray.direction();
        let mut hit = self.closest_hit(ray)?;
        for _ in 0..8 {
            if !is_cut_out(&hit, self) {
                return Some(hit);
            }
            hit = self.closest_hit(&Ray::new(hit.point + direction.normalize() * 0.001, direction))?;
        }
        Some(hit)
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

    /// How much light gets from `point` to `light_position`: 1 if nothing
    /// is in the way, 0 if an opaque object blocks it, and in between (tinted)
    /// when only see-through glass is in the way.
    pub fn light_transmittance(&self, point: Vec3, normal: Vec3, light_position: Vec3) -> Vec3 {
        let mut origin = point + normal * 0.001;
        let mut throughput = Vec3::ONE;

        // A ray can pass through a few glass panes (e.g. both sides of a car).
        for _ in 0..8 {
            let to_light = light_position - origin;
            let light_distance = to_light.length();
            let direction = to_light / light_distance;

            match self.closest_hit(&Ray::new(origin, direction)) {
                Some(hit) if hit.t < light_distance => {
                    let m = hit.material;
                    if is_cut_out(&hit, self) {
                        origin = hit.point + direction * 0.001;
                        continue;
                    }
                    if m.transmission <= 0.0 {
                        return Vec3::ZERO;
                    }
                    throughput *= m.diffuse_tint() * m.transmission;
                    origin = hit.point + direction * 0.001;
                }
                _ => return throughput,
            }
        }

        Vec3::ZERO
    }

    /// True if anything (glass included) is closer than `max_distance`
    /// along the ray. Used for ambient occlusion.
    pub fn occluded_within(&self, ray: &Ray, max_distance: f32) -> bool {
        self.shapes.iter().any(|shape| {
            shape
                .hit(ray)
                .is_some_and(|hit| hit.t < max_distance && hit.material.transmission <= 0.0)
        })
    }
}
