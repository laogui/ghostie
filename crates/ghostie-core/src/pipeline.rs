//! Decode, resize, encode, and lossless PNG optimization.
//!
//! Bytes are fully read before anything is written. Output goes to a temp file
//! in the destination directory and is renamed into place, so a crash or a
//! failed encode cannot truncate the original.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;

use fast_image_resize::images::Image;
use fast_image_resize::{PixelType, Resizer};
use image::codecs::avif::AvifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::{ExtendedColorType, ImageEncoder};
use rayon::prelude::*;

use crate::paths::{output_path, resolve_format, target_size};
use crate::{current_locale, Error, InterlaceMode, Locale, OptimizeOptions, StripMode};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Webp,
    Gif,
    Bmp,
    Tiff,
    Avif,
}

impl ImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Gif => "gif",
            Self::Bmp => "bmp",
            Self::Tiff => "tif",
            Self::Avif => "avif",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Png => "PNG",
            Self::Jpeg => "JPEG",
            Self::Webp => "WebP",
            Self::Gif => "GIF",
            Self::Bmp => "BMP",
            Self::Tiff => "TIFF",
            Self::Avif => "AVIF",
        }
    }

    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(Self::Png),
            "jpg" | "jpeg" => Some(Self::Jpeg),
            "webp" => Some(Self::Webp),
            "gif" => Some(Self::Gif),
            "bmp" => Some(Self::Bmp),
            "tif" | "tiff" => Some(Self::Tiff),
            "avif" => Some(Self::Avif),
            _ => None,
        }
    }

    pub fn from_path(path: &Path) -> Option<Self> {
        path.extension()
            .and_then(|e| e.to_str())
            .and_then(Self::from_extension)
    }
}

pub fn sniff_format(bytes: &[u8], path: &Path) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(ImageFormat::Png);
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(ImageFormat::Jpeg);
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return Some(ImageFormat::Gif);
    }
    if bytes.len() > 12 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        return Some(ImageFormat::Webp);
    }
    if bytes.starts_with(b"BM") {
        return Some(ImageFormat::Bmp);
    }
    if bytes.len() > 4 && (&bytes[0..4] == b"II*\0" || &bytes[0..4] == b"MM\0*") {
        return Some(ImageFormat::Tiff);
    }
    if bytes.len() > 12 && &bytes[4..8] == b"ftyp" {
        let brand = &bytes[8..12];
        if matches!(brand, b"avif" | b"avis" | b"mif1") {
            return Some(ImageFormat::Avif);
        }
    }
    let _ = path;
    None
}

#[derive(Debug, Clone)]
pub struct Probe {
    pub file_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: Option<ImageFormat>,
    pub thumbnail_png: Option<Vec<u8>>,
}

pub fn probe_image(path: &Path) -> Probe {
    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let format = ImageFormat::from_path(path);
    let dims = image::image_dimensions(path).ok();
    // Thumbnails of huge files are skipped so a batch of raw scans stays bounded.
    let thumbnail_png = if file_size > 0 && file_size <= 80 * 1024 * 1024 {
        thumbnail_png(path, 72).ok()
    } else {
        None
    };
    Probe {
        file_size,
        width: dims.map(|(w, _)| w),
        height: dims.map(|(_, h)| h),
        format,
        thumbnail_png,
    }
}

pub fn thumbnail_png(path: &Path, max_edge: u32) -> Result<Vec<u8>, Error> {
    let image = image::open(path)?;
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    let (tw, th) = cover_edge(w, h, max_edge.max(1));
    let pixels = if (tw, th) == (w, h) {
        rgba.into_raw()
    } else {
        resize_rgba(&rgba.into_raw(), w, h, tw, th)?.2
    };
    encode_png_rgba(tw, th, &pixels)
}

fn cover_edge(w: u32, h: u32, max_edge: u32) -> (u32, u32) {
    let long = w.max(h).max(1);
    if long <= max_edge {
        return (w.max(1), h.max(1));
    }
    if w >= h {
        target_size(w, h, max_edge, 0)
    } else {
        target_size(w, h, 0, max_edge)
    }
}

pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    PngEncoder::new(&mut buf).write_image(rgba, width, height, ExtendedColorType::Rgba8)?;
    Ok(buf)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizeOutcome {
    pub output: PathBuf,
    pub original_size: u64,
    pub new_size: u64,
    pub width: u32,
    pub height: u32,
    pub kept_original: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePlan {
    /// Write the optimized bytes (via a temp file).
    WriteOptimized,
    /// Same path, and the new bytes are not smaller: leave the file untouched.
    KeepExisting,
    /// Different path, same container: copy the original bytes.
    CopyOriginal,
    /// Different container that did not get smaller: do not write it.
    SkipConverted,
}

/// Decide what to do when "结果更大时保留原图" is on.
pub fn plan_write(
    original_len: u64,
    optimized_len: u64,
    same_path: bool,
    same_format: bool,
    keep_if_bigger: bool,
) -> WritePlan {
    if keep_if_bigger && optimized_len >= original_len {
        if same_path {
            WritePlan::KeepExisting
        } else if same_format {
            WritePlan::CopyOriginal
        } else {
            WritePlan::SkipConverted
        }
    } else {
        WritePlan::WriteOptimized
    }
}

/// What actually happens to the bytes chosen by [`plan_write`].
pub fn bytes_to_commit<'a>(
    plan: WritePlan,
    original: &'a [u8],
    optimized: &'a [u8],
) -> Option<&'a [u8]> {
    match plan {
        WritePlan::WriteOptimized => Some(optimized),
        WritePlan::CopyOriginal => Some(original),
        WritePlan::KeepExisting | WritePlan::SkipConverted => None,
    }
}

#[derive(Debug, Clone)]
pub struct BatchItem {
    pub id: u64,
    pub path: PathBuf,
}

#[derive(Debug)]
pub enum JobEvent {
    Progress { id: u64, progress: f32 },
    Finished { id: u64, outcome: OptimizeOutcome },
    Failed { id: u64, message: String },
    Cancelled { id: u64 },
}

pub fn run_batch(
    items: Vec<BatchItem>,
    options: OptimizeOptions,
    cancel: Arc<AtomicBool>,
    tx: Sender<JobEvent>,
) {
    // Resolve the whole batch before writing: a flattened custom directory or
    // format conversion can otherwise overwrite a sibling input or another result.
    let conflicts = batch_conflicts(&items, &options);
    let threads = options.threads.resolve().max(1);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let work = |item: &BatchItem| {
        if cancel.load(Ordering::Relaxed) {
            let _ = tx.send(JobEvent::Cancelled { id: item.id });
            return;
        }
        let id = item.id;
        if conflicts.contains(&id) {
            let _ = tx.send(JobEvent::Failed {
                id,
                message: current_locale()
                    .pick(
                        "与其他图片保存后的文件名重名，为防覆盖已跳过。请勾选「文件名加后缀」或更换保存文件夹",
                        "Another image in this batch would save to the same filename. Enable \"Add filename suffix\" or change the save folder",
                    )
                    .into(),
            });
            return;
        }
        let tx_progress = tx.clone();
        let result = optimize_file(&item.path, &options, &|progress| {
            let _ = tx_progress.send(JobEvent::Progress { id, progress });
        });
        match result {
            Ok(outcome) => {
                let _ = tx.send(JobEvent::Finished { id, outcome });
            }
            Err(err) => {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send(JobEvent::Cancelled { id });
                } else {
                    let _ = tx.send(JobEvent::Failed {
                        id,
                        message: err.to_string(),
                    });
                }
            }
        }
    };
    match pool {
        Ok(pool) => pool.install(|| items.par_iter().for_each(work)),
        Err(_) => items.iter().for_each(work),
    }
}

fn path_key(path: &Path) -> PathBuf {
    if let Ok(path) = fs::canonicalize(path) {
        return case_normalized(path);
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let parent = absolute.parent().map(path_key).unwrap_or_default();
    case_normalized(parent.join(absolute.file_name().unwrap_or_default()))
}

fn case_normalized(path: PathBuf) -> PathBuf {
    // Conservative on platforms whose default filesystem is case insensitive.
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        PathBuf::from(path.to_string_lossy().to_lowercase())
    } else {
        path
    }
}

