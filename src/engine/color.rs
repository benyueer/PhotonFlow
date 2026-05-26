use lcms2::{Profile, Transform, PixelFormat};
use std::path::Path;

pub struct ColorManager {
    srgb_profile: Profile,
    display_profile: Option<Profile>,
}

impl ColorManager {
    pub fn new() -> Self {
        Self {
            srgb_profile: Profile::new_srgb(),
            display_profile: None,
        }
    }

    pub fn load_display_profile(&mut self, path: &Path) -> Result<(), String> {
        let data = std::fs::read(path)
            .map_err(|e| format!("Failed to read ICC profile: {}", e))?;
        self.display_profile = Some(
            Profile::new_icc(&data)
                .map_err(|e| format!("Invalid ICC profile: {}", e))?
        );
        Ok(())
    }

    pub fn has_display_profile(&self) -> bool {
        self.display_profile.is_some()
    }

    pub fn clear_display_profile(&mut self) {
        self.display_profile = None;
    }

    /// Convert RGBA pixels from sRGB to display profile (soft proofing).
    pub fn soft_proof(&self, rgba: &mut [u8]) {
        if let Some(ref display) = self.display_profile {
            let transform = Transform::new(
                &self.srgb_profile,
                PixelFormat::RGBA_8,
                display,
                PixelFormat::RGBA_8,
                lcms2::Intent::Perceptual,
            ).expect("Failed to create color transform");

            for chunk in rgba.chunks_mut(4096 * 4) {
                let mut output = vec![0u8; chunk.len()];
                transform.transform_pixels(chunk, &mut output);
                chunk.copy_from_slice(&output);
            }
        }
    }
}
