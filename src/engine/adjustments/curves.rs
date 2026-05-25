use crate::engine::pipeline::PipelineNode;

pub struct CurvesNode {
    rgb_lut: [u8; 256],
    red_lut: [u8; 256],
    green_lut: [u8; 256],
    blue_lut: [u8; 256],
    params_hash: u64,
}

impl CurvesNode {
    pub fn new(
        rgb_points: &[[f32; 2]],
        red_points: &[[f32; 2]],
        green_points: &[[f32; 2]],
        blue_points: &[[f32; 2]],
    ) -> Self {
        let rgb_lut = build_lut(rgb_points);
        let red_lut = build_lut(red_points);
        let green_lut = build_lut(green_points);
        let blue_lut = build_lut(blue_points);

        let params_hash = compute_hash(rgb_points, red_points, green_points, blue_points);

        Self { rgb_lut, red_lut, green_lut, blue_lut, params_hash }
    }
}

fn build_lut(points: &[[f32; 2]]) -> [u8; 256] {
    let mut lut = [0u8; 256];
    if points.len() < 2 {
        for i in 0..256 {
            lut[i] = i as u8;
        }
        return lut;
    }

    for i in 0..256 {
        let x = i as f32 / 255.0;
        let y = interpolate(points, x);
        lut[i] = (y.clamp(0.0, 1.0) * 255.0) as u8;
    }
    lut
}

fn interpolate(points: &[[f32; 2]], x: f32) -> f32 {
    for i in 0..points.len() - 1 {
        if x >= points[i][0] && x <= points[i + 1][0] {
            let t = (x - points[i][0]) / (points[i + 1][0] - points[i][0]);
            return points[i][1] + t * (points[i + 1][1] - points[i][1]);
        }
    }
    points.last().map_or(x, |p| p[1])
}

fn compute_hash(
    rgb: &[[f32; 2]],
    red: &[[f32; 2]],
    green: &[[f32; 2]],
    blue: &[[f32; 2]],
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for p in rgb { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in red { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in green { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    for p in blue { p[0].to_bits().hash(&mut hasher); p[1].to_bits().hash(&mut hasher); }
    hasher.finish()
}

impl PipelineNode for CurvesNode {
    fn name(&self) -> &str { "curves" }
    fn params_hash(&self) -> u64 { self.params_hash }

    fn execute(&self, input: &[u8], output: &mut [u8]) {
        for (i, chunk) in input.chunks_exact(4).enumerate() {
            let r = chunk[0] as usize;
            let g = chunk[1] as usize;
            let b = chunk[2] as usize;
            let a = chunk[3];

            let offset = i * 4;
            output[offset] = self.red_lut[self.rgb_lut[r] as usize];
            output[offset + 1] = self.green_lut[self.rgb_lut[g] as usize];
            output[offset + 2] = self.blue_lut[self.rgb_lut[b] as usize];
            output[offset + 3] = a;
        }
    }
}