fn batch_conflicts(items: &[BatchItem], options: &OptimizeOptions) -> HashSet<u64> {
    let sources: HashMap<_, _> = items
        .iter()
        .map(|item| (path_key(&item.path), item.id))
        .collect();
    let mut outputs: HashMap<PathBuf, Vec<u64>> = HashMap::new();
    let mut conflicts = HashSet::new();
    for item in items {
        let mut header = [0; 64];
        let format = fs::File::open(&item.path)
            .ok()
            .and_then(|mut file| file.read(&mut header).ok())
            .and_then(|len| sniff_format(&header[..len], &item.path));
        let Some(format) = format else { continue };
        let Ok(dest) = output_path(
            &item.path,
            options,
            resolve_format(format, options.output_format),
        ) else {
            continue;
        };
        let key = path_key(&dest);
        if sources.get(&key).is_some_and(|id| *id != item.id) {
            conflicts.insert(item.id);
        }
        outputs.entry(key).or_default().push(item.id);
    }
    for ids in outputs.values().filter(|ids| ids.len() > 1) {
        conflicts.extend(ids);
    }
    conflicts
}

pub fn optimize_file(
    input: &Path,
    options: &OptimizeOptions,
    progress: &dyn Fn(f32),
) -> Result<OptimizeOutcome, Error> {
    progress(0.06);
    let original = fs::read(input)?;
    let original_size = original.len() as u64;
    let sniffed = sniff_format(&original, input).ok_or(Error::UnsupportedFormat)?;
    let concrete = resolve_format(sniffed, options.output_format);
    let dimensions = image::ImageReader::new(Cursor::new(&original))
        .with_guessed_format()?
        .into_dimensions();
    let (width, height) = if sniffed == ImageFormat::Avif {
        dimensions.unwrap_or((0, 0))
    } else {
        dimensions?
    };
    progress(0.18);

    let produced = produce_bytes(
        &original, sniffed, concrete, options, width, height, progress,
    )?;
    let dest = output_path(input, options, concrete)?;
    let same_path = paths_equal(input, &dest);
    let same_format = sniffed == concrete;
    let plan = plan_write(
        original_size,
        produced.bytes.len() as u64,
        same_path,
        same_format,
        options.keep_original_if_bigger,
    );
    progress(0.9);

    let kept_original = !matches!(plan, WritePlan::WriteOptimized);
    let written = bytes_to_commit(plan, &original, &produced.bytes);
    let new_size = match written {
        Some(bytes) => {
            let mtime = if options.preserve_timestamps {
                fs::metadata(input)
                    .ok()
                    .map(|meta| filetime::FileTime::from_last_modification_time(&meta))
            } else {
                None
            };
            let perms = fs::metadata(input).ok().map(|meta| meta.permissions());
            atomic_write(&dest, bytes)?;
            if let Some(mtime) = mtime {
                let _ = filetime::set_file_mtime(&dest, mtime);
            }
            if let Some(perms) = perms {
                let _ = fs::set_permissions(&dest, perms);
            }
            bytes.len() as u64
        }
        None => original_size,
    };

    progress(1.0);
    let output = if matches!(plan, WritePlan::SkipConverted | WritePlan::KeepExisting) {
        input.to_path_buf()
    } else {
        dest
    };
    Ok(OptimizeOutcome {
        output,
        original_size,
        new_size,
        width: if kept_original { width } else { produced.width },
        height: if kept_original {
            height
        } else {
            produced.height
        },
        kept_original,
    })
}

struct Produced {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
}

