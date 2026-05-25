use img_full::engine::image::ImageStore;

#[test]
fn test_load_image() {
    // Create a test image
    let img = image::RgbImage::new(100, 100);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    img.save(&path).unwrap();

    let store = ImageStore::load_from_path(&path).unwrap();
    assert_eq!(store.width(), 100);
    assert_eq!(store.height(), 100);
}

#[test]
fn test_image_to_rgba() {
    let img = image::RgbImage::new(50, 50);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("test.png");
    img.save(&path).unwrap();

    let store = ImageStore::load_from_path(&path).unwrap();
    let rgba = store.as_rgba();
    assert_eq!(rgba.len(), 50 * 50 * 4);
}

use img_full::engine::tile::{TileManager, TileCoord};

#[test]
fn test_tile_coord_calculation() {
    let tm = TileManager::new(1920, 1080, 256);
    assert_eq!(tm.tiles_x(), 8);  // ceil(1920/256)
    assert_eq!(tm.tiles_y(), 5);  // ceil(1080/256)
    assert_eq!(tm.total_tiles(), 40);
}

#[test]
fn test_tile_pixel_range() {
    let tm = TileManager::new(1920, 1080, 256);
    let coord = TileCoord { x: 0, y: 0 };
    let (x0, y0, x1, y1) = tm.tile_pixel_range(coord);
    assert_eq!(x0, 0);
    assert_eq!(y0, 0);
    assert_eq!(x1, 256);
    assert_eq!(y1, 256);

    let coord_last = TileCoord { x: 7, y: 4 };
    let (x0, y0, x1, y1) = tm.tile_pixel_range(coord_last);
    assert_eq!(x0, 1792);
    assert_eq!(y0, 1024);
    assert_eq!(x1, 1920);
    assert_eq!(y1, 1080);
}
