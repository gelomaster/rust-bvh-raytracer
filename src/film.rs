use image::{ImageResult, Rgb, RgbImage};
use std::path::Path;

/// Stores the pixels of the rendered image.
pub struct Film {
    width: u32,
    height: u32,
    image: RgbImage,
}

impl Film {
    /// Creates a new blank film.
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            image: RgbImage::new(width, height),
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Sets the color of one pixel.
    pub fn set_pixel(&mut self, x: u32, y: u32, color: Rgb<u8>) {
        self.image.put_pixel(x, y, color);
    }

    /// Gets the color of one pixel (used by the tests).
    #[cfg(test)]
    pub fn get_pixel(&self, x: u32, y: u32) -> Rgb<u8> {
        *self.image.get_pixel(x, y)
    }

    /// Number of pixels that differ between two films of the same size.
    /// Used to check that two renderers produce identical images.
    pub fn diff_count(&self, other: &Film) -> usize {
        assert_eq!((self.width, self.height), (other.width, other.height));
        self.image
            .pixels()
            .zip(other.image.pixels())
            .filter(|(a, b)| a != b)
            .count()
    }

    /// Saves the film as an image file.
    pub fn save<P: AsRef<Path>>(&self, filename: P) -> ImageResult<()> {
        self.image.save(filename)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn set_and_get_pixel() {
        let mut film = Film::new(10, 10);

        let red = Rgb([255, 0, 0]);

        film.set_pixel(3, 4, red);

        assert_eq!(film.get_pixel(3, 4), red);
    }

    #[test]
    fn save_png_file() {
        let mut film = Film::new(2, 2);

        film.set_pixel(0, 0, Rgb([255, 0, 0]));
        film.set_pixel(1, 0, Rgb([0, 255, 0]));
        film.set_pixel(0, 1, Rgb([0, 0, 255]));
        film.set_pixel(1, 1, Rgb([255, 255, 255]));

        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();

        let path = std::env::temp_dir().join(format!("film_test_{unique}.png"));

        film.save(&path).unwrap();

        assert!(path.exists());

        // Open the saved file to verify that it is a real image.
        let loaded = image::open(&path).unwrap().to_rgb8();

        assert_eq!(loaded.width(), 2);
        assert_eq!(loaded.height(), 2);
        assert_eq!(*loaded.get_pixel(0, 0), Rgb([255, 0, 0]));

        fs::remove_file(path).unwrap();
    }
}
