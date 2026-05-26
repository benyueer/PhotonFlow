use crate::engine::pipeline::PipelineNode;

pub struct SharpenNode {
    amount: f32,  // 0-150
    radius: f32,  // 0.1-3.0
    detail: f32,  // 0-100
}

impl SharpenNode {
    pub fn new(amount: f32, radius: f32, detail: f32) -> Self {
        Self { amount, radius, detail }
    }
}

impl PipelineNode for SharpenNode {
    fn name(&self) -> &str { "sharpen" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.radius.to_bits().hash(&mut hasher);
        self.detail.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        if self.amount <= 0.0 {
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

        // Build 1D Gaussian kernel from radius
        let radius = self.radius.max(0.1);
        let kernel_radius = (radius * 2.0).ceil() as i32; // kernel half-size
        let sigma = radius;
        let sigma2 = 2.0 * sigma * sigma;

        let mut kernel = Vec::new();
        let mut kernel_sum = 0.0f32;
        for i in -kernel_radius..=kernel_radius {
            let w_val = (-(i as f32 * i as f32) / sigma2).exp();
            kernel.push(w_val);
            kernel_sum += w_val;
        }
        // Normalize
        for k in kernel.iter_mut() {
            *k /= kernel_sum;
        }

        // Separable blur: first horizontal pass, then vertical pass
        // Allocate temp buffer for intermediate result
        let mut blurred = vec![0.0f32; pixel_count * 3]; // RGB float

        // Horizontal pass
        let mut temp = vec![0.0f32; pixel_count * 3];
        for y in 0..h {
            for x in 0..w {
                let mut r_sum = 0.0f32;
                let mut g_sum = 0.0f32;
                let mut b_sum = 0.0f32;
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sx = (x as i32 + ki as i32 - kernel_radius).clamp(0, w as i32 - 1) as usize;
                    let idx = (y * w + sx) * 4;
                    r_sum += input[idx]     as f32 * kw;
                    g_sum += input[idx + 1] as f32 * kw;
                    b_sum += input[idx + 2] as f32 * kw;
                }
                let out_idx = (y * w + x) * 3;
                temp[out_idx]     = r_sum;
                temp[out_idx + 1] = g_sum;
                temp[out_idx + 2] = b_sum;
            }
        }

        // Vertical pass
        for y in 0..h {
            for x in 0..w {
                let mut r_sum = 0.0f32;
                let mut g_sum = 0.0f32;
                let mut b_sum = 0.0f32;
                for (ki, &kw) in kernel.iter().enumerate() {
                    let sy = (y as i32 + ki as i32 - kernel_radius).clamp(0, h as i32 - 1) as usize;
                    let idx = (sy * w + x) * 3;
                    r_sum += temp[idx]     * kw;
                    g_sum += temp[idx + 1] * kw;
                    b_sum += temp[idx + 2] * kw;
                }
                let out_idx = (y * w + x) * 3;
                blurred[out_idx]     = r_sum;
                blurred[out_idx + 1] = g_sum;
                blurred[out_idx + 2] = b_sum;
            }
        }

        // USM: output = input + amount * (input - blurred)
        // detail parameter scales the sharpening: at 0, only coarse edges; at 100, fine detail too
        // We use detail as a multiplier on the mask strength
        let amount = self.amount / 100.0; // 0-1.5
        let detail_factor = 0.5 + self.detail / 200.0; // 0.5-1.0

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let idx = i * 3;
            let r_in = chunk[0] as f32;
            let g_in = chunk[1] as f32;
            let b_in = chunk[2] as f32;
            let a = chunk[3];

            let r_diff = r_in - blurred[idx];
            let g_diff = g_in - blurred[idx + 1];
            let b_diff = b_in - blurred[idx + 2];

            let r = r_in + r_diff * amount * detail_factor;
            let g = g_in + g_diff * amount * detail_factor;
            let b = b_in + b_diff * amount * detail_factor;

            let offset = i * 4;
            output[offset]     = r.clamp(0.0, 255.0) as u8;
            output[offset + 1] = g.clamp(0.0, 255.0) as u8;
            output[offset + 2] = b.clamp(0.0, 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}
