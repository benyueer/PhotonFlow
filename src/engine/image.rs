use anyhow::Result;
use image::{DynamicImage, RgbImage};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ImageStore {
    width: u32,
    height: u32,
    rgba_data: Vec<u8>,
}

impl ImageStore {
    pub fn load_from_path(path: &Path) -> Result<Self> {
        let img = image::open(path)?;
        Ok(Self::from_dynamic_image(img))
    }

    pub fn from_dynamic_image(img: DynamicImage) -> Self {
        let rgba = img.to_rgba8();
        let width = rgba.width();
        let height = rgba.height();
        Self {
            width,
            height,
            rgba_data: rgba.into_raw(),
        }
    }

    pub fn from_rgb(rgb: RgbImage) -> Self {
        let img = DynamicImage::ImageRgb8(rgb);
        Self::from_dynamic_image(img)
    }

    pub fn from_rgba(rgba_data: Vec<u8>, width: u32, height: u32) -> Self {
        Self { width, height, rgba_data }
    }

    pub fn width(&self) -> u32 { self.width }
    pub fn height(&self) -> u32 { self.height }

    pub fn as_rgba(&self) -> &[u8] {
        &self.rgba_data
    }

    pub fn as_rgba_mut(&mut self) -> &mut Vec<u8> {
        &mut self.rgba_data
    }

    /// Get a tile-sized chunk of the image
    pub fn get_tile_data(&self, x: u32, y: u32, tile_size: u32) -> Vec<u8> {
        let mut tile = vec![0u8; (tile_size * tile_size * 4) as usize];

        let x_end = (x + tile_size).min(self.width);
        let y_end = (y + tile_size).min(self.height);
        let actual_width = x_end - x;
        let actual_height = y_end - y;

        for ty in 0..actual_height {
            let src_start = ((y + ty) * self.width + x) as usize * 4;
            let dst_start = (ty * tile_size) as usize * 4;
            let copy_len = actual_width as usize * 4;
            tile[dst_start..dst_start + copy_len]
                .copy_from_slice(&self.rgba_data[src_start..src_start + copy_len]);
        }

        tile
    }
}
