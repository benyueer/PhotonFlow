use crate::engine::pipeline::PipelineNode;

pub struct HslNode {
    hue: [f32; 8],
    saturation: [f32; 8],
    luminance: [f32; 8],
}

impl HslNode {
    pub fn new(hue: [f32; 8], saturation: [f32; 8], luminance: [f32; 8]) -> Self {
        Self { hue, saturation, luminance }
    }
}

impl PipelineNode for HslNode {
    fn name(&self) -> &str { "hsl" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        for v in &self.hue { v.to_bits().hash(&mut hasher); }
        for v in &self.saturation { v.to_bits().hash(&mut hasher); }
        for v in &self.luminance { v.to_bits().hash(&mut hasher); }
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            let (h, s, l) = rgb_to_hsl(r, g, b);
            let bucket = hue_to_bucket(h);

            let h = (h + self.hue[bucket] / 360.0).rem_euclid(1.0);
            let s = (s * (1.0 + self.saturation[bucket] / 100.0)).clamp(0.0, 1.0);
            let l = (l + self.luminance[bucket] / 200.0).clamp(0.0, 1.0);

            let (r, g, b) = hsl_to_rgb(h, s, l);

            let offset = i * 4;
            output[offset] = (r * 255.0) as u8;
            output[offset + 1] = (g * 255.0) as u8;
            output[offset + 2] = (b * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

fn hue_to_bucket(h: f32) -> usize {
    let deg = h * 360.0;
    if deg < 22.5 { 0 }
    else if deg < 67.5 { 1 }
    else if deg < 112.5 { 2 }
    else if deg < 157.5 { 3 }
    else if deg < 202.5 { 4 }
    else if deg < 247.5 { 5 }
    else if deg < 292.5 { 6 }
    else if deg < 337.5 { 7 }
    else { 0 }
}

fn rgb_to_hsl(r: f32, g: f32, b: f32) -> (f32, f32, f32) {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;

    if max == min {
        return (0.0, 0.0, l);
    }

    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };

    let h = if max == r {
        ((g - b) / d + if g < b { 6.0 } else { 0.0 }) / 6.0
    } else if max == g {
        ((b - r) / d + 2.0) / 6.0
    } else {
        ((r - g) / d + 4.0) / 6.0
    };

    (h, s, l)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> (f32, f32, f32) {
    if s == 0.0 {
        return (l, l, l);
    }

    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;

    let r = hue_to_rgb(p, q, h + 1.0 / 3.0);
    let g = hue_to_rgb(p, q, h);
    let b = hue_to_rgb(p, q, h - 1.0 / 3.0);

    (r, g, b)
}

fn hue_to_rgb(p: f32, q: f32, t: f32) -> f32 {
    let t = t.rem_euclid(1.0);
    if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t }
    else if t < 1.0 / 2.0 { q }
    else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 }
    else { p }
}