fn produce_bytes(
    original: &[u8],
    sniffed: ImageFormat,
    concrete: ImageFormat,
    options: &OptimizeOptions,
    width: u32,
    height: u32,
    progress: &dyn Fn(f32),
) -> Result<Produced, Error> {
    let resize = options.resize_width != 0 || options.resize_height != 0;
    let png_in_place = sniffed == ImageFormat::Png && concrete == ImageFormat::Png && !resize;
    if png_in_place {
        progress(0.45);
        let bytes = optimize_png_bytes(original, options)?;
        progress(0.8);
        return Ok(Produced {
            bytes,
            width,
            height,
        });
    }

    let copy_only = sniffed == concrete && !resize && options.strip == StripMode::None;
    if copy_only {
        if sniffed != ImageFormat::Avif {
            // A valid extension/header alone does not prove the image is intact.
            image::load_from_memory(original)?;
        }
        progress(0.8);
        return Ok(Produced {
            bytes: original.to_vec(),
            width,
            height,
        });
    }

    if sniffed == ImageFormat::Avif && concrete != sniffed {
        // AVIF input is not decoded in this build (that needs libdav1d).
        return Err(Error::Message(
            current_locale()
                .pick(
                    "暂不支持将 AVIF 图片转换为其他格式（支持将其他图片导出为 AVIF）。如需原样复制，请将输出格式设为「保持原格式」。",
                    "Converting existing AVIF images to other formats is not supported yet (exporting other images to AVIF works). Choose \"Keep Original\" format to copy as-is.",
                )
                .into(),
        ));
    }
    if concrete == ImageFormat::Avif && sniffed == ImageFormat::Avif && resize {
        return Err(Error::Message(
            current_locale()
                .pick(
                    "暂不支持对 AVIF 图片修改尺寸，请将宽高设为 0 以保持原尺寸。",
                    "Resizing existing AVIF images is not supported yet. Set width and height to 0 to keep original size.",
                )
                .into(),
        ));
    }

    progress(0.32);
    let image = image::load_from_memory(original).map_err(|err| {
        if sniffed == ImageFormat::Avif {
            Error::Message(
                current_locale()
                    .pick(
                        "暂不支持直接修改 AVIF 图片（但支持将其他图片导出为 AVIF）。",
                        "Editing existing AVIF images is not supported yet (exporting other formats to AVIF is supported).",
                    )
                    .into(),
            )
        } else {
            Error::Image(err)
        }
    })?;
    let rgba_image = image.to_rgba8();
    let (src_w, src_h) = rgba_image.dimensions();
    let (dst_w, dst_h) = target_size(src_w, src_h, options.resize_width, options.resize_height);
    validate_output_size(dst_w, dst_h)?;
    let rgba = if (dst_w, dst_h) == (src_w, src_h) {
        rgba_image.into_raw()
    } else {
        progress(0.42);
        resize_rgba(&rgba_image.into_raw(), src_w, src_h, dst_w, dst_h)?.2
    };
    progress(0.55);
    let bytes = encode_format(&rgba, dst_w, dst_h, concrete, options)?;
    progress(0.8);
    Ok(Produced {
        bytes,
        width: dst_w,
        height: dst_h,
    })
}

fn encode_format(
    rgba: &[u8],
    width: u32,
    height: u32,
    format: ImageFormat,
    options: &OptimizeOptions,
) -> Result<Vec<u8>, Error> {
    match format {
        ImageFormat::Png => {
            let encoded = encode_png_rgba(width, height, rgba)?;
            optimize_png_bytes(&encoded, options)
        }
        ImageFormat::Jpeg => {
            encode_jpeg(rgba, width, height, jpeg_quality(options.compression_level))
        }
        ImageFormat::Webp => {
            encode_webp(rgba, width, height, webp_quality(options.compression_level))
        }
        ImageFormat::Avif => encode_avif(rgba, width, height, options.compression_level),
        ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Tiff => {
            let label = format.label();
            Err(Error::Message(match current_locale() {
                Locale::ZhCn => {
                    format!("不支持将图片重新保存为 {label} 格式，请在「输出格式」中选择 PNG、WebP、AVIF 或 JPEG。")
                }
                Locale::En => format!(
                    "Saving as {label} is not supported. Choose PNG, WebP, AVIF, or JPEG in Output Format."
                ),
            }))
        }
    }
}

