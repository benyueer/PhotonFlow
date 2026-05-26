use crate::engine::pipeline::PipelineNode;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToneMapMethod {
    Aces,
    Reinhard,
    Linear,
}

pub struct ToneMapNode {
    method: ToneMapMethod,
}

impl ToneMapNode {
    pub fn new(method: ToneMapMethod) -> Self {
        Self { method }
    }
}

impl PipelineNode for ToneMapNode {
    fn name(&self) -> &str {
        "tone_map"
    }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        (self.method as u8).hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;

            let (r, g, b) = match self.method {
                ToneMapMethod::Aces => (aces(r), aces(g), aces(b)),
                ToneMapMethod::Reinhard => (reinhard(r), reinhard(g), reinhard(b)),
                ToneMapMethod::Linear => (r, g, b),
            };

            let offset = i * 4;
            output[offset] = (r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = chunk[3];
        }
    }
}

fn aces(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

fn reinhard(x: f32) -> f32 {
    x / (1.0 + x)
}
