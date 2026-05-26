use std::collections::HashMap;

/// Key for texture reuse.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TextureDesc {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub usage: wgpu::TextureUsages,
}

/// Reusable texture pool. Avoids device.create_texture() churn.
pub struct TexturePool {
    free: HashMap<TextureDesc, Vec<wgpu::Texture>>,
    device: wgpu::Device,
    created: u64,
    reused: u64,
}

impl TexturePool {
    pub fn new(device: wgpu::Device) -> Self {
        Self {
            free: HashMap::new(),
            device,
            created: 0,
            reused: 0,
        }
    }

    /// Get a texture from the pool or create a new one.
    pub fn acquire(&mut self, desc: &TextureDesc) -> wgpu::Texture {
        if let Some(textures) = self.free.get_mut(desc) {
            if let Some(tex) = textures.pop() {
                self.reused += 1;
                return tex;
            }
        }
        self.created += 1;
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Pooled Texture"),
            size: wgpu::Extent3d {
                width: desc.width,
                height: desc.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: desc.format,
            usage: desc.usage,
            view_formats: &[],
        })
    }

    /// Return a texture to the pool for reuse.
    pub fn release(&mut self, desc: TextureDesc, texture: wgpu::Texture) {
        self.free.entry(desc).or_default().push(texture);
    }

    /// Pool statistics.
    pub fn stats(&self) -> (u64, u64) {
        (self.created, self.reused)
    }

    /// Clear all cached textures.
    pub fn clear(&mut self) {
        self.free.clear();
    }
}