fn jpeg_quality(level: u8) -> u8 {
    match level.clamp(1, 6) {
        1 => 95,
        2 => 92,
        3 => 88,
        4 => 84,
        5 => 78,
        _ => 72,
    }
}

fn webp_quality(level: u8) -> f32 {
    match level.clamp(1, 6) {
        1 => 92.0,
        2 => 88.0,
        3 => 82.0,
        4 => 76.0,
        5 => 70.0,
        _ => 62.0,
    }
}

fn encode_jpeg(rgba: &[u8], width: u32, height: u32, quality: u8) -> Result<Vec<u8>, Error> {
    let rgb = flatten_on_white(rgba);
    let mut buf = Vec::new();
    JpegEncoder::new_with_quality(&mut buf, quality).write_image(
        &rgb,
        width,
        height,
        ExtendedColorType::Rgb8,
    )?;
    Ok(buf)
}

fn encode_webp(rgba: &[u8], width: u32, height: u32, quality: f32) -> Result<Vec<u8>, Error> {
    if rgba.len() < (width as usize) * (height as usize) * 4 {
        return Err(Error::Message(
            current_locale()
                .pick(
                    "WebP 像素缓冲长度不正确",
                    "Invalid WebP pixel buffer length",
                )
                .into(),
        ));
    }
    let encoder = webp::Encoder::from_rgba(rgba, width, height);
    let memory = encoder.encode(quality);
    Ok(memory.to_vec())
}

fn encode_avif(rgba: &[u8], width: u32, height: u32, level: u8) -> Result<Vec<u8>, Error> {
    let (speed, quality) = match level.clamp(1, 6) {
        1 => (8, 80),
        2 => (7, 74),
        3 => (6, 68),
        4 => (5, 60),
        5 => (4, 52),
        _ => (4, 42),
    };
    let mut cursor = Cursor::new(Vec::new());
    AvifEncoder::new_with_speed_quality(&mut cursor, speed, quality)
        .with_num_threads(Some(2))
        .write_image(rgba, width, height, ExtendedColorType::Rgba8)?;
    Ok(cursor.into_inner())
}

fn flatten_on_white(rgba: &[u8]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
    for px in rgba.as_chunks::<4>().0 {
        let a = u16::from(px[3]);
        let inv = 255 - a;
        for channel in px.iter().take(3) {
            let mixed = (u16::from(*channel) * a + 255 * inv) / 255;
            rgb.push(mixed as u8);
        }
    }
    rgb
}

pub fn optimize_png_bytes(data: &[u8], options: &OptimizeOptions) -> Result<Vec<u8>, Error> {
    let mut oxipng_opts = oxipng::Options::from_preset(options.compression_level.clamp(1, 6));
    oxipng_opts.optimize_alpha = options.optimize_alpha;
    oxipng_opts.fix_errors = true;
    // Always return the candidate bytes. `keep_original_if_bigger` decides later.
    oxipng_opts.force = true;
    oxipng_opts.strip = match options.strip {
        StripMode::None => oxipng::StripChunks::None,
        StripMode::Safe => oxipng::StripChunks::Safe,
        StripMode::All => oxipng::StripChunks::All,
    };
    oxipng_opts.interlace = Some(matches!(options.interlace, InterlaceMode::Adam7));
    if options.zopfli {
        oxipng_opts.deflater = oxipng::Deflater::Zopfli(oxipng::ZopfliOptions::default());
    }
    Ok(oxipng::optimize_from_memory(data, &oxipng_opts)?)
}

fn validate_output_size(width: u32, height: u32) -> Result<(), Error> {
    if width == 0
        || height == 0
        || width > 32768
        || height > 32768
        || u64::from(width) * u64::from(height) > 100_000_000
    {
        return Err(Error::Message(
            current_locale()
                .pick(
                    "设置的尺寸太大了（单边最大 32,768 像素，总像素不超过 1 亿）",
                    "Target dimensions are too large (max 32,768 px per side, 100M pixels total)",
                )
                .into(),
        ));
    }
    Ok(())
}

