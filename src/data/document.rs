use serde::{Deserialize, Serialize};
use crate::engine::image::ImageStore;

#[derive(Debug, Clone)]
pub struct Document {
    image: ImageStore,
    adjustment_stack: AdjustmentStack,
}

impl Document {
    pub fn new(image: ImageStore) -> Self {
        Self {
            image,
            adjustment_stack: AdjustmentStack::default(),
        }
    }

    pub fn width(&self) -> u32 { self.image.width() }
    pub fn height(&self) -> u32 { self.image.height() }
    pub fn image(&self) -> &ImageStore { &self.image }
    pub fn image_data(&self) -> &[u8] { self.image.as_rgba() }
    pub fn adjustment_stack(&self) -> &AdjustmentStack { &self.adjustment_stack }
    pub fn adjustment_stack_mut(&mut self) -> &mut AdjustmentStack { &mut self.adjustment_stack }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AdjustmentStack {
    pub white_balance: Option<WhiteBalance>,
    pub exposure: Option<Exposure>,
    pub curves: Option<Curves>,
    pub hsl: Option<Hsl>,
    pub color_grading: Option<ColorGrading>,
    pub vignette: Option<Vignette>,
    pub grain: Option<Grain>,
    pub sharpen: Option<Sharpen>,
    pub denoise: Option<Denoise>,
    pub lut: Option<LutAdjustment>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WhiteBalance {
    pub temperature: f32, // -100 to 100
    pub tint: f32,        // -100 to 100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Exposure {
    pub exposure: f32,   // -5.0 to 5.0 EV
    pub contrast: f32,   // -100 to 100
    pub highlights: f32, // -100 to 100
    pub shadows: f32,    // -100 to 100
    pub whites: f32,     // -100 to 100
    pub blacks: f32,     // -100 to 100
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Curves {
    pub rgb: Vec<[f32; 2]>,   // Control points [input, output]
    pub red: Vec<[f32; 2]>,
    pub green: Vec<[f32; 2]>,
    pub blue: Vec<[f32; 2]>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Hsl {
    pub hue: [f32; 8],        // Per-color hue shift
    pub saturation: [f32; 8], // Per-color saturation
    pub luminance: [f32; 8],  // Per-color luminance
}

impl Default for Hsl {
    fn default() -> Self {
        Self {
            hue: [0.0; 8],
            saturation: [0.0; 8],
            luminance: [0.0; 8],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ColorGrading {
    pub shadows_hue: f32,           // 0-360
    pub shadows_saturation: f32,    // 0-100
    pub midtones_hue: f32,          // 0-360
    pub midtones_saturation: f32,   // 0-100
    pub highlights_hue: f32,        // 0-360
    pub highlights_saturation: f32, // 0-100
    pub balance: f32,               // -100 to 100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Vignette {
    pub amount: f32,    // -100 to 100 (negative=darken, positive=lighten)
    pub midpoint: f32,  // 0-100
    pub roundness: f32, // -100 to 100
    pub feather: f32,   // 0-100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Grain {
    pub amount: f32,     // 0-100
    pub size: f32,       // 0-100
    pub roughness: f32,  // 0-100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Sharpen {
    pub amount: f32,  // 0-150
    pub radius: f32,  // 0.1-3.0
    pub detail: f32,  // 0-100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Denoise {
    pub luminance: f32,  // 0-100
    pub color: f32,      // 0-100
    pub detail: f32,     // 0-100
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LutAdjustment {
    pub path: Option<String>,  // Path to .cube file
    pub intensity: f32,        // 0-100
    #[serde(skip)]
    pub lut_data: Option<Lut3D>,
}

#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub data: Vec<[f32; 3]>, // size^3 entries, values 0.0-1.0
}

impl AdjustmentStack {
    pub fn is_empty(&self) -> bool {
        self.white_balance.is_none()
            && self.exposure.is_none()
            && self.curves.is_none()
            && self.hsl.is_none()
            && self.color_grading.is_none()
            && self.vignette.is_none()
            && self.grain.is_none()
            && self.sharpen.is_none()
            && self.denoise.is_none()
            && self.lut.is_none()
    }

    pub fn len(&self) -> usize {
        let mut count = 0;
        if self.white_balance.is_some() { count += 1; }
        if self.exposure.is_some() { count += 1; }
        if self.curves.is_some() { count += 1; }
        if self.hsl.is_some() { count += 1; }
        if self.color_grading.is_some() { count += 1; }
        if self.vignette.is_some() { count += 1; }
        if self.grain.is_some() { count += 1; }
        if self.sharpen.is_some() { count += 1; }
        if self.denoise.is_some() { count += 1; }
        if self.lut.is_some() { count += 1; }
        count
    }

    pub fn set_exposure(&mut self, exposure: Exposure) {
        self.exposure = Some(exposure);
    }

    pub fn set_white_balance(&mut self, wb: WhiteBalance) {
        self.white_balance = Some(wb);
    }

    pub fn set_curves(&mut self, curves: Curves) {
        self.curves = Some(curves);
    }

    pub fn set_hsl(&mut self, hsl: Hsl) {
        self.hsl = Some(hsl);
    }

    pub fn set_color_grading(&mut self, cg: ColorGrading) {
        self.color_grading = Some(cg);
    }

    pub fn set_vignette(&mut self, v: Vignette) {
        self.vignette = Some(v);
    }

    pub fn set_grain(&mut self, g: Grain) {
        self.grain = Some(g);
    }

    pub fn set_sharpen(&mut self, s: Sharpen) {
        self.sharpen = Some(s);
    }

    pub fn set_denoise(&mut self, d: Denoise) {
        self.denoise = Some(d);
    }

    pub fn set_lut(&mut self, lut: LutAdjustment) {
        self.lut = Some(lut);
    }
}
