/// Minimal ImageStore stub - full implementation in Task 3
#[derive(Debug, Clone)]
pub struct ImageStore {
    width: u32,
    height: u32,
    rgba_data: Vec<u8>,
}

impl ImageStore {
    pub fn new(width: u32, height: u32, rgba_data: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba_data,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn as_rgba(&self) -> &[u8] {
        &self.rgba_data
    }
}
