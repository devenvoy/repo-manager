use super::image_ops::target_bucket;
use super::resolve_crisp_icon_path_in;
use std::path::Path;

#[test]
fn target_buckets_match_retina_bilinear_sweet_spot() {
    assert_eq!(target_bucket(f32::NAN), 64);
    assert_eq!(target_bucket(0.0), 64);
    assert_eq!(target_bucket(22.0), 64);
    assert_eq!(target_bucket(26.0), 64);
    assert_eq!(target_bucket(32.0), 96);
    assert_eq!(target_bucket(38.0), 96);
    assert_eq!(target_bucket(44.0), 128);
    assert_eq!(target_bucket(56.0), 128);
    assert_eq!(target_bucket(96.0), 256);
}

#[test]
fn svg_passes_through_untouched_including_uppercase_and_extensionless() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");

    let svg = Path::new("/tmp/sample_icon.svg");
    assert_eq!(resolve_crisp_icon_path_in(svg, 26.0, &cache), svg);

    let upper = tmp.path().join("ICON.SVG");
    std::fs::write(&upper, "<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>").unwrap();
    assert_eq!(resolve_crisp_icon_path_in(&upper, 26.0, &cache), upper);

    let no_ext = tmp.path().join("cached_vector");
    std::fs::write(
        &no_ext,
        "<?xml version=\"1.0\"?><svg viewBox=\"0 0 24 24\"></svg>",
    )
    .unwrap();
    assert_eq!(resolve_crisp_icon_path_in(&no_ext, 26.0, &cache), no_ext);
}

#[test]
fn missing_file_passes_through_without_creating_cache_dir() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("never_created");
    let missing = tmp.path().join("does_not_exist.png");

    assert_eq!(resolve_crisp_icon_path_in(&missing, 26.0, &cache), missing);
    assert!(!cache.exists());
}

#[test]
fn small_png_passes_through_without_upscaling() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let src = tmp.path().join("tiny.png");
    let img = image::RgbaImage::from_pixel(48, 48, image::Rgba([20, 120, 220, 255]));
    img.save(&src).unwrap();

    assert_eq!(resolve_crisp_icon_path_in(&src, 26.0, &cache), src);
}

#[test]
fn large_png_generates_exact_square_cover_thumbnail() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let src = tmp.path().join("huge.png");
    let img = image::RgbaImage::from_fn(512, 512, |x, y| {
        image::Rgba([(x % 255) as u8, (y % 255) as u8, 180, 255])
    });
    img.save(&src).unwrap();

    let out = resolve_crisp_icon_path_in(&src, 26.0, &cache);
    assert!(out.is_file());
    assert_ne!(out, src);
    assert_eq!(image::image_dimensions(&out).unwrap(), (64, 64));

    // Second lookup hits cache and returns identical file.
    assert_eq!(resolve_crisp_icon_path_in(&src, 26.0, &cache), out);
}

#[test]
fn wide_banner_center_crops_to_square_without_upscaling_short_edge() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let src = tmp.path().join("wide.png");
    let img = image::RgbaImage::from_fn(512, 256, |x, _| {
        if (128..384).contains(&x) {
            image::Rgba([0, 255, 0, 255])
        } else {
            image::Rgba([0, 0, 0, 255])
        }
    });
    img.save(&src).unwrap();

    let out = resolve_crisp_icon_path_in(&src, 32.0, &cache);
    assert_eq!(image::image_dimensions(&out).unwrap(), (96, 96));
    let decoded = image::open(&out).unwrap().to_rgba8();
    assert_eq!(decoded.get_pixel(0, 48).0[1], 255);
    assert_eq!(decoded.get_pixel(95, 48).0[1], 255);
}

#[test]
fn overwriting_source_invalidates_cached_thumbnail() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("cache");
    let src = tmp.path().join("replaceable.png");

    let red = image::RgbaImage::from_pixel(300, 300, image::Rgba([255, 0, 0, 255]));
    red.save(&src).unwrap();
    let first = resolve_crisp_icon_path_in(&src, 26.0, &cache);
    assert_eq!(
        image::open(&first).unwrap().to_rgba8().get_pixel(0, 0).0[0],
        255
    );

    // Overwrite with a different-sized image so metadata changes deterministically.
    let blue = image::RgbaImage::from_pixel(400, 400, image::Rgba([0, 0, 255, 255]));
    blue.save(&src).unwrap();
    let second = resolve_crisp_icon_path_in(&src, 26.0, &cache);
    assert_ne!(second, first);
    assert_eq!(
        image::open(&second).unwrap().to_rgba8().get_pixel(0, 0).0[2],
        255
    );
}
