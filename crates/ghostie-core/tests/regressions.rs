use ghostie_core::*;
use std::{
    fs,
    path::PathBuf,
    sync::{atomic::AtomicBool, mpsc, Arc},
};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("ghostie-audit-{name}-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}
fn png(color: u8) -> Vec<u8> {
    encode_png_rgba(2, 2, &[color; 16]).unwrap()
}

#[test]
fn batch_rejects_colliding_destinations_without_losing_images() {
    let dir = scratch("collision");
    fs::create_dir_all(dir.join("a")).unwrap();
    fs::create_dir_all(dir.join("b")).unwrap();
    let a = dir.join("a/same.png");
    let b = dir.join("b/same.png");
    fs::write(&a, png(100)).unwrap();
    fs::write(&b, png(200)).unwrap();
    let (tx, rx) = mpsc::channel();
    run_batch(
        vec![BatchItem::new(1, a), BatchItem::new(2, b)],
        OptimizeOptions {
            save_mode: SaveMode::Custom,
            custom_directory: dir.join("out").to_string_lossy().into_owned(),
            threads: ThreadSetting::Fixed(1),
            ..Default::default()
        },
        Arc::new(AtomicBool::new(false)),
        tx,
    );
    let failures = rx
        .iter()
        .filter(|e| matches!(e, JobEvent::Failed { .. }))
        .count();
    assert_eq!(
        failures, 2,
        "both conflicting files must fail before either writes"
    );
    assert!(!dir.join("out/same.png").exists());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn retained_original_reports_actual_dimensions() {
    let dir = scratch("dimensions");
    let input = dir.join("tiny.png");
    fs::write(&input, png(255)).unwrap();
    let result = optimize_file(
        &input,
        &OptimizeOptions {
            resize_width: 1024,
            resize_height: 1024,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    // "Shrink only" (the default) ignores the enlarging resize.
    assert_ne!(result.action, OutcomeAction::Resized);
    assert_eq!((result.width, result.height), (2, 2));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn invalid_image_is_not_reported_as_successful_copy() {
    let dir = scratch("invalid");
    let input = dir.join("broken.jpg");
    fs::write(&input, b"not an image").unwrap();
    assert!(optimize_file(&input, &OptimizeOptions::default(), &|_| {}).is_err());
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn empty_suffix_preview_matches_output_path() {
    let opts = OptimizeOptions {
        add_suffix: true,
        suffix: String::new(),
        ..Default::default()
    };
    assert_eq!(example_names(&opts).1, "example.png");
}

#[test]
fn aspect_ratio_does_not_wrap_large_dimensions() {
    assert_eq!(target_size(u32::MAX, 1, 0, 2), (u32::MAX, 2));
}

#[test]
fn unreasonable_resize_returns_error_without_allocating() {
    let dir = scratch("oversize");
    let input = dir.join("tiny.png");
    fs::write(&input, png(255)).unwrap();
    let result = optimize_file(
        &input,
        &OptimizeOptions {
            resize_width: u32::MAX,
            resize_height: u32::MAX,
            shrink_only: false,
            ..Default::default()
        },
        &|_| {},
    );
    assert!(result.is_err());
    assert_eq!(fs::read(input).unwrap(), png(255));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn concurrent_atomic_writes_are_complete_and_leave_no_temp_files() {
    let dir = scratch("concurrent");
    let dest = dir.join("out.bin");
    let barrier = Arc::new(std::sync::Barrier::new(8));
    let workers: Vec<_> = (0..8u8)
        .map(|byte| {
            let dest = dest.clone();
            let barrier = barrier.clone();
            std::thread::spawn(move || {
                barrier.wait();
                for _ in 0..8 {
                    atomic_write(&dest, &vec![byte; 4096]).unwrap();
                }
            })
        })
        .collect();
    for worker in workers {
        worker.join().unwrap();
    }
    let data = fs::read(&dest).unwrap();
    assert_eq!(data.len(), 4096);
    assert!(data.iter().all(|b| *b == data[0]));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn supported_encoders_produce_requested_format_and_size() {
    let dir = scratch("formats");
    let input = dir.join("source.png");
    fs::write(&input, png(200)).unwrap();
    for format in [
        OutputFormat::Png,
        OutputFormat::Webp,
        OutputFormat::Jpeg,
        OutputFormat::Avif,
    ] {
        let result = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: format,
                resize_width: 8,
                resize_height: 4,
                shrink_only: false,
                add_suffix: true,
                keep_original_if_bigger: false,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!((result.width, result.height), (8, 4));
        let bytes = fs::read(&result.output).unwrap();
        assert_eq!(
            sniff_format(&bytes, &result.output),
            Some(resolve_format(ImageFormat::Png, format))
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn project_png_fixtures_remain_pixel_identical() {
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../test");
    // `test/` is gitignored local sample material, so a fresh clone has none.
    let Ok(entries) = fs::read_dir(&fixtures) else {
        eprintln!(
            "skipping: no local test/ fixture directory at {}",
            fixtures.display()
        );
        return;
    };
    let dir = scratch("project-fixtures");
    let mut count = 0;
    let mut before_bytes = 0;
    let mut after_bytes = 0;
    for entry in entries {
        let input = entry.unwrap().path();
        if input.extension().and_then(|e| e.to_str()) != Some("png") {
            continue;
        }
        let before = image::open(&input).unwrap().to_rgba8();
        let result = optimize_file(
            &input,
            &OptimizeOptions {
                save_mode: SaveMode::Custom,
                custom_directory: dir.to_string_lossy().into_owned(),
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(image::open(&result.output).unwrap().to_rgba8(), before);
        assert!(result.new_size <= result.original_size);
        before_bytes += result.original_size;
        after_bytes += result.new_size;
        count += 1;
    }
    assert!(count > 0);
    println!(
        "project fixtures: {count} PNGs, {before_bytes} -> {after_bytes} bytes; pixels identical"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn cancelled_batch_does_not_write_outputs() {
    let dir = scratch("cancel");
    let input = dir.join("source.png");
    fs::write(&input, png(200)).unwrap();
    let (tx, rx) = mpsc::channel();
    run_batch(
        vec![BatchItem::new(1, input)],
        OptimizeOptions {
            add_suffix: true,
            ..Default::default()
        },
        Arc::new(AtomicBool::new(true)),
        tx,
    );
    assert!(matches!(rx.recv().unwrap(), JobEvent::Cancelled { id: 1 }));
    assert!(!dir.join("source-min.png").exists());
    fs::remove_dir_all(dir).unwrap();
}

fn jpeg_with_exif_orientation(width: u32, height: u32, orientation: u8) -> Vec<u8> {
    // Left half red, right half blue, so a rotation is detectable.
    let mut rgb = Vec::new();
    for _y in 0..height {
        for x in 0..width {
            if x < width / 2 {
                rgb.extend_from_slice(&[255, 0, 0]);
            } else {
                rgb.extend_from_slice(&[0, 0, 255]);
            }
        }
    }
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode(&rgb, width, height, image::ExtendedColorType::Rgb8)
        .unwrap();
    // Insert an APP1 EXIF segment (with a GPS-ish comment) after SOI.
    let mut tiff = b"II*\0".to_vec();
    tiff.extend_from_slice(&8u32.to_le_bytes());
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x0112u16.to_le_bytes());
    tiff.extend_from_slice(&3u16.to_le_bytes());
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&u16::from(orientation).to_le_bytes());
    tiff.extend_from_slice(&[0, 0]);
    tiff.extend_from_slice(&0u32.to_le_bytes());
    tiff.extend(std::iter::repeat_n(0u8, 4000)); // bulky private data
    let mut data = b"Exif\0\0".to_vec();
    data.extend(tiff);
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
    segment.extend(data);
    jpeg.splice(2..2, segment);
    jpeg
}

#[test]
fn converting_a_rotated_photo_applies_exif_orientation() {
    let dir = scratch("orientation");
    let input = dir.join("photo.jpg");
    // 40x20 landscape pixels with orientation 6 (rotate 90° CW) displays as 20x40.
    fs::write(&input, jpeg_with_exif_orientation(40, 20, 6)).unwrap();
    let result = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Png,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!((result.width, result.height), (20, 40));
    assert_eq!(result.action, OutcomeAction::Converted);
    let out = image::open(&result.output).unwrap().to_rgb8();
    assert_eq!(out.dimensions(), (20, 40));
    // Rotated 90° CW: the red left half ends up on top.
    let top = out.get_pixel(10, 5);
    let bottom = out.get_pixel(10, 35);
    assert!(top[0] > 200 && top[2] < 60, "top {top:?}");
    assert!(bottom[2] > 200 && bottom[0] < 60, "bottom {bottom:?}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn jpeg_strip_is_lossless_and_keeps_orientation() {
    let dir = scratch("jpeg-strip");
    let input = dir.join("photo.jpg");
    let original = jpeg_with_exif_orientation(40, 20, 6);
    fs::write(&input, &original).unwrap();
    let result = optimize_file(
        &input,
        &OptimizeOptions {
            strip: StripMode::All,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(result.action, OutcomeAction::Optimized);
    assert!(result.new_size < result.original_size);
    let stripped = fs::read(&result.output).unwrap();
    // Scan data is untouched: decoded pixels are identical.
    assert_eq!(
        image::load_from_memory(&stripped).unwrap().to_rgb8(),
        image::load_from_memory(&original).unwrap().to_rgb8()
    );
    // Orientation survives in a minimal EXIF block.
    let mut decoder = image::ImageReader::new(std::io::Cursor::new(&stripped))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap();
    use image::ImageDecoder;
    assert_eq!(
        decoder.orientation().unwrap(),
        image::metadata::Orientation::Rotate90
    );
    fs::remove_dir_all(dir).unwrap();
}

fn animated_gif() -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = image::codecs::gif::GifEncoder::new(&mut out);
        let frames = [255u8, 0].map(|v| {
            image::Frame::new(image::RgbaImage::from_pixel(
                4,
                4,
                image::Rgba([v, v, v, 255]),
            ))
        });
        encoder.encode_frames(frames).unwrap();
    }
    out
}

#[test]
fn animated_gif_is_not_flattened_to_one_frame() {
    let dir = scratch("animated");
    let input = dir.join("anim.gif");
    let gif = animated_gif();
    assert!(is_animated(&gif, ImageFormat::Gif));
    fs::write(&input, &gif).unwrap();
    let err = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Webp,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap_err();
    assert!(matches!(err, Error::Animated));
    assert!(!dir.join("anim-min.webp").exists());
    // Keeping the format and size copies it whole.
    let copied = optimize_file(
        &input,
        &OptimizeOptions {
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(copied.action, OutcomeAction::Copied);
    assert_eq!(fs::read(&copied.output).unwrap(), gif);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn existing_target_is_not_overwritten_by_default() {
    let dir = scratch("existing");
    let input = dir.join("a.png");
    fs::write(&input, png(10)).unwrap();
    let target = dir.join("a-min.png");
    fs::write(&target, b"someone else's file").unwrap();
    let options = OptimizeOptions {
        add_suffix: true,
        ..Default::default()
    };
    let err = optimize_file(&input, &options, &|_| {}).unwrap_err();
    assert!(matches!(err, Error::TargetExists(_)));
    assert_eq!(fs::read(&target).unwrap(), b"someone else's file");
    // The row's own earlier output may be replaced.
    optimize_file_with(&input, &options, Some(&target), &|_| {}).unwrap();
    assert!(fs::read(&target).unwrap().starts_with(b"\x89PNG"));
    // So may anything, once the user opts in.
    fs::write(&target, b"again").unwrap();
    optimize_file(
        &input,
        &OptimizeOptions {
            replace_existing: true,
            ..options
        },
        &|_| {},
    )
    .unwrap();
    assert!(fs::read(&target).unwrap().starts_with(b"\x89PNG"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn requested_resize_is_written_even_if_larger() {
    let dir = scratch("resize-larger");
    let input = dir.join("noise.png");
    // Smooth gradient that re-encodes larger at a slightly smaller size is hard to
    // build reliably, so instead check the plan: a transform never falls back.
    fs::write(&input, png(30)).unwrap();
    assert_eq!(
        plan_write(10, 20, false, true, true),
        WritePlan::WriteOptimized
    );
    assert_eq!(
        plan_write(10, 20, false, false, true),
        WritePlan::CopyOriginal
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn shrink_only_ignores_enlarging_resizes() {
    let opts = OptimizeOptions {
        resize_width: 1920,
        ..Default::default()
    };
    assert_eq!(planned_resize(800, 600, &opts), None);
    assert_eq!(planned_resize(3840, 2160, &opts), Some((1920, 1080)));
    let grow = OptimizeOptions {
        shrink_only: false,
        ..opts
    };
    assert_eq!(planned_resize(800, 600, &grow), Some((1920, 1440)));
}

#[test]
fn heic_brand_is_not_mistaken_for_avif() {
    let mut heic = vec![0, 0, 0, 24];
    heic.extend_from_slice(b"ftypheic");
    heic.extend_from_slice(&[0, 0, 0, 0]);
    heic.extend_from_slice(b"mif1heic");
    assert_eq!(sniff_format(&heic, std::path::Path::new("x.heic")), None);
    let mut avif = vec![0, 0, 0, 24];
    avif.extend_from_slice(b"ftypmif1");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(b"mif1avif");
    assert_eq!(
        sniff_format(&avif, std::path::Path::new("x.avif")),
        Some(ImageFormat::Avif)
    );
}

#[test]
fn icc_profile_survives_png_and_webp_conversion() {
    let dir = scratch("icc");
    let input = dir.join("p3.png");
    let icc = vec![7u8; 600];
    let mut src = Vec::new();
    {
        use image::ImageEncoder;
        let mut encoder = image::codecs::png::PngEncoder::new(&mut src);
        encoder.set_icc_profile(icc.clone()).unwrap();
        encoder
            .write_image(&[200u8; 8 * 8 * 4], 8, 8, image::ExtendedColorType::Rgba8)
            .unwrap();
    }
    fs::write(&input, &src).unwrap();
    for format in [OutputFormat::Webp, OutputFormat::Jpeg] {
        let result = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: format,
                add_suffix: true,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        let bytes = fs::read(&result.output).unwrap();
        let mut decoder = image::ImageReader::new(std::io::Cursor::new(&bytes))
            .with_guessed_format()
            .unwrap()
            .into_decoder()
            .unwrap();
        use image::ImageDecoder;
        assert_eq!(
            decoder.icc_profile().unwrap(),
            Some(icc.clone()),
            "{format:?}"
        );
        // Still a valid image.
        image::load_from_memory(&bytes).unwrap();
    }
    fs::remove_dir_all(dir).unwrap();
}

/// Compact Display P3 v4 profile (480 bytes) from
/// saucecontrol/Compact-ICC-Profiles, dedicated to the public domain under CC0.
/// Description string is `sP3`, not sRGB, so a surviving profile is distinguishable
/// from a decoder that invents an sRGB chunk.
const DISPLAY_P3_V4_ICC: &[u8] = &[
    0, 0, 1, 224, 108, 99, 109, 115, 4, 32, 0, 0, 109, 110, 116, 114, 82, 71, 66, 32, 88, 89, 90,
    32, 7, 226, 0, 3, 0, 20, 0, 9, 0, 14, 0, 29, 97, 99, 115, 112, 77, 83, 70, 84, 0, 0, 0, 0, 115,
    97, 119, 115, 99, 116, 114, 108, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 246, 214, 0, 1, 0, 0,
    0, 0, 211, 45, 104, 97, 110, 100, 195, 55, 58, 206, 87, 248, 86, 203, 161, 75, 216, 122, 87,
    171, 16, 97, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 0, 0, 0, 0, 0, 0, 10, 100, 101, 115, 99, 0, 0, 0, 252, 0, 0, 0, 34, 99, 112, 114, 116, 0,
    0, 1, 32, 0, 0, 0, 34, 119, 116, 112, 116, 0, 0, 1, 68, 0, 0, 0, 20, 99, 104, 97, 100, 0, 0, 1,
    88, 0, 0, 0, 44, 114, 88, 89, 90, 0, 0, 1, 132, 0, 0, 0, 20, 103, 88, 89, 90, 0, 0, 1, 152, 0,
    0, 0, 20, 98, 88, 89, 90, 0, 0, 1, 172, 0, 0, 0, 20, 114, 84, 82, 67, 0, 0, 1, 192, 0, 0, 0,
    32, 103, 84, 82, 67, 0, 0, 1, 192, 0, 0, 0, 32, 98, 84, 82, 67, 0, 0, 1, 192, 0, 0, 0, 32, 109,
    108, 117, 99, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, 101, 110, 85, 83, 0, 0, 0, 6, 0, 0, 0, 28,
    0, 115, 0, 80, 0, 51, 0, 0, 109, 108, 117, 99, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, 101, 110,
    85, 83, 0, 0, 0, 6, 0, 0, 0, 28, 0, 67, 0, 67, 0, 48, 0, 0, 88, 89, 90, 32, 0, 0, 0, 0, 0, 0,
    246, 214, 0, 1, 0, 0, 0, 0, 211, 45, 115, 102, 51, 50, 0, 0, 0, 0, 0, 1, 12, 66, 0, 0, 5, 222,
    255, 255, 243, 37, 0, 0, 7, 147, 0, 0, 253, 144, 255, 255, 251, 161, 255, 255, 253, 162, 0, 0,
    3, 220, 0, 0, 192, 110, 88, 89, 90, 32, 0, 0, 0, 0, 0, 0, 131, 223, 0, 0, 61, 191, 255, 255,
    255, 187, 88, 89, 90, 32, 0, 0, 0, 0, 0, 0, 74, 191, 0, 0, 177, 55, 0, 0, 10, 185, 88, 89, 90,
    32, 0, 0, 0, 0, 0, 0, 40, 56, 0, 0, 17, 10, 0, 0, 200, 185, 112, 97, 114, 97, 0, 0, 0, 0, 0, 3,
    0, 0, 0, 2, 102, 105, 0, 0, 242, 167, 0, 0, 13, 89, 0, 0, 19, 208, 0, 0, 10, 91,
];

fn read_icc(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::ImageDecoder;
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .unwrap()
        .into_decoder()
        .unwrap()
        .icc_profile()
        .unwrap()
}

fn png_chunk_names(bytes: &[u8]) -> Vec<[u8; 4]> {
    let mut names = Vec::new();
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes(bytes[pos..pos + 4].try_into().unwrap()) as usize;
        let mut name = [0; 4];
        name.copy_from_slice(&bytes[pos + 4..pos + 8]);
        names.push(name);
        if &name == b"IEND" {
            break;
        }
        pos = pos.saturating_add(12).saturating_add(len);
    }
    names
}

fn jpeg_with_icc(icc: &[u8]) -> Vec<u8> {
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 95)
        .encode(
            &[180u8; 16 * 12 * 3],
            16,
            12,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    let mut payload = b"ICC_PROFILE\0".to_vec();
    payload.extend_from_slice(&[1, 1]);
    payload.extend_from_slice(icc);
    let mut segment = vec![0xFF, 0xE2];
    segment.extend_from_slice(&((payload.len() + 2) as u16).to_be_bytes());
    segment.extend(payload);
    // Also a bulky comment, so stripping still has something to remove.
    let mut comment = b"Ghostie comment".to_vec();
    comment.extend(std::iter::repeat_n(b'x', 2000));
    let mut com = vec![0xFF, 0xFE];
    com.extend_from_slice(&((comment.len() + 2) as u16).to_be_bytes());
    com.extend(comment);
    jpeg.splice(2..2, segment);
    jpeg.splice(2..2, com);
    jpeg
}

fn png_with_icc(icc: &[u8]) -> Vec<u8> {
    let mut png = Vec::new();
    {
        use image::ImageEncoder;
        let mut encoder = image::codecs::png::PngEncoder::new(&mut png);
        encoder.set_icc_profile(icc.to_vec()).unwrap();
        encoder
            .write_image(
                &[40u8; 16 * 12 * 4],
                16,
                12,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
    }
    png
}

fn webp_with_icc(icc: &[u8]) -> Vec<u8> {
    let encoded = webp::Encoder::from_rgba(&[90u8; 16 * 12 * 4], 16, 12)
        .encode(100.0)
        .to_vec();
    embed_webp_icc(&encoded, icc, 16, 12).unwrap()
}

#[test]
fn explicit_same_format_quality_reencodes_and_may_keep_the_original() {
    let dir = scratch("explicit-quality");

    let jpeg_in = dir.join("photo.jpg");
    let jpeg = jpeg_with_icc(DISPLAY_P3_V4_ICC);
    fs::write(&jpeg_in, &jpeg).unwrap();
    let reencoded = optimize_file(
        &jpeg_in,
        &OptimizeOptions {
            output_format: OutputFormat::Jpeg,
            jpeg_quality: 40,
            add_suffix: true,
            keep_original_if_bigger: false,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_ne!(
        reencoded.action,
        OutcomeAction::Copied,
        "an explicit JPEG quality must re-encode, not copy"
    );
    let jpeg_out = fs::read(&reencoded.output).unwrap();
    assert_ne!(jpeg_out, jpeg);
    assert_eq!(
        sniff_format(&jpeg_out, &reencoded.output),
        Some(ImageFormat::Jpeg)
    );
    assert_eq!(read_icc(&jpeg_out).as_deref(), Some(DISPLAY_P3_V4_ICC));

    // Same-format re-encoding is optional: a quality-100 WebP is already tight,
    // so re-encoding it (and embedding its ICC) does not shrink, and the
    // original bytes are kept.
    let tight = webp_with_icc(DISPLAY_P3_V4_ICC);
    let tight_in = dir.join("tight.webp");
    fs::write(&tight_in, &tight).unwrap();
    let kept = optimize_file(
        &tight_in,
        &OptimizeOptions {
            output_format: OutputFormat::Webp,
            webp_quality: 100,
            suffix: "-tight".into(),
            keep_original_if_bigger: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert!(
        kept.action.kept_original(),
        "a larger same-format re-encode must fall back, got {:?}",
        kept.action
    );
    assert_eq!(fs::read(&kept.output).unwrap(), tight);
    assert_eq!(kept.new_size, tight.len() as u64);

    let webp_in = dir.join("photo.webp");
    let webp = webp_with_icc(DISPLAY_P3_V4_ICC);
    fs::write(&webp_in, &webp).unwrap();
    let web = optimize_file(
        &webp_in,
        &OptimizeOptions {
            save_mode: SaveMode::Original,
            add_subfolder: false,
            suffix: "-web".into(),
            resize_width: 0,
            resize_height: 0,
            ..OptimizeOptions::web()
        },
        &|_| {},
    )
    .unwrap();
    assert_ne!(
        web.action,
        OutcomeAction::Copied,
        "an explicit WebP output must re-encode even when no resize applies"
    );
    let webp_out = fs::read(&web.output).unwrap();
    assert_ne!(webp_out, webp);
    assert_eq!(read_icc(&webp_out).as_deref(), Some(DISPLAY_P3_V4_ICC));

    // Keep Original still copies a format with no lossless optimizer.
    let original = optimize_file(
        &webp_in,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(original.action, OutcomeAction::Copied);
    assert_eq!(fs::read(&original.output).unwrap(), webp);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn explicit_avif_without_resize_is_copied() {
    let dir = scratch("avif-copy");
    let input = dir.join("photo.avif");
    // A minimal ftyp the sniffer accepts. The copy path must not try to decode it.
    let mut avif = vec![0, 0, 0, 24];
    avif.extend_from_slice(b"ftypavif");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(b"avifmif1");
    avif.extend_from_slice(b"not-a-real-payload");
    fs::write(&input, &avif).unwrap();

    let copied = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Avif,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(copied.action, OutcomeAction::Copied);
    assert_eq!(fs::read(&copied.output).unwrap(), avif);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn strip_all_keeps_color_profiles() {
    let dir = scratch("strip-color");
    let extreme = OptimizeOptions {
        add_suffix: true,
        zopfli: false,
        ..OptimizeOptions::extreme()
    };

    let jpeg_in = dir.join("p3.jpg");
    let jpeg = jpeg_with_icc(DISPLAY_P3_V4_ICC);
    fs::write(&jpeg_in, &jpeg).unwrap();
    let jpeg_result = optimize_file(&jpeg_in, &extreme, &|_| {}).unwrap();
    assert_eq!(jpeg_result.action, OutcomeAction::Optimized);
    let jpeg_out = fs::read(&jpeg_result.output).unwrap();
    assert!(jpeg_out.windows(11).any(|w| w == b"ICC_PROFILE"));
    assert_eq!(read_icc(&jpeg_out).as_deref(), Some(DISPLAY_P3_V4_ICC));
    assert!(
        !jpeg_out.windows(15).any(|w| w == b"Ghostie comment"),
        "non-color metadata should still be stripped"
    );

    let png_in = dir.join("p3.png");
    let png = png_with_icc(DISPLAY_P3_V4_ICC);
    fs::write(&png_in, &png).unwrap();
    let png_result = optimize_file(&png_in, &extreme, &|_| {}).unwrap();
    let png_out = fs::read(&png_result.output).unwrap();
    let names = png_chunk_names(&png_out);
    assert!(
        names.iter().any(|name| name == b"iCCP"),
        "extreme PNG lost iCCP: {names:?}"
    );
    assert_eq!(read_icc(&png_out).as_deref(), Some(DISPLAY_P3_V4_ICC));

    let webp_in = dir.join("p3.webp");
    fs::write(&webp_in, webp_with_icc(DISPLAY_P3_V4_ICC)).unwrap();
    let web = OptimizeOptions {
        save_mode: SaveMode::Original,
        add_subfolder: false,
        add_suffix: true,
        resize_width: 0,
        resize_height: 0,
        ..OptimizeOptions::web()
    };
    let web_result = optimize_file(&webp_in, &web, &|_| {}).unwrap();
    let webp_out = fs::read(&web_result.output).unwrap();
    assert!(
        webp_out.windows(4).any(|w| w == b"ICCP"),
        "web preset dropped the WebP ICCP chunk"
    );
    assert_eq!(read_icc(&webp_out).as_deref(), Some(DISPLAY_P3_V4_ICC));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sixteen_bit_png_stays_sixteen_bit_when_resized() {
    let dir = scratch("sixteen");
    let input = dir.join("deep.png");
    let img = image::ImageBuffer::<image::Rgba<u16>, _>::from_fn(16, 16, |x, _| {
        image::Rgba([x as u16 * 4000 + 1, 2, 3, 65535])
    });
    image::DynamicImage::ImageRgba16(img).save(&input).unwrap();
    let result = optimize_file(
        &input,
        &OptimizeOptions {
            resize_width: 8,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(result.action, OutcomeAction::Resized);
    let out = image::open(&result.output).unwrap();
    assert!(out.color().bytes_per_pixel() > 4, "{:?}", out.color());
    fs::remove_dir_all(dir).unwrap();
}

fn png_crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(name);
    out.extend_from_slice(data);
    let crc = png_crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn extract_idat_payload(single_png: &[u8]) -> Vec<u8> {
    let mut idat = Vec::new();
    let mut pos = 8;
    while pos + 8 <= single_png.len() {
        let len = u32::from_be_bytes(single_png[pos..pos + 4].try_into().unwrap()) as usize;
        let name = &single_png[pos + 4..pos + 8];
        if name == b"IDAT" {
            idat.extend_from_slice(&single_png[pos + 8..pos + 8 + len]);
        }
        pos += 12 + len;
    }
    idat
}

fn sample_apng() -> Vec<u8> {
    let frame1 = encode_png_rgba(4, 4, &[220u8; 4 * 4 * 4]).unwrap();
    let frame2 = encode_png_rgba(4, 4, &[40u8; 4 * 4 * 4]).unwrap();
    let idat1 = extract_idat_payload(&frame1);
    let idat2 = extract_idat_payload(&frame2);

    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    // Copy IHDR from frame1 (bytes 8..33).
    out.extend_from_slice(&frame1[8..33]);

    // pHYs: 2835x2835 px/m (~72 DPI), unit = meter (1).
    let mut phys = Vec::new();
    phys.extend_from_slice(&2835u32.to_be_bytes());
    phys.extend_from_slice(&2835u32.to_be_bytes());
    phys.push(1);
    push_png_chunk(&mut out, b"pHYs", &phys);

    // Strippable tEXt metadata.
    let mut text = b"Comment\0".to_vec();
    text.extend(std::iter::repeat_n(b'M', 1024));
    push_png_chunk(&mut out, b"tEXt", &text);

    // acTL: 2 frames, infinite loop (0).
    let mut actl = Vec::new();
    actl.extend_from_slice(&2u32.to_be_bytes());
    actl.extend_from_slice(&0u32.to_be_bytes());
    push_png_chunk(&mut out, b"acTL", &actl);

    let make_fctl = |seq: u32| {
        let mut fctl = Vec::with_capacity(26);
        fctl.extend_from_slice(&seq.to_be_bytes());
        fctl.extend_from_slice(&4u32.to_be_bytes()); // width
        fctl.extend_from_slice(&4u32.to_be_bytes()); // height
        fctl.extend_from_slice(&0u32.to_be_bytes()); // x_offset
        fctl.extend_from_slice(&0u32.to_be_bytes()); // y_offset
        fctl.extend_from_slice(&100u16.to_be_bytes()); // delay_num
        fctl.extend_from_slice(&1000u16.to_be_bytes()); // delay_den
        fctl.push(0); // dispose_op
        fctl.push(0); // blend_op
        fctl
    };

    push_png_chunk(&mut out, b"fcTL", &make_fctl(0));
    push_png_chunk(&mut out, b"IDAT", &idat1);
    push_png_chunk(&mut out, b"fcTL", &make_fctl(1));

    let mut fdat = 2u32.to_be_bytes().to_vec();
    fdat.extend_from_slice(&idat2);
    push_png_chunk(&mut out, b"fdAT", &fdat);
    push_png_chunk(&mut out, b"IEND", &[]);
    out
}

#[test]
fn apng_animation_and_phys_survive_strip_all_and_extreme_preset() {
    let dir = scratch("apng-extreme");
    let input = dir.join("anim.png");
    let apng = sample_apng();
    assert!(is_animated(&apng, ImageFormat::Png));
    fs::write(&input, &apng).unwrap();

    let result = optimize_file(
        &input,
        &OptimizeOptions {
            add_subfolder: false,
            add_suffix: true,
            keep_original_if_bigger: false,
            ..OptimizeOptions::extreme()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(result.action, OutcomeAction::Optimized);
    let out = fs::read(&result.output).unwrap();
    assert!(
        is_animated(&out, ImageFormat::Png),
        "StripMode::All must keep APNG animated"
    );
    let chunks = png_chunk_names(&out);
    assert!(chunks.contains(b"acTL"), "missing acTL: {chunks:?}");
    assert_eq!(
        chunks.iter().filter(|c| *c == b"fcTL").count(),
        2,
        "both fcTL chunks must survive: {chunks:?}"
    );
    assert!(chunks.contains(b"fdAT"), "missing fdAT: {chunks:?}");
    assert!(chunks.contains(b"pHYs"), "missing pHYs: {chunks:?}");
    assert!(
        !chunks.contains(b"tEXt"),
        "tEXt metadata should be stripped: {chunks:?}"
    );

    // Resizing or converting an APNG is still rejected to protect frames.
    let err = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Webp,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap_err();
    assert!(matches!(err, Error::Animated));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn corrupted_png_crc_is_rejected_without_clobbering_source() {
    let dir = scratch("png-bad-crc");
    let input = dir.join("damaged.png");
    let mut broken = png(180);
    // Flip a byte in the IDAT chunk's CRC (located right before the 12-byte IEND chunk).
    let idat_crc_byte = broken.len() - 13;
    broken[idat_crc_byte] ^= 0xFF;
    fs::write(&input, &broken).unwrap();

    let direct_err = optimize_png_bytes(&broken, &OptimizeOptions::default()).unwrap_err();
    assert!(matches!(direct_err, Error::Png(_)), "got {direct_err:?}");

    let file_err = optimize_file(
        &input,
        &OptimizeOptions {
            add_suffix: false,
            strip: StripMode::All,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap_err();
    assert!(matches!(file_err, Error::Png(_)), "got {file_err:?}");
    assert_eq!(
        fs::read(&input).unwrap(),
        broken,
        "damaged source must not be overwritten"
    );
    fs::remove_dir_all(dir).unwrap();
}

/// Build a valid 1- or 2-page classic RGB8 uncompressed 2x2 TIFF in LE (`II*\0`) or BE (`MM\0*`).
fn build_classic_tiff(little_endian: bool, multipage: bool) -> Vec<u8> {
    let u16_bytes = |v: u16| -> [u8; 2] {
        if little_endian {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let u32_bytes = |v: u32| -> [u8; 4] {
        if little_endian {
            v.to_le_bytes()
        } else {
            v.to_be_bytes()
        }
    };
    let short_val_offset = |v: u16| -> [u8; 4] {
        if little_endian {
            [v as u8, (v >> 8) as u8, 0, 0]
        } else {
            [(v >> 8) as u8, v as u8, 0, 0]
        }
    };
    let push_entry =
        |buf: &mut Vec<u8>, tag: u16, field_type: u16, count: u32, val_or_off: [u8; 4]| {
            buf.extend_from_slice(&u16_bytes(tag));
            buf.extend_from_slice(&u16_bytes(field_type));
            buf.extend_from_slice(&u32_bytes(count));
            buf.extend_from_slice(&val_or_off);
        };

    // Layout:
    // 0..8: header (IFD0 at offset 8)
    // 8..110: IFD0 (2 + 8*12 + 4 = 102 bytes)
    // 110..116: BitsPerSample [8, 8, 8] (6 bytes)
    // 116..128: Page 1 RGB pixels (2x2x3 = 12 bytes)
    // 128..230: IFD1 (if multipage, 102 bytes)
    // 230..236: IFD1 BitsPerSample [8, 8, 8]
    // 236..248: Page 2 RGB pixels (12 bytes)
    let mut out = Vec::new();
    out.extend_from_slice(if little_endian { b"II*\0" } else { b"MM\0*" });
    out.extend_from_slice(&u32_bytes(8));

    let write_ifd =
        |buf: &mut Vec<u8>, bps_off: u32, strip_off: u32, next_ifd: u32, pixel_fill: u8| {
            buf.extend_from_slice(&u16_bytes(8)); // 8 entries in ascending tag order
            push_entry(buf, 256, 3, 1, short_val_offset(2)); // ImageWidth = 2
            push_entry(buf, 257, 3, 1, short_val_offset(2)); // ImageLength = 2
            push_entry(buf, 258, 3, 3, u32_bytes(bps_off)); // BitsPerSample = [8,8,8]
            push_entry(buf, 259, 3, 1, short_val_offset(1)); // Compression = None
            push_entry(buf, 262, 3, 1, short_val_offset(2)); // PhotometricInterpretation = RGB
            push_entry(buf, 273, 4, 1, u32_bytes(strip_off)); // StripOffsets
            push_entry(buf, 277, 3, 1, short_val_offset(3)); // SamplesPerPixel = 3
            push_entry(buf, 279, 4, 1, u32_bytes(12)); // StripByteCounts = 12
            buf.extend_from_slice(&u32_bytes(next_ifd));
            for _ in 0..3 {
                buf.extend_from_slice(&u16_bytes(8));
            }
            buf.extend(std::iter::repeat_n(pixel_fill, 12));
        };

    write_ifd(&mut out, 110, 116, if multipage { 128 } else { 0 }, 200);
    if multipage {
        write_ifd(&mut out, 230, 236, 0, 50);
    }
    out
}

#[test]
fn multipage_tiff_rejected_on_transform_and_copied_intact_on_keep_original() {
    assert!(!is_multipage_tiff(b""));
    assert!(!is_multipage_tiff(b"II*\0\xFF\xFF\xFF\xFF"));
    assert!(!is_multipage_tiff(&build_classic_tiff(true, false)));
    assert!(!is_multipage_tiff(&build_classic_tiff(false, false)));

    let dir = scratch("multipage-tiff");
    for (name, le) in [("le.tif", true), ("be.tif", false)] {
        let tiff = build_classic_tiff(le, true);
        assert!(is_multipage_tiff(&tiff), "{name}");
        let input = dir.join(name);
        fs::write(&input, &tiff).unwrap();

        let convert_err = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: OutputFormat::Png,
                add_suffix: true,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap_err();
        assert!(
            matches!(convert_err, Error::MultiPageTiff),
            "{name}: {convert_err:?}"
        );

        let resize_err = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: OutputFormat::Original,
                resize_width: 1,
                shrink_only: true,
                add_suffix: true,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap_err();
        assert!(
            matches!(resize_err, Error::MultiPageTiff),
            "{name}: {resize_err:?}"
        );

        let copied = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: OutputFormat::Original,
                add_suffix: true,
                strip: StripMode::All,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(copied.action, OutcomeAction::Copied);
        assert_eq!(fs::read(&copied.output).unwrap(), tiff);
    }
    fs::remove_dir_all(dir).unwrap();
}

fn append_webp_chunk(webp: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8], vp8x_flag: u8) {
    assert_eq!(&webp[12..16], b"VP8X");
    webp[20] |= vp8x_flag;
    webp.extend_from_slice(fourcc);
    webp.extend_from_slice(&(data.len() as u32).to_le_bytes());
    webp.extend_from_slice(data);
    if data.len() % 2 == 1 {
        webp.push(0);
    }
    let riff_size = (webp.len() - 8) as u32;
    webp[4..8].copy_from_slice(&riff_size.to_le_bytes());
}

#[test]
fn webp_lossless_metadata_strip_handles_odd_padding_vp8x_flags_and_icc() {
    let dir = scratch("webp-strip");
    let mut webp = webp_with_icc(DISPLAY_P3_V4_ICC);
    // Odd-sized EXIF (3001 bytes) and XMP (1503 bytes) chunks exercise RIFF 1-byte padding.
    let mut exif = b"MM\0\x2A\0\0\0\x08\0\0\0\0\0\0".to_vec();
    exif.resize(3001, b'E');
    let xmp = vec![b'X'; 1503];
    append_webp_chunk(&mut webp, b"EXIF", &exif, 0x08);
    append_webp_chunk(&mut webp, b"XMP ", &xmp, 0x04);
    assert_eq!(webp[20] & (0x20 | 0x08 | 0x04), 0x20 | 0x08 | 0x04);

    let input = dir.join("meta.webp");
    fs::write(&input, &webp).unwrap();
    let before_rgba = image::load_from_memory(&webp).unwrap().to_rgba8();

    let result = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            strip: StripMode::Safe,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(result.action, OutcomeAction::Optimized);
    assert!(result.new_size < result.original_size);

    let stripped = fs::read(&result.output).unwrap();
    let riff_size = u32::from_le_bytes(stripped[4..8].try_into().unwrap()) as usize;
    assert_eq!(riff_size + 8, stripped.len());
    assert!(!stripped.windows(4).any(|w| w == b"EXIF"));
    assert!(!stripped.windows(4).any(|w| w == b"XMP "));
    assert_eq!(
        stripped[20] & (0x08 | 0x04),
        0,
        "VP8X EXIF & XMP flags must be cleared"
    );
    assert_ne!(stripped[20] & 0x20, 0, "VP8X ICCP flag must remain set");
    assert_eq!(read_icc(&stripped).as_deref(), Some(DISPLAY_P3_V4_ICC));
    assert_eq!(
        image::load_from_memory(&stripped).unwrap().to_rgba8(),
        before_rgba
    );

    // Stripping an already-clean WebP returns `Copied` without rewriting bytes.
    let second = optimize_file(
        &result.output,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            strip: StripMode::All,
            suffix: "-again".into(),
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(second.action, OutcomeAction::Copied);
    assert_eq!(fs::read(&second.output).unwrap(), stripped);

    // Animated WebP (`VP8X` animation bit 0x02 + `ANIM` + two `ANMF` chunks + `EXIF`)
    // keeps all animation chunks and `is_animated == true` when stripping metadata.
    let single = webp::Encoder::from_rgb(&[120u8; 4 * 4 * 3], 4, 4)
        .encode(90.0)
        .to_vec();
    assert_eq!(&single[12..16], b"VP8 ");
    let vp8_bitstream = &single[12..]; // `VP8 ` chunk header + payload (+ pad)
    let make_anmf = |duration_ms: u32| {
        let mut frame = Vec::new();
        frame.extend_from_slice(&[0, 0, 0, 0, 0, 0]); // x=0, y=0 (24-bit LE)
        frame.extend_from_slice(&[3, 0, 0, 3, 0, 0]); // w-1=3, h-1=3 (24-bit LE)
        frame.extend_from_slice(&duration_ms.to_le_bytes()[..3]);
        frame.push(0); // flags
        frame.extend_from_slice(vp8_bitstream);
        frame
    };
    let mut anim_webp = Vec::new();
    anim_webp.extend_from_slice(b"RIFF\0\0\0\0WEBP");
    // VP8X (10 bytes): animation flag 0x02, canvas 4x4 -> w-1=3, h-1=3
    anim_webp.extend_from_slice(b"VP8X");
    anim_webp.extend_from_slice(&10u32.to_le_bytes());
    anim_webp.extend_from_slice(&[0x02, 0, 0, 0, 3, 0, 0, 3, 0, 0]);
    // ANIM (6 bytes): bg color + loop count 0
    anim_webp.extend_from_slice(b"ANIM");
    anim_webp.extend_from_slice(&6u32.to_le_bytes());
    anim_webp.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
    for ms in [80u32, 120] {
        let anmf = make_anmf(ms);
        anim_webp.extend_from_slice(b"ANMF");
        anim_webp.extend_from_slice(&(anmf.len() as u32).to_le_bytes());
        anim_webp.extend_from_slice(&anmf);
        if anmf.len() % 2 == 1 {
            anim_webp.push(0);
        }
    }
    let riff_len = (anim_webp.len() - 8) as u32;
    anim_webp[4..8].copy_from_slice(&riff_len.to_le_bytes());
    append_webp_chunk(&mut anim_webp, b"EXIF", &exif, 0x08);
    assert!(is_animated(&anim_webp, ImageFormat::Webp));

    let anim_in = dir.join("anim.webp");
    fs::write(&anim_in, &anim_webp).unwrap();
    let anim_res = optimize_file(
        &anim_in,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            strip: StripMode::All,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(anim_res.action, OutcomeAction::Optimized);
    let anim_out = fs::read(&anim_res.output).unwrap();
    assert!(is_animated(&anim_out, ImageFormat::Webp));
    assert!(!anim_out.windows(4).any(|w| w == b"EXIF"));
    assert_eq!(anim_out[20] & 0x08, 0);
    assert_eq!(anim_out.windows(4).filter(|w| *w == b"ANMF").count(), 2);

    fs::remove_dir_all(dir).unwrap();
}

fn jpeg_marker_order(bytes: &[u8]) -> Vec<u8> {
    assert!(bytes.starts_with(&[0xFF, 0xD8]));
    let mut markers = Vec::new();
    let mut pos = 2;
    while pos + 1 < bytes.len() {
        while bytes.get(pos) == Some(&0xFF) && bytes.get(pos + 1) == Some(&0xFF) {
            pos += 1;
        }
        assert_eq!(bytes[pos], 0xFF);
        let marker = bytes[pos + 1];
        markers.push(marker);
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            pos += 2;
            continue;
        }
        let len = u16::from_be_bytes([bytes[pos + 2], bytes[pos + 3]]) as usize;
        pos += 2 + len;
    }
    markers
}

#[test]
fn jpeg_strip_places_app1_before_dqt_sof_and_differentiates_safe_vs_all() {
    // Start with a rotated JPEG carrying EXIF orientation=6, ICC profile, JFIF APP0, and COM.
    let mut jpeg = jpeg_with_exif_orientation(32, 16, 6);
    let mut icc_payload = b"ICC_PROFILE\0\x01\x01".to_vec();
    icc_payload.extend_from_slice(DISPLAY_P3_V4_ICC);
    let mut app2 = vec![0xFF, 0xE2];
    app2.extend_from_slice(&((icc_payload.len() + 2) as u16).to_be_bytes());
    app2.extend(icc_payload);
    let com_body = b"Camera Serial 123456";
    let mut com = vec![0xFF, 0xFE];
    com.extend_from_slice(&((com_body.len() + 2) as u16).to_be_bytes());
    com.extend_from_slice(com_body);
    jpeg.splice(2..2, app2);
    jpeg.splice(2..2, com);

    let safe = strip_jpeg_metadata(&jpeg, StripMode::Safe).unwrap();
    let all = strip_jpeg_metadata(&jpeg, StripMode::All).unwrap();
    assert!(
        all.len() < safe.len(),
        "StripMode::All ({}) should strip JFIF APP0 and be smaller than Safe ({})",
        all.len(),
        safe.len()
    );

    let safe_markers = jpeg_marker_order(&safe);
    let all_markers = jpeg_marker_order(&all);
    // Safe keeps APP0 (0xE0) followed immediately by minimal Exif APP1 (0xE1), before DQT/SOF.
    assert_eq!(&safe_markers[..3], &[0xE0, 0xE1, 0xE2], "{safe_markers:x?}");
    // All drops APP0, placing minimal Exif APP1 (0xE1) immediately after SOI, before DQT/SOF.
    assert_eq!(&all_markers[..2], &[0xE1, 0xE2], "{all_markers:x?}");
    let first_table_or_sof = |m: &[u8]| {
        m.iter()
            .position(|&x| matches!(x, 0xDB | 0xC0..=0xCF))
            .unwrap()
    };
    assert!(
        safe_markers.iter().position(|&x| x == 0xE1).unwrap() < first_table_or_sof(&safe_markers)
    );
    assert!(
        all_markers.iter().position(|&x| x == 0xE1).unwrap() < first_table_or_sof(&all_markers)
    );

    for out in [&safe, &all] {
        assert!(!out.windows(com_body.len()).any(|w| w == com_body));
        assert_eq!(read_icc(out).as_deref(), Some(DISPLAY_P3_V4_ICC));
        use image::ImageDecoder;
        let mut decoder = image::ImageReader::new(std::io::Cursor::new(out))
            .with_guessed_format()
            .unwrap()
            .into_decoder()
            .unwrap();
        assert_eq!(
            decoder.orientation().unwrap(),
            image::metadata::Orientation::Rotate90
        );
        assert_eq!(
            image::load_from_memory(out).unwrap().to_rgb8(),
            image::load_from_memory(&jpeg).unwrap().to_rgb8()
        );
    }
}

#[test]
fn cancellation_before_write_prevents_disk_mutation_and_preserves_real_errors() {
    let dir = scratch("cancel-write-and-errors");

    // 1. Pre-cancelled batch emits Cancelled without emitting initial 0.02 Progress.
    let pre_in = dir.join("pre.png");
    fs::write(&pre_in, png(90)).unwrap();
    let (tx, rx) = mpsc::channel();
    run_batch(
        vec![BatchItem::new(1, pre_in)],
        OptimizeOptions::default(),
        Arc::new(AtomicBool::new(true)),
        tx,
    );
    let pre_events: Vec<_> = rx.iter().collect();
    assert_eq!(pre_events.len(), 1, "{pre_events:?}");
    assert!(matches!(pre_events[0], JobEvent::Cancelled { id: 1 }));

    // 2. Cancelling at progress >= 0.9 (after encode, right before atomic_write_mode)
    // leaves an in-place source file untouched and creates no output file.
    let inplace = dir.join("inplace.png");
    let mut shrinkable = png(120);
    let mut text = b"Comment\0".to_vec();
    text.extend(std::iter::repeat_n(b'Z', 8192));
    let iend_pos = shrinkable.windows(4).position(|w| w == b"IEND").unwrap() - 4;
    let mut text_chunk = Vec::new();
    push_png_chunk(&mut text_chunk, b"tEXt", &text);
    shrinkable.splice(iend_pos..iend_pos, text_chunk);
    fs::write(&inplace, &shrinkable).unwrap();

    let cancel = AtomicBool::new(false);
    let err = optimize_file_cancellable(
        &inplace,
        &OptimizeOptions {
            add_suffix: false,
            strip: StripMode::All,
            ..Default::default()
        },
        None,
        Some(&cancel),
        &|p| {
            if p >= 0.9 {
                cancel.store(true, std::sync::atomic::Ordering::SeqCst);
            }
        },
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled), "got {err:?}");
    assert_eq!(
        fs::read(&inplace).unwrap(),
        shrinkable,
        "in-place source must not be overwritten after cancel"
    );

    // 3. Real I/O and corrupt-image errors are NEVER masked as Cancelled even if
    // `cancel` becomes true while the worker is failing inside `optimize_png_bytes`.
    let corrupt_path = dir.join("corrupt.png");
    let mut bad_png = png(77);
    let iend_at = bad_png.windows(4).position(|w| w == b"IEND").unwrap() - 4;
    let idat_at = bad_png.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    // Corrupt IDAT CRC first, then insert bulky valid tEXt chunks before IDAT so
    // `optimize_png_bytes` spends measurable time verifying CRCs after `Progress(0.45)`.
    bad_png[iend_at - 1] ^= 0xFF;
    let mut padding_chunks = Vec::new();
    let payload = vec![b'P'; 65_536];
    for _ in 0..32 {
        push_png_chunk(&mut padding_chunks, b"tEXt", &payload);
    }
    bad_png.splice(idat_at..idat_at, padding_chunks);
    fs::write(&corrupt_path, &bad_png).unwrap();

    let cancel = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let (relay_tx, relay_rx) = mpsc::channel();
    let cancel_flipper = cancel.clone();
    let flipper = std::thread::spawn(move || {
        for ev in rx {
            if matches!(ev, JobEvent::Progress { progress, .. } if progress >= 0.45) {
                cancel_flipper.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            relay_tx.send(ev).unwrap();
        }
    });
    run_batch(
        vec![BatchItem::new(42, corrupt_path)],
        OptimizeOptions {
            threads: ThreadSetting::Fixed(1),
            ..Default::default()
        },
        cancel.clone(),
        tx,
    );
    flipper.join().unwrap();
    assert!(cancel.load(std::sync::atomic::Ordering::SeqCst));
    let events: Vec<_> = relay_rx.iter().collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, JobEvent::Failed { id: 42, .. })),
        "corrupt PNG error was masked as Cancelled: {events:?}"
    );
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, JobEvent::Cancelled { .. })),
        "must not emit Cancelled on real error: {events:?}"
    );

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn external_source_modification_aborts_in_place_overwrite() {
    let dir = scratch("source-modified");
    let input = dir.join("live.png");
    let mut original = png(50);
    let iend_pos = original.windows(4).position(|w| w == b"IEND").unwrap() - 4;
    let mut extra = Vec::new();
    push_png_chunk(&mut extra, b"tEXt", &vec![b'A'; 4096]);
    original.splice(iend_pos..iend_pos, extra);
    fs::write(&input, &original).unwrap();

    let newer_external = png(210);
    let modified_once = AtomicBool::new(false);
    let err = optimize_file(
        &input,
        &OptimizeOptions {
            add_suffix: false,
            strip: StripMode::All,
            ..Default::default()
        },
        &|p| {
            if p >= 0.8 && !modified_once.swap(true, std::sync::atomic::Ordering::SeqCst) {
                fs::write(&input, &newer_external).unwrap();
            }
        },
    )
    .unwrap_err();
    assert!(matches!(err, Error::SourceModified), "got {err:?}");
    assert_eq!(
        fs::read(&input).unwrap(),
        newer_external,
        "external edit made mid-encode must not be clobbered"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn probe_header_bounded_limits_and_structured_error_localization() {
    let dir = scratch("probe-and-limits");

    // Misnamed extension: `probe_header` sniffs magic bytes without decoding pixels.
    let misnamed = dir.join("actually_png.jpg");
    let raw_png = encode_png_rgba(6, 4, &[123; 6 * 4 * 4]).unwrap();
    fs::write(&misnamed, &raw_png).unwrap();
    let header_probe = probe_header(&misnamed);
    assert_eq!(header_probe.format, Some(ImageFormat::Png));
    assert_eq!(
        (header_probe.width, header_probe.height),
        (Some(6), Some(4))
    );
    assert!(header_probe.thumbnail_png.is_none());
    assert_eq!(header_probe.file_size, raw_png.len() as u64);

    // Crafted PNG header claiming dimensions > MAX_EDGE is rejected as Error::TooLarge
    // in both Keep Original and thumbnail_png before allocating pixels.
    let huge_path = dir.join("bomb.bmp");
    let mut huge_png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&(MAX_EDGE + 1).to_be_bytes());
    ihdr.extend_from_slice(&64u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_png_chunk(&mut huge_png, b"IHDR", &ihdr);
    push_png_chunk(&mut huge_png, b"IEND", &[]);
    fs::write(&huge_path, &huge_png).unwrap();

    assert!(matches!(
        thumbnail_png(&huge_path, 72),
        Err(Error::TooLarge)
    ));
    assert!(matches!(
        optimize_file(&huge_path, &OptimizeOptions::default(), &|_| {}),
        Err(Error::TooLarge)
    ));

    // Structured errors format dynamically in any requested locale without racing on CURRENT_LOCALE.
    set_current_locale(Locale::ZhCn);
    let errs = [
        Error::MultiPageTiff,
        Error::Cancelled,
        Error::SourceModified,
        Error::AvifDecodeUnsupported,
        Error::ReencodeUnsupported(ImageFormat::Gif),
        Error::OutputTooLarge,
        Error::CorruptJpeg,
        Error::CorruptWebp,
    ];
    for err in &errs {
        let zh = err.localized_message(Locale::ZhCn);
        let en = err.localized_message(Locale::En);
        assert_ne!(zh, en, "{err:?}");
        assert!(
            en.is_ascii() || en.contains('×'),
            "unexpected non-English copy: {en}"
        );
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn webp_oversized_edge_returns_error_without_panicking_batch() {
    let dir = scratch("webp-max-dim");
    let wide_path = dir.join("wide.png");
    let normal_path = dir.join("normal.png");
    // 16384x16 is valid under MAX_EDGE (32768) and MAX_PIXELS (100M),
    // but exceeds WebP's 16,383 px maximum edge limit.
    let wide_rgba = vec![128u8; 16_384 * 16 * 4];
    let wide_png = encode_png_rgba(16_384, 16, &wide_rgba).unwrap();
    fs::write(&wide_path, &wide_png).unwrap();
    fs::write(&normal_path, png(90)).unwrap();

    let opts = OptimizeOptions {
        output_format: OutputFormat::Webp,
        add_suffix: true,
        resize_width: 0,
        resize_height: 0,
        ..Default::default()
    };
    let err = optimize_file(&wide_path, &opts, &|_| {}).unwrap_err();
    assert!(matches!(err, Error::OutputTooLarge), "got {err:?}");
    assert!(!dir.join("wide-min.webp").exists());

    // In a batch, the oversized WebP fails cleanly while sibling items succeed.
    let (tx, rx) = mpsc::channel();
    run_batch(
        vec![BatchItem::new(1, wide_path), BatchItem::new(2, normal_path)],
        OptimizeOptions {
            threads: ThreadSetting::Fixed(2),
            ..opts
        },
        Arc::new(AtomicBool::new(false)),
        tx,
    );
    let events: Vec<_> = rx.iter().collect();
    assert!(
        events
            .iter()
            .any(|e| matches!(e, JobEvent::Failed { id: 1, .. })),
        "oversized WebP must emit Failed: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| matches!(e, JobEvent::Finished { id: 2, .. })),
        "normal sibling must still finish: {events:?}"
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn truncated_ftyp_buffers_do_not_panic_in_sniff_probe_or_optimize() {
    let dir = scratch("truncated-ftyp");
    for len in [13usize, 14, 15] {
        let mut buf = b"\x00\x00\x00\x18ftypavif000".to_vec();
        buf.truncate(len);
        let path = dir.join(format!("trunc_{len}.avif"));
        fs::write(&path, &buf).unwrap();

        assert_eq!(sniff_format(&buf, &path), None);
        let probed = probe_header(&path);
        assert_eq!(probed.file_size, len as u64);
        let err = optimize_file(&path, &OptimizeOptions::default(), &|_| {}).unwrap_err();
        assert!(
            matches!(err, Error::UnsupportedFormat),
            "len={len}: {err:?}"
        );
    }
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn exif_orientation_drives_resize_decision_and_outcome_action() {
    use image::GenericImageView;

    let dir = scratch("exif-resize-decision");
    // Stored as 40x20 with EXIF orientation 6 (Rotate90) -> displayed as 20x40.
    let original = jpeg_with_exif_orientation(40, 20, 6);
    let input = dir.join("portrait.jpg");
    fs::write(&input, &original).unwrap();

    // Direction A: displayed height is 40 > 30, so FitHeight(30) with shrink_only MUST resize to 15x30.
    let shrunk = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            resize_width: 0,
            resize_height: 30,
            shrink_only: true,
            suffix: "-shrunk".into(),
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(shrunk.action, OutcomeAction::Resized);
    assert_eq!((shrunk.width, shrunk.height), (15, 30));
    let shrunk_img = image::open(&shrunk.output).unwrap();
    assert_eq!(shrunk_img.dimensions(), (15, 30));

    // Direction B: displayed width is 20 <= 30, so FitWidth(30) with shrink_only MUST NOT resize
    // or lossily re-encode; it must copy original bytes untouched.
    let kept = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            resize_width: 30,
            resize_height: 0,
            shrink_only: true,
            keep_original_if_bigger: true,
            suffix: "-kept".into(),
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(kept.action, OutcomeAction::Copied);
    assert_eq!((kept.width, kept.height), (20, 40));
    assert_eq!(
        fs::read(&kept.output).unwrap(),
        original,
        "must not lossily re-encode when post-orientation resize is a no-op"
    );

    // Direction C: Exact(40, 20) with shrink_only=false differs from displayed 20x40, so MUST resize.
    let exact = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            resize_width: 40,
            resize_height: 20,
            shrink_only: false,
            suffix: "-exact".into(),
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(exact.action, OutcomeAction::Resized);
    assert_eq!((exact.width, exact.height), (40, 20));
    assert_eq!(image::open(&exact.output).unwrap().dimensions(), (40, 20));

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn webp_strip_preserves_exif_orientation_and_removes_other_metadata() {
    let dir = scratch("webp-exif-orientation");
    let mut webp = webp_with_icc(DISPLAY_P3_V4_ICC);
    // Build an EXIF chunk with Orientation = 6 (Rotate90) plus bulky private metadata.
    let mut exif = b"II*\0".to_vec();
    exif.extend_from_slice(&8u32.to_le_bytes());
    exif.extend_from_slice(&1u16.to_le_bytes());
    exif.extend_from_slice(&0x0112u16.to_le_bytes());
    exif.extend_from_slice(&3u16.to_le_bytes());
    exif.extend_from_slice(&1u32.to_le_bytes());
    exif.extend_from_slice(&6u16.to_le_bytes());
    exif.extend_from_slice(&[0, 0]);
    exif.extend_from_slice(&0u32.to_le_bytes());
    exif.extend_from_slice(b"SECRET_CAMERA_SERIAL_9999");
    exif.resize(2001, b'P');
    let xmp = vec![b'X'; 501];
    append_webp_chunk(&mut webp, b"EXIF", &exif, 0x08);
    append_webp_chunk(&mut webp, b"XMP ", &xmp, 0x04);

    let input = dir.join("rotated.webp");
    fs::write(&input, &webp).unwrap();
    let before_rgba = image::load_from_memory(&webp).unwrap().to_rgba8();

    for (label, opts) in [
        (
            "safe",
            OptimizeOptions {
                output_format: OutputFormat::Original,
                strip: StripMode::Safe,
                suffix: "-safe".into(),
                ..Default::default()
            },
        ),
        (
            "extreme",
            OptimizeOptions {
                add_subfolder: false,
                add_suffix: true,
                suffix: "-extreme".into(),
                zopfli: false,
                ..OptimizeOptions::extreme()
            },
        ),
    ] {
        let res = optimize_file(&input, &opts, &|_| {}).unwrap();
        assert_eq!(res.action, OutcomeAction::Optimized, "{label}");
        assert!(res.new_size < res.original_size, "{label}");
        let out = fs::read(&res.output).unwrap();
        assert!(!out.windows(4).any(|w| w == b"XMP "), "{label}");
        assert!(
            !out.windows(20).any(|w| w == b"SECRET_CAMERA_SERIAL"),
            "{label}: private EXIF payload must be stripped"
        );
        assert_ne!(out[20] & 0x08, 0, "{label}: VP8X EXIF flag must stay set");
        assert_eq!(out[20] & 0x04, 0, "{label}: VP8X XMP flag must be cleared");
        assert_eq!(
            read_icc(&out).as_deref(),
            Some(DISPLAY_P3_V4_ICC),
            "{label}"
        );
        assert_eq!(
            image::load_from_memory(&out).unwrap().to_rgba8(),
            before_rgba,
            "{label}"
        );
        use image::ImageDecoder;
        let mut decoder = image::ImageReader::new(std::io::Cursor::new(&out))
            .with_guessed_format()
            .unwrap()
            .into_decoder()
            .unwrap();
        assert_eq!(
            decoder.orientation().unwrap(),
            image::metadata::Orientation::Rotate90,
            "{label}: orientation must survive WebP strip"
        );

        // Idempotent: stripping a second time produces Copied with identical bytes.
        let second = optimize_file(
            &res.output,
            &OptimizeOptions {
                output_format: OutputFormat::Original,
                strip: StripMode::All,
                suffix: "-again".into(),
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(second.action, OutcomeAction::Copied, "{label} second pass");
        assert_eq!(
            fs::read(&second.output).unwrap(),
            out,
            "{label} second pass"
        );
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn avif_resize_returns_decode_unsupported_while_non_resize_copies() {
    let dir = scratch("avif-resize");
    let input = dir.join("photo.avif");
    let mut avif = vec![0, 0, 0, 24];
    avif.extend_from_slice(b"ftypavif");
    avif.extend_from_slice(&[0, 0, 0, 0]);
    avif.extend_from_slice(b"avifmif1");
    avif.extend_from_slice(b"not-a-real-payload");
    fs::write(&input, &avif).unwrap();

    for format in [OutputFormat::Original, OutputFormat::Avif] {
        let err = optimize_file(
            &input,
            &OptimizeOptions {
                output_format: format,
                resize_width: 100,
                resize_height: 0,
                shrink_only: true,
                add_suffix: true,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap_err();
        assert!(
            matches!(err, Error::AvifDecodeUnsupported),
            "{format:?}: got {err:?}"
        );
    }

    // Without resize, keeping Original or Avif still copies intact.
    let copied = optimize_file(
        &input,
        &OptimizeOptions {
            output_format: OutputFormat::Original,
            add_suffix: true,
            ..Default::default()
        },
        &|_| {},
    )
    .unwrap();
    assert_eq!(copied.action, OutcomeAction::Copied);
    assert_eq!(fs::read(&copied.output).unwrap(), avif);

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn sixteen_bit_grayscale_and_grayscale_alpha_pngs_stay_sixteen_bit_when_resized() {
    let dir = scratch("sixteen-gray");

    let l16_path = dir.join("gray16.png");
    let l16_img = image::ImageBuffer::<image::Luma<u16>, _>::from_fn(16, 16, |x, y| {
        image::Luma([x as u16 * 4000 + y as u16 * 17 + 1])
    });
    image::DynamicImage::ImageLuma16(l16_img)
        .save(&l16_path)
        .unwrap();

    let la16_path = dir.join("gray_alpha16.png");
    let la16_img = image::ImageBuffer::<image::LumaA<u16>, _>::from_fn(16, 16, |x, y| {
        image::LumaA([x as u16 * 4000 + 1, y as u16 * 3000 + 2])
    });
    image::DynamicImage::ImageLumaA16(la16_img)
        .save(&la16_path)
        .unwrap();

    for path in [&l16_path, &la16_path] {
        let result = optimize_file(
            path,
            &OptimizeOptions {
                resize_width: 8,
                add_suffix: true,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(result.action, OutcomeAction::Resized);
        let out = image::open(&result.output).unwrap();
        let bpc = out.color().bytes_per_pixel() / out.color().channel_count();
        assert_eq!(
            bpc,
            2,
            "{}: expected 16-bit output, got {:?}",
            path.display(),
            out.color()
        );
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn png_strip_safe_keeps_display_hints_and_color_while_all_is_strict_subset() {
    let mut src = encode_png_rgba(8, 8, &[120u8; 8 * 8 * 4]).unwrap();
    let idat_pos = src.windows(4).position(|w| w == b"IDAT").unwrap() - 4;
    let mut extras = Vec::new();
    // gAMA (4 bytes: 45455 = 1/2.2)
    push_png_chunk(&mut extras, b"gAMA", &45_455u32.to_be_bytes());
    // cHRM (32 bytes: sRGB chromaticities)
    let mut chrm = Vec::with_capacity(32);
    for v in [31270u32, 32900, 64000, 33000, 30000, 60000, 15000, 6000] {
        chrm.extend_from_slice(&v.to_be_bytes());
    }
    push_png_chunk(&mut extras, b"cHRM", &chrm);
    // sBIT (4 bytes for RGBA8)
    push_png_chunk(&mut extras, b"sBIT", &[8, 8, 8, 8]);
    // bKGD (6 bytes for RGBA8: R, G, B u16 BE)
    push_png_chunk(&mut extras, b"bKGD", &[0, 255, 0, 255, 0, 255]);
    // Private tEXt chunk
    push_png_chunk(&mut extras, b"tEXt", b"Author\0SecretName");
    src.splice(idat_pos..idat_pos, extras);

    let safe_out = optimize_png_bytes(
        &src,
        &OptimizeOptions {
            strip: StripMode::Safe,
            ..Default::default()
        },
    )
    .unwrap();
    let safe_chunks = png_chunk_names(&safe_out);
    assert!(
        safe_chunks.contains(b"gAMA"),
        "Safe lost gAMA: {safe_chunks:?}"
    );
    assert!(
        safe_chunks.contains(b"cHRM"),
        "Safe lost cHRM: {safe_chunks:?}"
    );
    assert!(
        safe_chunks.contains(b"bKGD"),
        "Safe lost bKGD: {safe_chunks:?}"
    );
    assert!(
        safe_chunks.contains(b"sBIT"),
        "Safe lost sBIT: {safe_chunks:?}"
    );
    assert!(
        !safe_chunks.contains(b"tEXt"),
        "Safe kept tEXt: {safe_chunks:?}"
    );

    let all_out = optimize_png_bytes(
        &src,
        &OptimizeOptions {
            strip: StripMode::All,
            ..Default::default()
        },
    )
    .unwrap();
    let all_chunks = png_chunk_names(&all_out);
    assert!(
        all_chunks.contains(b"gAMA"),
        "All lost gAMA: {all_chunks:?}"
    );
    assert!(
        all_chunks.contains(b"cHRM"),
        "All lost cHRM: {all_chunks:?}"
    );
    assert!(
        !all_chunks.contains(b"bKGD"),
        "All kept bKGD: {all_chunks:?}"
    );
    assert!(
        !all_chunks.contains(b"sBIT"),
        "All kept sBIT: {all_chunks:?}"
    );
    assert!(
        !all_chunks.contains(b"tEXt"),
        "All kept tEXt: {all_chunks:?}"
    );
}

#[test]
fn embed_webp_icc_handles_short_vp8x_and_replaces_existing_iccp() {
    // 20..=29 byte VP8X buffers must return None rather than panicking.
    for len in [20usize, 24, 29] {
        let mut short = b"RIFF\x00\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00".to_vec();
        short.resize(len, 0);
        let riff_len = (len - 8) as u32;
        short[4..8].copy_from_slice(&riff_len.to_le_bytes());
        assert_eq!(embed_webp_icc(&short, DISPLAY_P3_V4_ICC, 4, 4), None);
    }

    // Embedding ICC into a WebP that already has an ICCP chunk replaces it cleanly.
    let first = webp_with_icc(&[1u8; 64]);
    let replaced = embed_webp_icc(&first, DISPLAY_P3_V4_ICC, 16, 12).unwrap();
    assert_eq!(
        replaced.windows(4).filter(|w| *w == b"ICCP").count(),
        1,
        "must not emit duplicate ICCP chunks"
    );
    assert_eq!(read_icc(&replaced).as_deref(), Some(DISPLAY_P3_V4_ICC));
    image::load_from_memory(&replaced).unwrap();
}

#[test]
fn inplace_passthrough_returns_untouched_without_modifying_file() {
    let dir = scratch("inplace-untouched");
    let bmp_path = dir.join("pic.bmp");
    image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(4, 4, image::Rgb([10, 20, 30])))
        .save(&bmp_path)
        .unwrap();
    let bmp_bytes = fs::read(&bmp_path).unwrap();

    let jpg_path = dir.join("pic.jpg");
    let jpg_bytes = jpeg_with_icc(DISPLAY_P3_V4_ICC);
    fs::write(&jpg_path, &jpg_bytes).unwrap();

    for keep_bigger in [true, false] {
        let bmp_res = optimize_file(
            &bmp_path,
            &OptimizeOptions {
                output_format: OutputFormat::Original,
                add_suffix: false,
                strip: StripMode::None,
                keep_original_if_bigger: keep_bigger,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(
            bmp_res.action,
            OutcomeAction::Untouched,
            "keep_bigger={keep_bigger}"
        );
        assert!(bmp_res.kept_original);
        assert_eq!(fs::read(&bmp_path).unwrap(), bmp_bytes);

        let jpg_res = optimize_file(
            &jpg_path,
            &OptimizeOptions {
                output_format: OutputFormat::Original,
                add_suffix: false,
                strip: StripMode::None,
                keep_original_if_bigger: keep_bigger,
                ..Default::default()
            },
            &|_| {},
        )
        .unwrap();
        assert_eq!(
            jpg_res.action,
            OutcomeAction::Untouched,
            "keep_bigger={keep_bigger}"
        );
        assert!(jpg_res.kept_original);
        assert_eq!(fs::read(&jpg_path).unwrap(), jpg_bytes);
    }

    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn paths_equal_handles_symlinks_nonexistent_leaves_and_platform_case() {
    let dir = scratch("paths-equal");
    let real = dir.join("real");
    fs::create_dir_all(&real).unwrap();
    let file = real.join("Photo.PNG");
    fs::write(&file, png(42)).unwrap();

    assert!(paths_equal(&file, &file));
    assert!(paths_equal(
        &file,
        &real.join("..").join("real").join("Photo.PNG")
    ));
    assert!(!paths_equal(&file, &real.join("other.png")));

    #[cfg(unix)]
    {
        let link_dir = dir.join("link-dir");
        std::os::unix::fs::symlink(&real, &link_dir).unwrap();
        assert!(paths_equal(&file, &link_dir.join("Photo.PNG")));
        // Non-existent leaf under symlinked directory resolves equal to real directory.
        assert!(paths_equal(
            &real.join("new-output.png"),
            &link_dir.join("new-output.png")
        ));
    }

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        assert!(paths_equal(&file, &real.join("photo.png")));
        assert!(paths_equal(
            &real.join("Future.PNG"),
            &real.join("future.png")
        ));
    }

    fs::remove_dir_all(dir).unwrap();
}
