use std::path::Path;

pub struct RawImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>, // RGBA 8-bit
}

pub fn load_raw(path: &Path) -> Result<RawImage, String> {
    let raw = rawloader::decode_file(path)
        .map_err(|e| format!("RAW decode failed: {}", e))?;

    let width = raw.width;
    let height = raw.height;

    // Get raw Bayer data as u16
    let bayer_data = match raw.data {
        rawloader::RawImageData::Integer(ref data) => data,
        rawloader::RawImageData::Float(_) => {
            return Err("Float RAW data is not yet supported".into());
        }
    };

    // Find the maximum value for normalization
    let max_val = bayer_data.iter().max().copied().unwrap_or(1) as f32;

    // Apply black level correction: use first blacklevel if available
    let black = raw.blacklevels[0] as f32;

    // White balance coefficients (normalize so green = 1.0)
    let wb = raw.wb_coeffs;
    let wb_g = if wb[1] != 0.0 { wb[1] } else { 1.0 };
    let wb_r = if wb[0] != 0.0 { wb[0] / wb_g } else { 1.0 };
    let wb_b = if wb[2] != 0.0 { wb[2] / wb_g } else { 1.0 };

    // Simple bilinear demosaic
    let mut rgba = vec![0u8; width * height * 4];
    let cfa = &raw.cfa;

    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = demosaic_bilinear(bayer_data, width, height, x, y, cfa, max_val, black, wb_r, wb_b);
            let idx = (y * width + x) * 4;
            rgba[idx] = (r.clamp(0.0, 255.0)) as u8;
            rgba[idx + 1] = (g.clamp(0.0, 255.0)) as u8;
            rgba[idx + 2] = (b.clamp(0.0, 255.0)) as u8;
            rgba[idx + 3] = 255;
        }
    }

    Ok(RawImage {
        width,
        height,
        data: rgba,
    })
}

fn demosaic_bilinear(
    data: &[u16],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    cfa: &rawloader::CFA,
    max_val: f32,
    black: f32,
    wb_r: f32,
    wb_b: f32,
) -> (f32, f32, f32) {
    let raw_val = data[y * w + x] as f32;
    let val = ((raw_val - black) / (max_val - black)) * 255.0;
    let c = cfa.color_at(y, x);

    match c {
        0 => (
            val * wb_r,
            avg_channel(data, w, h, x, y, cfa, 1, max_val, black),
            avg_channel(data, w, h, x, y, cfa, 2, max_val, black) * wb_b,
        ),
        1 => (
            avg_channel(data, w, h, x, y, cfa, 0, max_val, black) * wb_r,
            val,
            avg_channel(data, w, h, x, y, cfa, 2, max_val, black) * wb_b,
        ),
        2 => (
            avg_channel(data, w, h, x, y, cfa, 0, max_val, black) * wb_r,
            avg_channel(data, w, h, x, y, cfa, 1, max_val, black),
            val * wb_b,
        ),
        _ => (val, val, val),
    }
}

fn avg_channel(
    data: &[u16],
    w: usize,
    h: usize,
    x: usize,
    y: usize,
    cfa: &rawloader::CFA,
    target_c: usize,
    max_val: f32,
    black: f32,
) -> f32 {
    let mut sum = 0.0f32;
    let mut count = 0;
    for dy in -1i32..=1 {
        for dx in -1i32..=1 {
            let nx = x as i32 + dx;
            let ny = y as i32 + dy;
            if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                if cfa.color_at(ny as usize, nx as usize) == target_c {
                    let raw_val = data[ny as usize * w + nx as usize] as f32;
                    sum += ((raw_val - black) / (max_val - black)) * 255.0;
                    count += 1;
                }
            }
        }
    }
    if count > 0 {
        sum / count as f32
    } else {
        128.0
    }
}
