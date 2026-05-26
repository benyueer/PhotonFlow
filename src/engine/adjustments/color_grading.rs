use crate::engine::pipeline::PipelineNode;

pub struct ColorGradingNode {
    shadows_hue: f32,
    shadows_saturation: f32,
    midtones_hue: f32,
    midtones_saturation: f32,
    highlights_hue: f32,
    highlights_saturation: f32,
    balance: f32,
}

impl ColorGradingNode {
    pub fn new(
        shadows_hue: f32,
        shadows_saturation: f32,
        midtones_hue: f32,
        midtones_saturation: f32,
        highlights_hue: f32,
        highlights_saturation: f32,
        balance: f32,
    ) -> Self {
        Self {
            shadows_hue,
            shadows_saturation,
            midtones_hue,
            midtones_saturation,
            highlights_hue,
            highlights_saturation,
            balance,
        }
    }
}

impl PipelineNode for ColorGradingNode {
    fn name(&self) -> &str { "color_grading" }

    fn params_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        self.shadows_hue.to_bits().hash(&mut hasher);
        self.shadows_saturation.to_bits().hash(&mut hasher);
        self.midtones_hue.to_bits().hash(&mut hasher);
        self.midtones_saturation.to_bits().hash(&mut hasher);
        self.highlights_hue.to_bits().hash(&mut hasher);
        self.highlights_saturation.to_bits().hash(&mut hasher);
        self.balance.to_bits().hash(&mut hasher);
        hasher.finish()
    }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        // Pre-compute zone tint colors (RGB 0-1)
        let (sr, sg, sb) = hsl_to_rgb(
            self.shadows_hue / 360.0,
            self.shadows_saturation / 100.0,
            0.5,
        );
        let (mr, mg, mb) = hsl_to_rgb(
            self.midtones_hue / 360.0,
            self.midtones_saturation / 100.0,
            0.5,
        );
        let (hr, hg, hb) = hsl_to_rgb(
            self.highlights_hue / 360.0,
            self.highlights_saturation / 100.0,
            0.5,
        );

        // Balance shifts the midpoint between shadows and highlights.
        // balance -100..100 maps to a luminance pivot of 0.25..0.75
        let balance_norm = self.balance / 100.0; // -1..1
        let pivot = 0.5 + balance_norm * 0.25;

        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as f32 / 255.0;
            let g = chunk[1] as f32 / 255.0;
            let b = chunk[2] as f32 / 255.0;
            let a = chunk[3];

            // Luminance (Rec. 709)
            let lum = 0.2126 * r + 0.7152 * g + 0.0722 * b;

            // Compute zone weights with smooth transitions.
            // Shadows: strongest at lum=0, fades by pivot
            // Highlights: strongest at lum=1, fades by pivot
            // Midtones: strongest at pivot, fades toward 0 and 1
            let shadow_w = 1.0 - smoothstep(0.0, pivot, lum);
            let highlight_w = smoothstep(pivot, 1.0, lum);
            let midtone_w = 1.0 - shadow_w - highlight_w;

            // Blend tints additively (subtle color wash)
            let strength = 0.25; // Overall intensity of the grading
            let out_r = r + (sr * shadow_w + mr * midtone_w + hr * highlight_w - 0.5) * strength;
            let out_g = g + (sg * shadow_w + mg * midtone_w + hg * highlight_w - 0.5) * strength;
            let out_b = b + (sb * shadow_w + mb * midtone_w + hb * highlight_w - 0.5) * strength;

            let offset = i * 4;
            output[offset] = (out_r.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 1] = (out_g.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 2] = (out_b.clamp(0.0, 1.0) * 255.0) as u8;
            output[offset + 3] = a;
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
    if t < 1.0 / 6.0 {
        p + (q - p) * 6.0 * t
    } else if t < 1.0 / 2.0 {
        q
    } else if t < 2.0 / 3.0 {
        p + (q - p) * (2.0 / 3.0 - t) * 6.0
    } else {
        p
    }
}