fn resize_rgba(
    src: &[u8],
    width: u32,
    height: u32,
    target_w: u32,
    target_h: u32,
) -> Result<(u32, u32, Vec<u8>), Error> {
    let locale = current_locale();
    let src_image =
        Image::from_vec_u8(width, height, src.to_vec(), PixelType::U8x4).map_err(|err| {
            Error::Message(match locale {
                Locale::ZhCn => format!("无法读取像素: {err:?}"),
                Locale::En => format!("Failed to read pixels: {err:?}"),
            })
        })?;
    let mut dst_image = Image::new(target_w, target_h, PixelType::U8x4);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_image, &mut dst_image, None)
        .map_err(|err| {
            Error::Message(match locale {
                Locale::ZhCn => format!("缩放失败: {err:?}"),
                Locale::En => format!("Resize failed: {err:?}"),
            })
        })?;
    let bytes = dst_image.buffer().to_vec();
    Ok((target_w, target_h, bytes))
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Write `bytes` to `dest` by creating a sibling temp file and renaming it.
/// On POSIX the rename replaces `dest` atomically. The previous file is only
/// removed after the new one is in place.
pub fn atomic_write(dest: &Path, bytes: &[u8]) -> Result<(), Error> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut tmp = tempfile::Builder::new()
        .prefix(".ghostie-tmp-")
        .tempfile_in(parent)?;
    tmp.write_all(bytes)?;
    tmp.as_file().sync_all()?;
    persist_temp(tmp, dest)
}

