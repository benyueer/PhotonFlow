use std::path::Path;

pub struct RawImage {
    pub width: usize,
    pub height: usize,
    pub data: Vec<u8>, // RGBA 8-bit
}

pub fn load_raw(path: &Path) -> Result<RawImage, String> {
    // Try rawloader (fast, pure Rust, supports most cameras)
    match try_rawloader(path) {
        Ok(img) => return Ok(img),
        Err(e) => {
            tracing::info!("rawloader failed ({}), trying embedded JPEG fallback", e);
        }
    }

    // Fallback: extract embedded JPEG preview from the RAW file
    match try_embedded_jpeg(path) {
        Ok(img) => return Ok(img),
        Err(e) => {
            tracing::info!("Embedded JPEG extraction failed: {}", e);
        }
    }

    // Last resort: let the `image` crate try (it may handle some RAW formats)
    match image::open(path) {
        Ok(img) => {
            let rgba = img.to_rgba8();
            let (w, h) = (rgba.width() as usize, rgba.height() as usize);
            Ok(RawImage { width: w, height: h, data: rgba.into_raw() })
        }
        Err(e) => Err(format!("All RAW decode methods failed. Last error: {}", e)),
    }
}

/// Try decoding with rawloader (bilinear demosaic).
fn try_rawloader(path: &Path) -> Result<RawImage, String> {
    let raw = rawloader::decode_file(path)
        .map_err(|e| format!("{}", e))?;

    let width = raw.width;
    let height = raw.height;

    let bayer_data = match raw.data {
        rawloader::RawImageData::Integer(ref data) => data,
        rawloader::RawImageData::Float(_) => {
            return Err("Float RAW data not supported".into());
        }
    };

    let max_val = bayer_data.iter().max().copied().unwrap_or(1) as f32;
    let black = raw.blacklevels[0] as f32;

    let wb = raw.wb_coeffs;
    let wb_g = if wb[1] != 0.0 { wb[1] } else { 1.0 };
    let wb_r = if wb[0] != 0.0 { wb[0] / wb_g } else { 1.0 };
    let wb_b = if wb[2] != 0.0 { wb[2] / wb_g } else { 1.0 };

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

    Ok(RawImage { width, height, data: rgba })
}

/// Extract the embedded JPEG preview from a TIFF-based RAW file.
/// Scans all IFDs and picks the largest JPEG preview (skips tiny thumbnails).
fn try_embedded_jpeg(path: &Path) -> Result<RawImage, String> {
    let data = std::fs::read(path).map_err(|e| format!("read: {}", e))?;

    if data.len() < 8 {
        return Err("file too small".into());
    }

    // Parse TIFF byte order
    let (big_endian, first_ifd_offset) = match &data[0..4] {
        b"II\x2a\x00" => (false, read_u32_le(&data, 4)),
        b"MM\x00\x2a" => (true, read_u32_be(&data, 4)),
        _ => return Err("not a TIFF-based RAW".into()),
    };

    // Collect all (offset, length) pairs for embedded JPEGs across all IFDs
    let mut jpegs: Vec<(usize, usize)> = Vec::new();

    let mut ifd_offset = first_ifd_offset as usize;
    for _ in 0..10 { // scan up to 10 IFDs
        if ifd_offset + 2 > data.len() { break; }

        let num_entries = if big_endian {
            read_u16_be(&data, ifd_offset)
        } else {
            read_u16_le(&data, ifd_offset)
        } as usize;

        let mut jpeg_off: Option<usize> = None;
        let mut jpeg_len: Option<usize> = None;

        for i in 0..num_entries {
            let entry_off = ifd_offset + 2 + i * 12;
            if entry_off + 12 > data.len() { break; }

            let tag = if big_endian {
                read_u16_be(&data, entry_off)
            } else {
                read_u16_le(&data, entry_off)
            };

            let value = if big_endian {
                read_u32_be(&data, entry_off + 8) as usize
            } else {
                read_u32_le(&data, entry_off + 8) as usize
            };

            match tag {
                0x0201 => { jpeg_off = Some(value); }
                0x0202 => { jpeg_len = Some(value); }
                _ => {}
            }
        }

        if let (Some(o), Some(l)) = (jpeg_off, jpeg_len) {
            if o + l <= data.len() && l > 4 {
                // Verify it's actually JPEG before collecting
                if data[o] == 0xFF && data[o + 1] == 0xD8 {
                    jpegs.push((o, l));
                }
            }
        }

        // Follow to next IFD
        let next_off_pos = ifd_offset + 2 + num_entries * 12;
        if next_off_pos + 4 > data.len() { break; }
        let next = if big_endian {
            read_u32_be(&data, next_off_pos) as usize
        } else {
            read_u32_le(&data, next_off_pos) as usize
        };
        if next == 0 { break; }
        ifd_offset = next;
    }

    if jpegs.is_empty() {
        return Err("no embedded JPEG found".into());
    }

    // Pick the largest JPEG by file size (usually the full-res preview)
    jpegs.sort_by_key(|&(_, l)| l);
    let (off, len) = jpegs.last().unwrap();

    let jpeg_data = &data[*off..*off + *len];
    let img = image::load_from_memory(jpeg_data)
        .map_err(|e| format!("JPEG decode: {}", e))?;
    let rgba = img.to_rgba8();
    let (w, h) = (rgba.width() as usize, rgba.height() as usize);
    tracing::info!("Loaded embedded JPEG preview: {}×{} ({} KB)", w, h, len / 1024);
    Ok(RawImage { width: w, height: h, data: rgba.into_raw() })
}

fn read_u16_le(d: &[u8], o: usize) -> u16 { u16::from_le_bytes([d[o], d[o+1]]) }
fn read_u16_be(d: &[u8], o: usize) -> u16 { u16::from_be_bytes([d[o], d[o+1]]) }
fn read_u32_le(d: &[u8], o: usize) -> u32 { u32::from_le_bytes([d[o], d[o+1], d[o+2], d[o+3]]) }
fn read_u32_be(d: &[u8], o: usize) -> u32 { u32::from_be_bytes([d[o], d[o+1], d[o+2], d[o+3]]) }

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
