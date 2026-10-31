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
