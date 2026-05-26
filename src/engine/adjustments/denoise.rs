use crate::engine::pipeline::PipelineNode;

pub struct DenoiseNode {
    luminance: f32,  // 0-100
    color: f32,      // 0-100
    detail: f32,     // 0-100
}

impl DenoiseNode {
    pub fn new(luminance: f32, color: f32, detail: f32) -> Self {
        Self { luminance, color, detail }
    }
}

impl PipelineNode for DenoiseNode {
    fn name(&self) -> &str { "denoise" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.luminance.to_bits().hash(&mut hasher);
        self.color.to_bits().hash(&mut hasher);
        self.detail.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        if self.luminance <= 0.0 && self.color <= 0.0 {
            output.copy_from_slice(input);
            return;
        }

        let pixel_count = input.len() / 4;
        let w = ((pixel_count) as f32).sqrt() as usize;
        let h = if w > 0 { pixel_count / w } else { 0 };
        if w == 0 || h == 0 {
            output.copy_from_slice(input);
            return;
        }

        // Bilateral filter parameters
        // Spatial sigma: controls the size of the neighborhood
        let spatial_sigma = 2.0 + self.luminance / 100.0 * 3.0; // 2.0-5.0
        let spatial_coeff = -1.0 / (2.0 * spatial_sigma * spatial_sigma);

        // Color sigma: controls how much color difference is tolerated
        // Higher denoise value = more tolerant = smoother
        let color_sigma = 10.0 + (100.0 - self.color.min(100.0)) * 0.5; // 10-60
        let color_coeff = -1.0 / (2.0 * color_sigma * color_sigma);

        // Detail preservation: blend between denoised and original
        let detail_blend = self.detail / 100.0; // 0-1

        // 5x5 kernel radius
        let kr: i32 = 2;

        for y in 0..h {
            for x in 0..w {
                let center_idx = (y * w + x) * 4;
                let cr = input[center_idx]     as f32;
                let cg = input[center_idx + 1] as f32;
                let cb = input[center_idx + 2] as f32;
                let ca = input[center_idx + 3];

                let mut sum_r = 0.0f32;
                let mut sum_g = 0.0f32;
                let mut sum_b = 0.0f32;
                let mut total_weight = 0.0f32;

                for dy in -kr..=kr {
                    for dx in -kr..=kr {
                        let nx = (x as i32 + dx).clamp(0, w as i32 - 1) as usize;
                        let ny = (y as i32 + dy).clamp(0, h as i32 - 1) as usize;
                        let n_idx = (ny * w + nx) * 4;

                        let nr = input[n_idx]     as f32;
                        let ng = input[n_idx + 1] as f32;
                        let nb = input[n_idx + 2] as f32;

                        // Spatial weight (Gaussian based on distance)
                        let spatial_dist2 = (dx * dx + dy * dy) as f32;
                        let spatial_w = (spatial_dist2 * spatial_coeff).exp();

                        // Color weight (Gaussian based on color difference)
                        let dr = nr - cr;
                        let dg = ng - cg;
                        let db = nb - cb;
                        let color_dist2 = dr * dr + dg * dg + db * db;
                        let color_w = (color_dist2 * color_coeff).exp();

                        let weight = spatial_w * color_w;
                        sum_r += nr * weight;
                        sum_g += ng * weight;
                        sum_b += nb * weight;
                        total_weight += weight;
                    }
                }

                if total_weight > 0.0 {
                    let inv_w = 1.0 / total_weight;
                    let denoised_r = sum_r * inv_w;
                    let denoised_g = sum_g * inv_w;
                    let denoised_b = sum_b * inv_w;

                    // Blend original detail back in
                    let r = cr * detail_blend + denoised_r * (1.0 - detail_blend);
                    let g = cg * detail_blend + denoised_g * (1.0 - detail_blend);
                    let b = cb * detail_blend + denoised_b * (1.0 - detail_blend);

                    output[center_idx]     = r.clamp(0.0, 255.0) as u8;
                    output[center_idx + 1] = g.clamp(0.0, 255.0) as u8;
                    output[center_idx + 2] = b.clamp(0.0, 255.0) as u8;
                } else {
                    output[center_idx]     = input[center_idx];
                    output[center_idx + 1] = input[center_idx + 1];
                    output[center_idx + 2] = input[center_idx + 2];
                }
                output[center_idx + 3] = ca;
            }
        }
    }
}
