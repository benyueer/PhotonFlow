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
