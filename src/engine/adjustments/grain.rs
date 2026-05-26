use crate::engine::pipeline::PipelineNode;

pub struct GrainNode {
    amount: f32,     // 0-100
    size: f32,       // 0-100
    roughness: f32,  // 0-100
}

impl GrainNode {
    pub fn new(amount: f32, size: f32, roughness: f32) -> Self {
        Self { amount, size, roughness }
    }
}

impl PipelineNode for GrainNode {
    fn name(&self) -> &str { "grain" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.amount.to_bits().hash(&mut hasher);
        self.size.to_bits().hash(&mut hasher);
        self.roughness.to_bits().hash(&mut hasher);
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

        // Map size 0-100 to grain scale: larger size = coarser grain
        // scale=1 means per-pixel noise, scale=16 means 16px blocks
        let scale = (1.0 + self.size / 100.0 * 15.0).max(1.0) as u32;

        // Roughness blends between fine (high-freq) and coarse (low-freq) noise
        let fine_weight = 1.0 - self.roughness / 100.0;
        let coarse_weight = self.roughness / 100.0;

        let strength = self.amount / 100.0; // 0-1

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let x = (i % w) as u32;
            let y = (i / w) as u32;

            // Fine noise: per-pixel hash
            let fine = hash_noise(x, y, 0) as f32 / u32::MAX as f32; // 0..1

            // Coarse noise: block-based hash
            let bx = x / scale;
            let by = y / scale;
            let coarse = hash_noise(bx, by, 42) as f32 / u32::MAX as f32; // 0..1

            // Blend fine and coarse based on roughness
            let noise = fine * fine_weight + coarse * coarse_weight;

            // Center noise around 0 (-0.5 to 0.5)
            let noise_centered = noise - 0.5;

            // Scale by amount
            let delta = noise_centered * strength;

            let r = chunk[0] as f32 / 255.0 + delta;
            let g = chunk[1] as f32 / 255.0 + delta;
            let b = chunk[2] as f32 / 255.0 + delta;
            let a = chunk[3];

            let offset = i * 4;
            output[offset]     = (r.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            output[offset + 3] = a;
        }
    }
}

/// Fast integer hash for deterministic noise (no external RNG).
/// Based on a simple mixing function.
fn hash_noise(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x9E3779B9)
        .wrapping_add(y.wrapping_mul(0x85EBCA77))
        .wrapping_add(seed.wrapping_mul(0xC2B2AE3D));
    h ^= h >> 16;
    h = h.wrapping_mul(0x85EBCA77);
    h ^= h >> 13;
    h = h.wrapping_mul(0xC2B2AE3D);
    h ^= h >> 16;
    h
}
