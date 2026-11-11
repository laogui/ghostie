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
