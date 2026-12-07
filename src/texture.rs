use glam::{Vec3, Vec4};
use image::RgbaImage;
use std::path::Path;

#[derive(Debug)]
pub struct Texture {
    image: RgbaImage,
    /// True for mesh color textures (the car parts): sRGB colors converted
    /// to linear light, OBJ texture coordinates, repeating. False for the
    /// Earth map, which keeps its original sampling.
    mesh: bool,
}

impl Texture {
    pub fn load<P: AsRef<Path>>(filename: P) -> Result<Self, image::ImageError> {
        let image = image::open(filename)?.to_rgba8();

        println!("Loaded texture: {} x {}", image.width(), image.height());

        Ok(Self { image, mesh: false })
    }

    /// Loads a color texture for a mesh (sRGB file, used in linear space).
    pub fn load_srgb<P: AsRef<Path>>(filename: P) -> Result<Self, image::ImageError> {
        let image = image::open(filename)?.to_rgba8();
        Ok(Self { image, mesh: true })
    }

    pub fn is_mesh_texture(&self) -> bool {
        self.mesh
    }

    pub fn sample(&self, u: f32, v: f32) -> Vec3 {
        let width = self.image.width();
        let height = self.image.height();

        // Wrap around horizontally and clamp at the poles vertically.
        let u = u.rem_euclid(1.0);
        let v = v.clamp(0.0, 1.0);

        let x = (u * (width - 1) as f32).round() as u32;
        let y = (v * (height - 1) as f32).round() as u32;

        let pixel = self.image.get_pixel(x, y);

        Vec3::new(
            pixel[0] as f32 / 255.0,
            pixel[1] as f32 / 255.0,
            pixel[2] as f32 / 255.0,
        )
    }

    fn texel(&self, x: i64, y: i64) -> Vec4 {
        let (w, h) = (self.image.width() as i64, self.image.height() as i64);
        let p = self.image.get_pixel(x.rem_euclid(w) as u32, y.rem_euclid(h) as u32);
        let c = Vec4::new(p[0] as f32, p[1] as f32, p[2] as f32, p[3] as f32) / 255.0;
        if self.mesh {
            Vec4::new(srgb_to_linear(c.x), srgb_to_linear(c.y), srgb_to_linear(c.z), c.w)
        } else {
            c
        }
    }

    /// Bilinear sample with OBJ texture coordinates (v = 0 at the bottom of
    /// the image) that repeat outside [0, 1]. Returns linear RGB + alpha.
    pub fn sample_rgba(&self, u: f32, v: f32) -> Vec4 {
        let (w, h) = (self.image.width() as f32, self.image.height() as f32);
        let x = u * w - 0.5;
        let y = (1.0 - v) * h - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);

        let top = self.texel(x0, y0).lerp(self.texel(x0 + 1, y0), fx);
        let bottom = self.texel(x0, y0 + 1).lerp(self.texel(x0 + 1, y0 + 1), fx);
        top.lerp(bottom, fy)
    }
}

fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}
