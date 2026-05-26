use crate::engine::pipeline::PipelineNode;

pub struct VignetteNode {
    amount: f32,    // -100 to 100
    midpoint: f32,  // 0-100
    roundness: f32, // -100 to 100
    feather: f32,   // 0-100
}

impl VignetteNode {
    pub fn new(amount: f32, midpoint: f32, roundness: f32, feather: f32) -> Self {
        Self { amount, midpoint, roundness, feather }
    }
}

impl PipelineNode for VignetteNode {
    fn name(&self) -> &str { "vignette" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.midpoint.to_bits().hash(&mut hasher);
        self.roundness.to_bits().hash(&mut hasher);
        self.feather.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        let pixel_count = input.len() / 4;
        let w = ((pixel_count) as f32).sqrt() as usize;
        let h = if w > 0 { pixel_count / w } else { 0 };
        if w == 0 || h == 0 {
            output.copy_from_slice(input);
            return;
        }

        let cx = w as f32 / 2.0;
        let cy = h as f32 / 2.0;

        // Roundness controls the elliptical shape: -100 = tall ellipse, 0 = circle, 100 = wide ellipse
        let roundness_factor = 1.0 + self.roundness / 100.0;
        let (rx, ry) = if roundness_factor >= 1.0 {
            (cx, cy / roundness_factor)
        } else {
            (cx * roundness_factor, cy)
        };

        // Midpoint and feather control the falloff
        let mid = self.midpoint / 100.0; // 0-1
        let feather = (self.feather / 100.0).max(0.001); // 0-1, avoid zero
        let inner = mid * (1.0 - feather);
        let outer = mid + (1.0 - mid) * feather;

        // Amount: negative = darken, positive = lighten
        // At 0, no effect. At -100, full darken. At +100, full lighten.
        let strength = self.amount / 100.0; // -1 to 1

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let x = (i % w) as f32;
            let y = (i / w) as f32;

            // Normalized distance from center (0 at center, 1+ at edges)
            let dx = (x - cx) / rx;
            let dy = (y - cy) / ry;
            let dist = (dx * dx + dy * dy).sqrt();

            // Smoothstep mask: 1.0 in center, 0.0 at edges
            let mask = 1.0 - smoothstep(inner, outer, dist);

            // Convert mask to vignette factor:
            // When amount < 0 (darken): factor = 1 + strength * mask (darkens edges)
            // When amount > 0 (lighten): factor = 1 - strength * mask (lightens edges)
            let factor = 1.0 - strength * mask;

            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            let offset = i * 4;
            output[offset]     = (r * factor).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
            output[offset + 1] = (g * factor).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
            output[offset + 2] = (b * factor).clamp(0.0, 1.0).mul_add(255.0, 0.5) as u8;
            output[offset + 3] = a;
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
