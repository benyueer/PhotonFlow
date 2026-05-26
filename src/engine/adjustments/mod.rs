pub mod exposure;
pub mod white_balance;
pub mod curves;
pub mod hsl;
pub mod color_grading;
pub mod vignette;
pub mod grain;
pub mod sharpen;
pub mod denoise;
pub mod lut;
pub mod tone_map;

use crate::data::document::AdjustmentStack;
use crate::engine::pipeline::AdjustmentPipeline;
use self::exposure::ExposureNode;
use self::white_balance::WhiteBalanceNode;
use self::hsl::HslNode;
use self::color_grading::ColorGradingNode;
use self::vignette::VignetteNode;
use self::grain::GrainNode;
use self::sharpen::SharpenNode;
use self::denoise::DenoiseNode;
use self::lut::LutNode;
use self::tone_map::{ToneMapNode, ToneMapMethod};

/// Apply the full adjustment stack to RGBA image data (CPU-based).
/// Returns a new RGBA buffer. The input is not modified.
pub fn apply_adjustments(
    rgba: &[u8],
    width: u32,
    height: u32,
    stack: &AdjustmentStack,
) -> Vec<u8> {
    if stack.is_empty() {
        return rgba.to_vec();
    }

    let mut pipeline = AdjustmentPipeline::new();

    if let Some(ref wb) = stack.white_balance {
        pipeline.add_node(Box::new(WhiteBalanceNode::new(wb.temperature, wb.tint)));
    }
    if let Some(ref exp) = stack.exposure {
        pipeline.add_node(Box::new(ExposureNode::new(
            exp.exposure, exp.contrast, exp.highlights,
            exp.shadows, exp.whites, exp.blacks,
        )));
    }
    if let Some(ref hsl) = stack.hsl {
        pipeline.add_node(Box::new(HslNode::new(hsl.hue, hsl.saturation, hsl.luminance)));
    }
    if let Some(ref cg) = stack.color_grading {
        pipeline.add_node(Box::new(ColorGradingNode::new(
            cg.shadows_hue, cg.shadows_saturation,
            cg.midtones_hue, cg.midtones_saturation,
            cg.highlights_hue, cg.highlights_saturation,
            cg.balance,
        )));
    }
    if let Some(ref v) = stack.vignette {
        pipeline.add_node(Box::new(VignetteNode::new(v.amount, v.midpoint, v.roundness, v.feather)));
    }
    if let Some(ref g) = stack.grain {
        pipeline.add_node(Box::new(GrainNode::new(g.amount, g.size, g.roughness)));
    }
    if let Some(ref s) = stack.sharpen {
        pipeline.add_node(Box::new(SharpenNode::new(s.amount, s.radius, s.detail)));
    }
    if let Some(ref d) = stack.denoise {
        pipeline.add_node(Box::new(DenoiseNode::new(d.luminance, d.color, d.detail)));
    }
    if let Some(ref lut_adj) = stack.lut {
        if let Some(ref lut_data) = lut_adj.lut_data {
            pipeline.add_node(Box::new(LutNode::new(lut_data.clone(), lut_adj.intensity)));
        }
    }

    // Tone mapping is always last in the pipeline
    pipeline.add_node(Box::new(ToneMapNode::new(ToneMapMethod::Aces)));

    let _ = (width, height);
    pipeline.execute(rgba)
}

/// Hash the adjustment stack values for change detection.
pub fn adjustment_hash(stack: &AdjustmentStack) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;

    macro_rules! hash_f32 {
        ($v:expr) => {
            h ^= ($v.to_bits() as u64);
            h = h.wrapping_mul(0x100000001b3);
        };
    }

    if let Some(ref wb) = stack.white_balance {
        hash_f32!(wb.temperature);
        hash_f32!(wb.tint);
    }
    if let Some(ref exp) = stack.exposure {
        hash_f32!(exp.exposure);
        hash_f32!(exp.contrast);
        hash_f32!(exp.highlights);
        hash_f32!(exp.shadows);
        hash_f32!(exp.whites);
        hash_f32!(exp.blacks);
    }
    if let Some(ref hsl) = stack.hsl {
        for i in 0..8 {
            hash_f32!(hsl.hue[i]);
            hash_f32!(hsl.saturation[i]);
            hash_f32!(hsl.luminance[i]);
        }
    }
    if let Some(ref cg) = stack.color_grading {
        hash_f32!(cg.shadows_hue);
        hash_f32!(cg.shadows_saturation);
        hash_f32!(cg.midtones_hue);
        hash_f32!(cg.midtones_saturation);
        hash_f32!(cg.highlights_hue);
        hash_f32!(cg.highlights_saturation);
        hash_f32!(cg.balance);
    }
    if let Some(ref v) = stack.vignette {
        hash_f32!(v.amount);
        hash_f32!(v.midpoint);
        hash_f32!(v.roundness);
        hash_f32!(v.feather);
    }
    if let Some(ref g) = stack.grain {
        hash_f32!(g.amount);
        hash_f32!(g.size);
        hash_f32!(g.roughness);
    }
    if let Some(ref s) = stack.sharpen {
        hash_f32!(s.amount);
        hash_f32!(s.radius);
        hash_f32!(s.detail);
    }
    if let Some(ref d) = stack.denoise {
        hash_f32!(d.luminance);
        hash_f32!(d.color);
        hash_f32!(d.detail);
    }
    if let Some(ref lut_adj) = stack.lut {
        hash_f32!(lut_adj.intensity);
        if let Some(ref p) = lut_adj.path {
            for byte in p.bytes() {
                h ^= byte as u64;
                h = h.wrapping_mul(0x100000001b3);
            }
        }
    }

    h
}
