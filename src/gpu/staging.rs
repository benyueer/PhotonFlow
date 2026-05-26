/// Ring buffer for CPU->GPU uploads. Avoids map/unmap per frame.
pub struct StagingRing {
    pages: Vec<StagingPage>,
    current: usize,
    offset: usize,
    #[allow(dead_code)]
    page_size: usize,
}

struct StagingPage {
    buffer: wgpu::Buffer,
    capacity: usize,
}

impl StagingRing {
    pub fn new(device: &wgpu::Device, page_size: usize, num_pages: usize) -> Self {
        let pages = (0..num_pages).map(|i| StagingPage {
            buffer: device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(&format!("Staging Page {}", i)),
                size: page_size as u64,
                usage: wgpu::BufferUsages::MAP_WRITE | wgpu::BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
            capacity: page_size,
        }).collect();

        Self { pages, current: 0, offset: 0, page_size }
    }

    /// Allocate space in the current page. Advances to next page if full.
    pub fn allocate(&mut self, size: usize) -> (&wgpu::Buffer, u64) {
        if self.offset + size > self.pages[self.current].capacity {
            self.current = (self.current + 1) % self.pages.len();
            self.offset = 0;
        }
        let page = &self.pages[self.current];
        let offset = self.offset as u64;
        self.offset += size;
        (&page.buffer, offset)
    }

    /// Reset for a new frame.
    pub fn reset(&mut self) {
        self.current = 0;
        self.offset = 0;
    }
}
