use crate::engine::pipeline::PipelineNode;

pub struct WhiteBalanceNode {
    temperature: f32,
    tint: f32,
}

impl WhiteBalanceNode {
    pub fn new(temperature: f32, tint: f32) -> Self {
        Self { temperature, tint }
    }
}

impl PipelineNode for WhiteBalanceNode {
    fn name(&self) -> &str { "white_balance" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.temperature.to_bits().hash(&mut hasher);
        self.tint.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Temperature: shift red/blue balance
            let temp_factor = self.temperature / 100.0;
            let r = (r + temp_factor * 0.1).clamp(0.0, 1.0);
            let b = (b - temp_factor * 0.1).clamp(0.0, 1.0);

            // Tint: shift green/magenta balance
            let tint_factor = self.tint / 100.0;
            let g = (g + tint_factor * 0.05).clamp(0.0, 1.0);

            let offset = i * 4;
            output[offset] = (r * 255.0) as u8;
            output[offset + 1] = (g * 255.0) as u8;
            output[offset + 2] = (b * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}