/// Windows replaces `dest` with `MoveFileExW`, which fails with
/// `PermissionDenied` while another writer (or antivirus / indexer) still
/// holds the destination. Retrying keeps the replace atomic; POSIX rename
/// replaces unconditionally, so it stays on the single-attempt path.
fn persist_temp(tmp: tempfile::NamedTempFile, dest: &Path) -> Result<(), Error> {
    #[cfg(windows)]
    {
        use std::io::ErrorKind;
        use std::time::Duration;

        let mut tmp = tmp;
        for attempt in 0..20 {
            match tmp.persist(dest) {
                Ok(_) => return Ok(()),
                Err(err) if err.error.kind() == ErrorKind::PermissionDenied && attempt < 19 => {
                    tmp = err.file;
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(err) => return Err(Error::Io(err.error)),
            }
        }
        unreachable!("persist retries either succeed or return the error")
    }
    #[cfg(not(windows))]
    {
        tmp.persist(dest).map_err(|err| Error::Io(err.error))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::StripMode;
    use image::{ExtendedColorType, ImageEncoder};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn scratch_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ghostie-{name}-{nanos}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_png() -> Vec<u8> {
        let w = 64u32;
        let h = 48u32;
        let mut rgba = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                rgba[i] = (x * 3) as u8;
                rgba[i + 1] = (y * 4) as u8;
                rgba[i + 2] = 160;
                rgba[i + 3] = 255;
            }
        }
        let mut buf = Vec::new();
        PngEncoder::new(&mut buf)
            .write_image(&rgba, w, h, ExtendedColorType::Rgba8)
            .unwrap();
        insert_text_chunk(&mut buf, &"A".repeat(24_000));
        buf
    }

    fn insert_text_chunk(png: &mut Vec<u8>, text: &str) {
        let pos = png
            .windows(4)
            .position(|w| w == b"IEND")
            .expect("png has IEND");
        let insert_at = pos - 4;
        let mut data = b"Comment\0".to_vec();
        data.extend(text.as_bytes());
        let mut chunk = Vec::new();
        chunk.extend_from_slice(&(data.len() as u32).to_be_bytes());
        chunk.extend_from_slice(b"tEXt");
        chunk.extend_from_slice(&data);
        let crc = crc32(&chunk[4..]);
        chunk.extend_from_slice(&crc.to_be_bytes());
        png.splice(insert_at..insert_at, chunk);
    }

    fn crc32(data: &[u8]) -> u32 {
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

    #[test]
    fn png_optimization_shrinks_a_sample() {
        let original = sample_png();
        let options = OptimizeOptions {
            compression_level: 2,
            strip: StripMode::All,
            zopfli: false,
            ..OptimizeOptions::default()
        };
        let optimized = optimize_png_bytes(&original, &options).unwrap();
        assert!(
            optimized.len() < original.len(),
            "optimized {} vs original {}",
            optimized.len(),
            original.len()
        );
        let (w, h) = image::ImageReader::new(Cursor::new(optimized.as_slice()))
            .with_guessed_format()
            .unwrap()
            .into_dimensions()
            .unwrap();
        assert_eq!((w, h), (64, 48));
    }

    #[test]
    fn keep_original_if_bigger_leaves_the_file_untouched() {
        let dir = scratch_dir("keep");
        let input = dir.join("a.png");
        fs::write(&input, b"ORIGINAL").unwrap();
        let plan = plan_write(8, 20, true, true, true);
        assert_eq!(plan, WritePlan::KeepExisting);
        assert!(bytes_to_commit(plan, b"ORIGINAL", b"ORIGINAL-PLUS-EXTRA").is_none());
        // The commit path used by optimize_file: no bytes means no write.
        assert_eq!(fs::read(&input).unwrap(), b"ORIGINAL");

        let smaller = plan_write(8, 4, true, true, true);
        assert_eq!(smaller, WritePlan::WriteOptimized);
        let bytes = bytes_to_commit(smaller, b"ORIGINAL", b"TINY").unwrap();
        atomic_write(&input, bytes).unwrap();
        assert_eq!(fs::read(&input).unwrap(), b"TINY");

        // A later, larger candidate must not clobber the file we just wrote.
        let again = plan_write(4, 9, true, true, true);
        assert!(bytes_to_commit(again, b"TINY", b"MUCH-LARGER").is_none());
        assert_eq!(fs::read(&input).unwrap(), b"TINY");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_directory_copies_original_when_result_is_bigger() {
        let plan = plan_write(100, 150, false, true, true);
        assert_eq!(plan, WritePlan::CopyOriginal);
        assert_eq!(
            bytes_to_commit(plan, b"original-bytes", b"bigger-optimized"),
            Some(&b"original-bytes"[..])
        );
        let converted = plan_write(100, 150, false, false, true);
        assert_eq!(converted, WritePlan::SkipConverted);
        assert!(bytes_to_commit(converted, b"abc", b"defg").is_none());
    }

    #[test]
    fn optimize_file_shrinks_on_disk_without_truncating_on_success() {
        let dir = scratch_dir("file");
        let input = dir.join("sample.png");
        let original = sample_png();
        fs::write(&input, &original).unwrap();
        let options = OptimizeOptions {
            strip: StripMode::All,
            keep_original_if_bigger: true,
            zopfli: false,
            add_suffix: false,
            ..OptimizeOptions::default()
        };
        let outcome = optimize_file(&input, &options, &|_| {}).unwrap();
        let written = fs::read(&input).unwrap();
        assert!(outcome.new_size < outcome.original_size);
        assert_eq!(written.len() as u64, outcome.new_size);
        assert!(written.starts_with(b"\x89PNG"));
        assert_ne!(written, original);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn atomic_write_replaces_and_cleans_the_temp_file() {
        let dir = scratch_dir("atomic");
        let dest = dir.join("out.bin");
        fs::write(&dest, b"old").unwrap();
        atomic_write(&dest, b"new-bytes").unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"new-bytes");
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("ghostie"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn resize_then_png_round_trip() {
        let dir = scratch_dir("resize");
        let input = dir.join("big.png");
        fs::write(&input, sample_png()).unwrap();
        let options = OptimizeOptions {
            resize_width: 32,
            resize_height: 0,
            strip: StripMode::All,
            add_suffix: true,
            ..OptimizeOptions::default()
        };
        let outcome = optimize_file(&input, &options, &|_| {}).unwrap();
        assert_eq!(outcome.width, 32);
        assert_eq!(outcome.height, 24);
        assert_eq!(outcome.output, dir.join("big-min.png"));
        assert!(outcome.output.exists());
        assert!(fs::read(&input).unwrap().starts_with(b"\x89PNG"));
        let _ = fs::remove_dir_all(&dir);
    }
}
