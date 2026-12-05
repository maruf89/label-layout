use app_core::check_image;
use std::path::Path;

#[test]
fn only_matching_images_are_written() {
    assert!(check_image(Path::new("a.jpg"), b"\xff\xd8\xff\xe0rest").is_ok());
    assert!(check_image(Path::new("a.PNG"), b"\x89PNGrest").is_ok());
    assert!(check_image(Path::new("a.jpg"), b"\x89PNGrest").is_err());
    assert!(check_image(Path::new("a.pdf"), b"\xff\xd8\xff").is_err());
}
