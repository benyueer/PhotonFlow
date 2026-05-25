use img_full::engine::cache::{TileCache, CacheKey};
use img_full::engine::tile::TileCoord;

#[test]
fn test_cache_insert_get() {
    let mut cache = TileCache::new(1024 * 1024); // 1MB capacity
    let key = CacheKey::new(TileCoord { x: 0, y: 0 }, "exposure", 12345);
    let data = vec![0u8; 256 * 256 * 4];

    cache.insert(key.clone(), data.clone());
    assert!(cache.get(&key).is_some());
    assert_eq!(cache.get(&key).unwrap(), &data);
}

#[test]
fn test_cache_eviction_by_count() {
    let mut cache = TileCache::with_max_entries(2);
    let key1 = CacheKey::new(TileCoord { x: 0, y: 0 }, "a", 1);
    let key2 = CacheKey::new(TileCoord { x: 1, y: 0 }, "a", 2);
    let key3 = CacheKey::new(TileCoord { x: 2, y: 0 }, "a", 3);

    cache.insert(key1.clone(), vec![0u8; 100]);
    cache.insert(key2.clone(), vec![0u8; 100]);
    cache.insert(key3.clone(), vec![0u8; 100]);

    // key1 should be evicted (LRU)
    assert!(cache.get(&key1).is_none());
    assert!(cache.get(&key2).is_some());
    assert!(cache.get(&key3).is_some());
}

#[test]
fn test_cache_invalidate_tile() {
    let mut cache = TileCache::new(1024 * 1024);
    let tile = TileCoord { x: 0, y: 0 };
    let key1 = CacheKey::new(tile, "exposure", 1);
    let key2 = CacheKey::new(tile, "curves", 2);
    let key3 = CacheKey::new(TileCoord { x: 1, y: 0 }, "exposure", 1);

    cache.insert(key1.clone(), vec![0u8; 100]);
    cache.insert(key2.clone(), vec![0u8; 100]);
    cache.insert(key3.clone(), vec![0u8; 100]);

    cache.invalidate_tile(tile);

    assert!(cache.get(&key1).is_none());
    assert!(cache.get(&key2).is_none());
    assert!(cache.get(&key3).is_some());
}
