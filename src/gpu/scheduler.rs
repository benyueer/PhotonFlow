use super::tile_gpu::TileCoord;

pub struct RenderScheduler {
    frame_number: u64,
    pending: Vec<TileJob>,
    batch_size: usize,
}

pub struct TileJob {
    pub coord: TileCoord,
    pub priority: u32,
}

impl RenderScheduler {
    pub fn new(batch_size: usize) -> Self {
        Self {
            frame_number: 0,
            pending: Vec::new(),
            batch_size,
        }
    }

    /// Submit dirty tiles for rendering
    pub fn submit(&mut self, dirty: Vec<TileCoord>) {
        self.frame_number += 1;
        self.pending = dirty
            .into_iter()
            .map(|coord| TileJob {
                coord,
                priority: 0,
            })
            .collect();
    }

    /// Get next batch of tiles to process
    pub fn next_batch(&mut self) -> Vec<TileJob> {
        let n = self.batch_size.min(self.pending.len());
        self.pending.drain(..n).collect()
    }

    pub fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    pub fn frame_number(&self) -> u64 {
        self.frame_number
    }

    pub fn pending_count(&self) -> usize {
        self.pending.len()
    }
}
