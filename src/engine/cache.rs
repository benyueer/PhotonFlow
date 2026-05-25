use lru::LruCache;
use std::num::NonZeroUsize;
use crate::engine::tile::TileCoord;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CacheKey {
    pub tile: TileCoord,
    pub node_name: String,
    pub params_hash: u64,
}

impl CacheKey {
    pub fn new(tile: TileCoord, node_name: &str, params_hash: u64) -> Self {
        Self {
            tile,
            node_name: node_name.to_string(),
            params_hash,
        }
    }
}

pub struct TileCache {
    lru: LruCache<CacheKey, Vec<u8>>,
}

impl TileCache {
    /// Create cache with memory limit (approximate, based on entry count)
    pub fn new(_max_bytes: usize) -> Self {
        // For Phase 1, use count-based eviction
        // Memory-based eviction requires tracking sizes, which is complex
        let max_entries = NonZeroUsize::new(1000).unwrap();
        Self {
            lru: LruCache::new(max_entries),
        }
    }

    /// Create cache with explicit max entry count
    pub fn with_max_entries(max: usize) -> Self {
        Self {
            lru: LruCache::new(NonZeroUsize::new(max.max(1)).unwrap()),
        }
    }

    pub fn get(&mut self, key: &CacheKey) -> Option<&[u8]> {
        self.lru.get(key).map(|v| v.as_slice())
    }

    pub fn insert(&mut self, key: CacheKey, data: Vec<u8>) {
        self.lru.put(key, data);
    }

    pub fn invalidate(&mut self, key: &CacheKey) {
        self.lru.pop(key);
    }

    pub fn invalidate_tile(&mut self, tile: TileCoord) {
        let keys: Vec<CacheKey> = self.lru.iter()
            .filter(|(k, _)| k.tile == tile)
            .map(|(k, _)| k.clone())
            .collect();
        for key in keys {
            self.lru.pop(&key);
        }
    }

    pub fn clear(&mut self) {
        self.lru.clear();
    }

    pub fn len(&self) -> usize { self.lru.len() }
    pub fn is_empty(&self) -> bool { self.lru.is_empty() }
}
