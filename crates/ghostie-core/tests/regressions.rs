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
        vec![BatchItem { id: 1, path: a }, BatchItem { id: 2, path: b }],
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
    assert!(result.kept_original);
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
        vec![BatchItem { id: 1, path: input }],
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
