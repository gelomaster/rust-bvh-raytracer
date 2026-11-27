use glam::Vec3;
use image::RgbImage;
use std::path::Path;

#[derive(Debug)]
pub struct Texture {
    image: RgbImage,
}

impl Texture {
    pub fn load<P: AsRef<Path>>(filename: P) -> Result<Self, image::ImageError> {
        let image = image::open(filename)?.to_rgb8();

        println!("Loaded texture: {} x {}", image.width(), image.height());

        Ok(Self { image })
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
}
