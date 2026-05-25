use serde::{Deserialize, Serialize};

pub const DEFAULT_TILE_SIZE: u32 = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TileCoord {
    pub x: u32,
    pub y: u32,
}

pub struct TileManager {
    image_width: u32,
    image_height: u32,
    tile_size: u32,
    tiles_x: u32,
    tiles_y: u32,
}

impl TileManager {
    pub fn new(image_width: u32, image_height: u32, tile_size: u32) -> Self {
        let tiles_x = (image_width + tile_size - 1) / tile_size;
        let tiles_y = (image_height + tile_size - 1) / tile_size;
        Self {
            image_width,
            image_height,
            tile_size,
            tiles_x,
            tiles_y,
        }
    }

    pub fn tiles_x(&self) -> u32 { self.tiles_x }
    pub fn tiles_y(&self) -> u32 { self.tiles_y }
    pub fn total_tiles(&self) -> u32 { self.tiles_x * self.tiles_y }
    pub fn tile_size(&self) -> u32 { self.tile_size }

    pub fn tile_pixel_range(&self, coord: TileCoord) -> (u32, u32, u32, u32) {
        let x0 = coord.x * self.tile_size;
        let y0 = coord.y * self.tile_size;
        let x1 = (x0 + self.tile_size).min(self.image_width);
        let y1 = (y0 + self.tile_size).min(self.image_height);
        (x0, y0, x1, y1)
    }

    pub fn tile_pixel_count(&self, coord: TileCoord) -> u32 {
        let (x0, y0, x1, y1) = self.tile_pixel_range(coord);
        (x1 - x0) * (y1 - y0)
    }

    pub fn iter_tiles(&self) -> impl Iterator<Item = TileCoord> + '_ {
        (0..self.tiles_y).flat_map(move |y| {
            (0..self.tiles_x).map(move |x| TileCoord { x, y })
        })
    }

    /// Get visible tiles for a viewport
    pub fn visible_tiles(&self, viewport_x: f32, viewport_y: f32, viewport_w: f32, viewport_h: f32) -> Vec<TileCoord> {
        let tile_size = self.tile_size as f32;
        let x_start = (viewport_x / tile_size).floor().max(0.0) as u32;
        let y_start = (viewport_y / tile_size).floor().max(0.0) as u32;
        let x_end = ((viewport_x + viewport_w) / tile_size).ceil().min(self.tiles_x as f32) as u32;
        let y_end = ((viewport_y + viewport_h) / tile_size).ceil().min(self.tiles_y as f32) as u32;

        let mut tiles = Vec::new();
        for y in y_start..y_end {
            for x in x_start..x_end {
                tiles.push(TileCoord { x, y });
            }
        }
        tiles
    }
}
