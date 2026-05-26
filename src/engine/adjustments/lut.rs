use std::fs;
use std::path::Path;
use crate::data::document::Lut3D;
use crate::engine::pipeline::PipelineNode;

impl Lut3D {
    /// Load a .cube LUT file.
    pub fn load_cube(path: &Path) -> Result<Self, String> {
        let content = fs::read_to_string(path)
            .map_err(|e| format!("Failed to read LUT file: {}", e))?;

        let mut size: usize = 0;
        let mut data = Vec::new();

        for line in content.lines() {
            let line = line.trim();

            // Skip empty lines and comments
            if line.is_empty() || line.starts_with('#') {
                continue;
            }

            // Parse LUT_3D_SIZE header
            if line.starts_with("LUT_3D_SIZE") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 2 {
                    size = parts[1].parse::<usize>()
                        .map_err(|_| format!("Invalid LUT_3D_SIZE value: {}", parts[1]))?;
                }
                continue;
            }

            // Skip other metadata lines (DOMAIN_MIN, DOMAIN_MAX, TITLE, etc.)
            if line.chars().next().map_or(false, |c| c.is_alphabetic()) {
                continue;
            }

            // Parse RGB float values
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 3 {
                let r: f32 = parts[0].parse()
                    .map_err(|_| format!("Invalid R value: {}", parts[0]))?;
                let g: f32 = parts[1].parse()
                    .map_err(|_| format!("Invalid G value: {}", parts[1]))?;
                let b: f32 = parts[2].parse()
                    .map_err(|_| format!("Invalid B value: {}", parts[2]))?;
                data.push([r, g, b]);
            }
        }

        if size == 0 {
            return Err("Missing LUT_3D_SIZE header in .cube file".to_string());
        }

        let expected = size * size * size;
        if data.len() != expected {
            return Err(format!(
                "LUT data count mismatch: expected {} ({}^3), got {}",
                expected, size, data.len()
            ));
        }

        Ok(Lut3D { size, data })
    }

    /// Nearest-neighbor lookup in the 3D LUT.
    /// Input and output values are in 0.0-1.0 range.
    pub fn lookup(&self, r: f32, g: f32, b: f32) -> (f32, f32, f32) {
        let s = self.size as f32;
        let n = self.size;

        // Clamp to [0, 1] and scale to LUT coordinates
        let ri = (r.clamp(0.0, 1.0) * (s - 1.0)).round() as usize;
        let gi = (g.clamp(0.0, 1.0) * (s - 1.0)).round() as usize;
        let bi = (b.clamp(0.0, 1.0) * (s - 1.0)).round() as usize;

        // Clamp indices
        let ri = ri.min(n - 1);
        let gi = gi.min(n - 1);
        let bi = bi.min(n - 1);

        let index = ri + gi * n + bi * n * n;
        let entry = &self.data[index];

        (entry[0], entry[1], entry[2])
    }
}

pub struct LutNode {
    lut: Lut3D,
    intensity: f32, // 0-100
}

impl LutNode {
    pub fn new(lut: Lut3D, intensity: f32) -> Self {
        Self { lut, intensity }
    }
}

impl PipelineNode for LutNode {
    fn name(&self) -> &str { "lut" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.lut.size.hash(&mut hasher);
        // Hash first and last entry as a quick fingerprint
        if !self.lut.data.is_empty() {
            self.lut.data[0][0].to_bits().hash(&mut hasher);
            self.lut.data[0][1].to_bits().hash(&mut hasher);
            self.lut.data[0][2].to_bits().hash(&mut hasher);
            let last = self.lut.data.len() - 1;
            self.lut.data[last][0].to_bits().hash(&mut hasher);
            self.lut.data[last][1].to_bits().hash(&mut hasher);
            self.lut.data[last][2].to_bits().hash(&mut hasher);
        }
        self.intensity.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let blend = self.intensity / 100.0;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            let (lut_r, lut_g, lut_b) = self.lut.lookup(r, g, b);

            // Blend between original and LUT result based on intensity
            let out_r = r + (lut_r - r) * blend;
            let out_g = g + (lut_g - g) * blend;
            let out_b = b + (lut_b - b) * blend;

            let offset = i * 4;
            output[offset]     = (out_r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (out_g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (out_b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}
