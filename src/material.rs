use glam::Vec3;

/// Surface description used by the shader.
///
/// `diffuse`, `specular` and `shininess` are the original Blinn-Phong terms.
/// The other fields default to zero, so a plain `Material::new` behaves
/// exactly as before (no reflection, opaque, no glow).
#[derive(Clone, Copy, Debug)]
pub struct Material {
    pub diffuse: Vec3,
    pub specular: Vec3,
    pub shininess: f32,
    /// Reflectance straight on (Schlick's F0). The shader raises it toward
    /// 1 at grazing angles (Fresnel), so 0.04 gives a clear-coat look and
    /// 0.6+ gives a metal.
    pub reflectivity: f32,
    /// Blur of the mirror reflection (0 = perfect mirror).
    pub roughness: f32,
    /// Fraction of light that passes straight through (thin glass).
    /// The diffuse color tints the light that passes.
    pub transmission: f32,
    /// Light the surface gives off by itself (light fixtures).
    pub emission: Vec3,
    /// 0 = dielectric (paint, plastic), 1 = metal. Metals tint their
    /// reflection with the surface color and have little diffuse color.
    pub metallic: f32,
    /// Texture alpha below 0.5 cuts a hole in the surface (badges, grille mesh).
    pub cutout: bool,
}

impl Material {
    pub fn new(diffuse: Vec3, specular: Vec3, shininess: f32) -> Self {
        Self {
            diffuse,
            specular,
            shininess,
            reflectivity: 0.0,
            roughness: 0.0,
            transmission: 0.0,
            emission: Vec3::ZERO,
            metallic: 0.0,
            cutout: false,
        }
    }

    pub fn lambert(diffuse: Vec3) -> Self {
        Self::new(diffuse, Vec3::ZERO, 1.0)
    }

    /// Adds a Fresnel reflection with the given straight-on reflectance and blur.
    pub fn with_reflection(mut self, reflectivity: f32, roughness: f32) -> Self {
        self.reflectivity = reflectivity;
        self.roughness = roughness;
        self
    }

    /// Makes the surface thin see-through glass, tinted by `diffuse`.
    pub fn with_transmission(mut self, transmission: f32) -> Self {
        self.transmission = transmission;
        self
    }

    pub fn with_metallic(mut self, metallic: f32) -> Self {
        self.metallic = metallic;
        self
    }

    pub fn with_cutout(mut self) -> Self {
        self.cutout = true;
        self
    }

    pub fn with_emission(mut self, emission: Vec3) -> Self {
        self.emission = emission;
        self
    }

    /// Color that light picks up when it passes through this glass.
    pub fn diffuse_tint(&self) -> Vec3 {
        // Glass stores a dark diffuse color (what you see reflected off it);
        // the transmitted tint is that color normalized to its brightest channel.
        let max = self.diffuse.max_element();
        if max > 0.0 { self.diffuse / max } else { Vec3::ONE }
    }
}
