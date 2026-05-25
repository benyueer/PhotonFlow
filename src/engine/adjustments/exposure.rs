use crate::engine::pipeline::PipelineNode;

pub struct ExposureNode {
    exposure: f32,
    contrast: f32,
    highlights: f32,
    shadows: f32,
    whites: f32,
    blacks: f32,
}

impl ExposureNode {
    pub fn new(
        exposure: f32,
        contrast: f32,
        highlights: f32,
        shadows: f32,
        whites: f32,
        blacks: f32,
    ) -> Self {
        Self {
            exposure,
            contrast,
            highlights,
            shadows,
            whites,
            blacks,
        }
    }
}

impl PipelineNode for ExposureNode {
    fn name(&self) -> &str { "exposure" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.exposure.to_bits().hash(&mut hasher);
        self.contrast.to_bits().hash(&mut hasher);
        self.highlights.to_bits().hash(&mut hasher);
        self.shadows.to_bits().hash(&mut hasher);
        self.whites.to_bits().hash(&mut hasher);
        self.blacks.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Apply exposure
            let factor = 2.0f32.powf(self.exposure);
            let mut r = r * factor;
            let mut g = g * factor;
            let mut b = b * factor;

            // Apply contrast
            let mid = 0.5;
            let contrast_factor = 1.0 + self.contrast / 100.0;
            r = mid + (r - mid) * contrast_factor;
            g = mid + (g - mid) * contrast_factor;
            b = mid + (b - mid) * contrast_factor;

            // Apply highlights/shadows
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            let highlight_mask = smoothstep(0.5, 1.0, lum);
            let shadow_mask = 1.0 - smoothstep(0.0, 0.5, lum);
            let hl_adj = highlight_mask * self.highlights / 200.0;
            let sh_adj = shadow_mask * self.shadows / 200.0;
            r += hl_adj + sh_adj;
            g += hl_adj + sh_adj;
            b += hl_adj + sh_adj;

            // Clamp and convert back
            let offset = i * 4;
            output[offset] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
