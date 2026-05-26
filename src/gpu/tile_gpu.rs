pub const TILE_SIZE: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TileCoord {
    pub x: u32,
    pub y: u32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum TileState {
    Empty,
    SourceReady,
    Computing,
    Ready,
    Stale,
}

pub struct GpuTile {
    pub coord: TileCoord,
    pub state: TileState,
    pub priority: u32,
    pub params_hash: u64,
}

pub struct GpuTileManager {
    pub tiles: Vec<GpuTile>,
    image_width: u32,
    image_height: u32,
    tiles_x: u32,
    tiles_y: u32,
}

impl GpuTileManager {
    pub fn new(image_width: u32, image_height: u32) -> Self {
        let tiles_x = (image_width + TILE_SIZE - 1) / TILE_SIZE;
        let tiles_y = (image_height + TILE_SIZE - 1) / TILE_SIZE;
        let tiles = (0..tiles_y)
            .flat_map(|y| {
                (0..tiles_x).map(move |x| GpuTile {
                    coord: TileCoord { x, y },
                    state: TileState::Empty,
                    priority: 0,
                    params_hash: 0,
                })
            })
            .collect();

        Self {
            tiles,
            image_width,
            image_height,
            tiles_x,
            tiles_y,
        }
    }

    pub fn tiles_x(&self) -> u32 {
        self.tiles_x
    }

    pub fn tiles_y(&self) -> u32 {
        self.tiles_y
    }

    pub fn tile_size(&self) -> u32 {
        TILE_SIZE
    }

    /// Get pixel range for a tile (x0, y0, x1, y1)
    pub fn tile_pixel_range(&self, coord: TileCoord) -> (u32, u32, u32, u32) {
        let x0 = coord.x * TILE_SIZE;
        let y0 = coord.y * TILE_SIZE;
        let x1 = (x0 + TILE_SIZE).min(self.image_width);
        let y1 = (y0 + TILE_SIZE).min(self.image_height);
        (x0, y0, x1, y1)
    }

    /// Get actual tile dimensions (may be smaller at edges)
    pub fn tile_dimensions(&self, coord: TileCoord) -> (u32, u32) {
        let (x0, y0, x1, y1) = self.tile_pixel_range(coord);
        (x1 - x0, y1 - y0)
    }

    /// Get visible tiles for a viewport
    pub fn visible_tiles(&self, vx: f32, vy: f32, vw: f32, vh: f32) -> Vec<TileCoord> {
        let ts = TILE_SIZE as f32;
        let x0 = (vx / ts).floor().max(0.0) as u32;
        let y0 = (vy / ts).floor().max(0.0) as u32;
        let x1 = ((vx + vw) / ts).ceil().min(self.tiles_x as f32) as u32;
        let y1 = ((vy + vh) / ts).ceil().min(self.tiles_y as f32) as u32;

        let mut result = Vec::new();
        for y in y0..y1 {
            for x in x0..x1 {
                result.push(TileCoord { x, y });
            }
        }
        result
    }

    /// Compute priorities based on distance from viewport center
    pub fn compute_priorities(&mut self, cx: f32, cy: f32) {
        for tile in &mut self.tiles {
            let tx = (tile.coord.x as f32 + 0.5) * TILE_SIZE as f32;
            let ty = (tile.coord.y as f32 + 0.5) * TILE_SIZE as f32;
            let dx = (tx - cx).abs() / TILE_SIZE as f32;
            let dy = (ty - cy).abs() / TILE_SIZE as f32;
            tile.priority = ((dx * dx + dy * dy).sqrt() * 100.0) as u32;
        }
    }

    /// Mark all tiles as needing recomputation
    pub fn mark_all_stale(&mut self) {
        for tile in &mut self.tiles {
            if tile.state != TileState::Empty {
                tile.state = TileState::Stale;
            }
        }
    }

    /// Mark tiles overlapping a region as stale
    pub fn mark_region_stale(&mut self, rx: f32, ry: f32, rw: f32, rh: f32) {
        let ts = TILE_SIZE as f32;
        let x0 = (rx / ts).floor().max(0.0) as u32;
        let y0 = (ry / ts).floor().max(0.0) as u32;
        let x1 = ((rx + rw) / ts).ceil().min(self.tiles_x as f32) as u32;
        let y1 = ((ry + rh) / ts).ceil().min(self.tiles_y as f32) as u32;

        for tile in &mut self.tiles {
            if tile.coord.x >= x0
                && tile.coord.x < x1
                && tile.coord.y >= y0
                && tile.coord.y < y1
            {
                tile.state = TileState::Stale;
            }
        }
    }

    /// Get dirty tiles sorted by priority (lowest first = render first)
    pub fn dirty_tiles(&self) -> Vec<TileCoord> {
        let mut dirty: Vec<_> = self
            .tiles
            .iter()
            .filter(|t| t.state == TileState::Stale || t.state == TileState::Empty)
            .map(|t| (t.priority, t.coord))
            .collect();
        dirty.sort_by_key(|(p, _)| *p);
        dirty.into_iter().map(|(_, c)| c).collect()
    }

    /// Get only visible dirty tiles, sorted by priority
    pub fn visible_dirty_tiles(&self, vx: f32, vy: f32, vw: f32, vh: f32) -> Vec<TileCoord> {
        let visible: std::collections::HashSet<TileCoord> =
            self.visible_tiles(vx, vy, vw, vh).into_iter().collect();
        let mut dirty: Vec<_> = self
            .tiles
            .iter()
            .filter(|t| {
                visible.contains(&t.coord)
                    && (t.state == TileState::Stale || t.state == TileState::Empty)
            })
            .map(|t| (t.priority, t.coord))
            .collect();
        dirty.sort_by_key(|(p, _)| *p);
        dirty.into_iter().map(|(_, c)| c).collect()
    }

    /// Mark a tile as ready
    pub fn mark_ready(&mut self, coord: TileCoord) {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.coord == coord) {
            tile.state = TileState::Ready;
        }
    }

    /// Mark a tile as computing
    pub fn mark_computing(&mut self, coord: TileCoord) {
        if let Some(tile) = self.tiles.iter_mut().find(|t| t.coord == coord) {
            tile.state = TileState::Computing;
        }
    }
}
