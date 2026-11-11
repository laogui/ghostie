//! Decode, resize, encode, and lossless PNG / JPEG optimization.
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
use image::metadata::Orientation;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, Limits};
use rayon::prelude::*;

use crate::paths::{output_path, resolve_format};
use crate::{current_locale, Error, InterlaceMode, Locale, OptimizeOptions, StripMode};

/// Largest image (input or output) the pipeline will decode or allocate.
pub const MAX_PIXELS: u64 = 100_000_000;
/// Largest single edge the pipeline will decode or allocate.
pub const MAX_EDGE: u32 = 32_768;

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
    if bytes.len() > 12 && &bytes[4..8] == b"ftyp" && is_avif_ftyp(bytes) {
        return Some(ImageFormat::Avif);
    }
    let _ = path;
    None
}

/// `mif1` / `msf1` are generic HEIF brands that HEIC photos use too, so an
/// AVIF file must name `avif` / `avis` as its major or a compatible brand.
fn is_avif_ftyp(bytes: &[u8]) -> bool {
    let size = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
    let end = size.clamp(16, bytes.len());
    let major = &bytes[8..12];
    if matches!(major, b"avif" | b"avis") {
        return true;
    }
    // Skip major brand (4) and minor version (4); compatible brands follow.
    bytes
        .get(16..end)
        .unwrap_or_default()
        .as_chunks::<4>()
        .0
        .iter()
        .any(|brand| matches!(brand, b"avif" | b"avis"))
}

/// Whether the file holds more than one frame (animated GIF, animated WebP, APNG).
pub fn is_animated(bytes: &[u8], format: ImageFormat) -> bool {
    match format {
        ImageFormat::Gif => gif_frame_count(bytes) > 1,
        ImageFormat::Webp => {
            // VP8X chunk directly after the RIFF header, flags byte bit 1 = animation.
            bytes.len() > 20 && &bytes[12..16] == b"VP8X" && bytes[20] & 0x02 != 0
        }
        ImageFormat::Png => png_has_chunk_before_idat(bytes, b"acTL"),
        _ => false,
    }
}

fn png_has_chunk_before_idat(bytes: &[u8], name: &[u8; 4]) -> bool {
    let mut pos = 8;
    while pos + 8 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        if kind == name {
            return true;
        }
        if kind == b"IDAT" {
            return false;
        }
        pos = pos.saturating_add(12).saturating_add(len);
    }
    false
}

/// Count GIF image descriptors without decoding pixel data. Stops at 2.
fn gif_frame_count(bytes: &[u8]) -> usize {
    fn skip_sub_blocks(bytes: &[u8], mut pos: usize) -> Option<usize> {
        loop {
            let len = *bytes.get(pos)? as usize;
            pos += 1;
            if len == 0 {
                return Some(pos);
            }
            pos += len;
        }
    }
    if bytes.len() < 13 {
        return 0;
    }
    let mut pos = 13;
    let flags = bytes[10];
    if flags & 0x80 != 0 {
        pos += 3 * (1 << ((flags & 0x07) + 1));
    }
    let mut frames = 0;
    while let Some(&block) = bytes.get(pos) {
        match block {
            0x2C => {
                frames += 1;
                if frames > 1 {
                    return frames;
                }
                let Some(local) = bytes.get(pos + 9) else {
                    return frames;
                };
                pos += 10;
                if local & 0x80 != 0 {
                    pos += 3 * (1 << ((local & 0x07) + 1));
                }
                pos += 1; // LZW minimum code size
                match skip_sub_blocks(bytes, pos) {
                    Some(next) => pos = next,
                    None => return frames,
                }
            }
            0x21 => match skip_sub_blocks(bytes, pos + 2) {
                Some(next) => pos = next,
                None => return frames,
            },
            _ => return frames,
        }
    }
    frames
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
    let small_enough = dims.is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= 40_000_000);
    let thumbnail_png = if file_size > 0 && file_size <= 80 * 1024 * 1024 && small_enough {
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
    let bytes = fs::read(path)?;
    let image = decode_oriented(&bytes)?.image;
    let thumb = image.thumbnail(max_edge.max(1), max_edge.max(1)).to_rgba8();
    let (w, h) = thumb.dimensions();
    encode_png_rgba(w, h, thumb.as_raw())
}

pub fn encode_png_rgba(width: u32, height: u32, rgba: &[u8]) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    PngEncoder::new(&mut buf).write_image(rgba, width, height, ExtendedColorType::Rgba8)?;
    Ok(buf)
}

/// What actually happened to one file, for the result label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutcomeAction {
    /// Same format, optimized bytes written (PNG via oxipng, JPEG metadata
    /// strip, or a same-format lossy re-encode the user asked for).
    Optimized,
    /// Written in another format.
    Converted,
    /// Same format, resized and re-encoded.
    Resized,
    /// Nothing to optimize for this format: the original bytes were copied.
    Copied,
    /// Pure optimization did not shrink an in-place file: it was left untouched.
    NotSmallerUntouched,
    /// Pure optimization did not shrink: the original bytes were saved to the target.
    NotSmallerCopied,
}

impl OutcomeAction {
    /// True when the output holds the original bytes (copied or untouched).
    pub const fn kept_original(self) -> bool {
        matches!(
            self,
            Self::Copied | Self::NotSmallerUntouched | Self::NotSmallerCopied
        )
    }

    /// True when bytes were actively optimized, converted, or resized.
    pub const fn shrunk_or_transformed(self) -> bool {
        matches!(self, Self::Optimized | Self::Converted | Self::Resized)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizeOutcome {
    pub output: PathBuf,
    pub original_size: u64,
    pub new_size: u64,
    pub width: u32,
    pub height: u32,
    /// True when the output holds the original bytes (copied or untouched).
    pub kept_original: bool,
    pub action: OutcomeAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WritePlan {
    /// Write the produced bytes (via a temp file).
    WriteOptimized,
    /// Same path, and the new bytes are not smaller: leave the file untouched.
    KeepExisting,
    /// Different path, and the new bytes are not smaller: copy the original bytes.
    CopyOriginal,
}

/// Decide what to do with the produced bytes.
///
/// The "结果更大时保留原图" fallback applies to optional optimization, including
/// a same-format quality re-encode. A requested resize or format change is
/// written even when it ends up larger.
pub fn plan_write(
    original_len: u64,
    produced_len: u64,
    same_path: bool,
    transformed: bool,
    keep_if_bigger: bool,
) -> WritePlan {
    if !transformed && keep_if_bigger && produced_len >= original_len {
        if same_path {
            WritePlan::KeepExisting
        } else {
            WritePlan::CopyOriginal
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
        WritePlan::KeepExisting => None,
    }
}

#[derive(Debug, Clone)]
pub struct BatchItem {
    pub id: u64,
    pub path: PathBuf,
    /// A target this item may replace even when replacing existing files is
    /// off: the output it produced in an earlier run of this session.
    pub replace_ok: Option<PathBuf>,
}

impl BatchItem {
    pub fn new(id: u64, path: PathBuf) -> Self {
        Self {
            id,
            path,
            replace_ok: None,
        }
    }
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
    // Large AVIF encodes already use their own threads; avoid N×2 oversubscription.
    let mut options = options;
    options.avif_threads = if threads > 1 && items.len() > 1 { 1 } else { 2 };
    let options = options;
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
                        "批处理中存在输出文件名冲突，为防互相覆盖已跳过。请启用「添加文件名后缀」或更换输出目录",
                        "Output filename collides with another file in this batch and was skipped. Enable \"Add filename suffix\" or choose a different output folder",
                    )
                    .into(),
            });
            return;
        }
        let tx_progress = tx.clone();
        let result = optimize_file_with(
            &item.path,
            &options,
            item.replace_ok.as_deref(),
            &|progress| {
                let _ = tx_progress.send(JobEvent::Progress { id, progress });
            },
        );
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

/// True when `input`'s resolved destination path under `options` is `input` itself.
pub fn input_overwrites_source(input: &Path, options: &OptimizeOptions) -> bool {
    let mut header = [0; 64];
    let format = fs::File::open(input)
        .ok()
        .and_then(|mut file| file.read(&mut header).ok())
        .and_then(|len| sniff_format(&header[..len], input))
        .or_else(|| ImageFormat::from_path(input));
    let Some(format) = format else {
        return false;
    };
    let Ok(dest) = output_path(
        input,
        options,
        resolve_format(format, options.output_format),
    ) else {
        return false;
    };
    paths_equal(input, &dest) || path_key(input) == path_key(&dest)
}

/// True when any item in `items` will write back over its own source file.
pub fn batch_overwrites_originals(items: &[BatchItem], options: &OptimizeOptions) -> bool {
    items
        .iter()
        .any(|item| input_overwrites_source(&item.path, options))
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
    optimize_file_with(input, options, None, progress)
}

/// [`optimize_file`], additionally allowed to replace `replace_ok` when it is
/// the target (the output of an earlier run of the same row).
pub fn optimize_file_with(
    input: &Path,
    options: &OptimizeOptions,
    replace_ok: Option<&Path>,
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

    let dest = output_path(input, options, concrete)?;
    let same_path = paths_equal(input, &dest);
    let may_replace = same_path
        || options.replace_existing
        || replace_ok.is_some_and(|allowed| paths_equal(allowed, &dest));
    if !may_replace && dest.exists() {
        return Err(Error::TargetExists(dest));
    }
    progress(0.18);

    let produced = produce_bytes(
        &original, sniffed, concrete, options, width, height, progress,
    )?;
    let plan = plan_write(
        original_size,
        produced.bytes.len() as u64,
        same_path,
        produced.transformed,
        options.keep_original_if_bigger,
    );
    progress(0.9);

    let identical = produced.action == OutcomeAction::Copied;
    let written = if identical && same_path {
        // Byte-identical copy onto itself: nothing to write.
        None
    } else {
        bytes_to_commit(plan, &original, &produced.bytes)
    };
    let new_size = match written {
        Some(bytes) => {
            let meta = fs::metadata(input).ok();
            let mtime = meta
                .as_ref()
                .filter(|_| options.preserve_timestamps)
                .map(filetime::FileTime::from_last_modification_time);
            let perms = meta.map(|meta| meta.permissions());
            atomic_write_mode(&dest, bytes, may_replace)?;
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
    let action = match plan {
        WritePlan::WriteOptimized => produced.action,
        WritePlan::KeepExisting => OutcomeAction::NotSmallerUntouched,
        WritePlan::CopyOriginal if identical => OutcomeAction::Copied,
        WritePlan::CopyOriginal => OutcomeAction::NotSmallerCopied,
    };
    let kept_original = action.kept_original();
    Ok(OptimizeOutcome {
        output: dest,
        original_size,
        new_size,
        width: if kept_original { width } else { produced.width },
        height: if kept_original {
            height
        } else {
            produced.height
        },
        kept_original,
        action,
    })
}

struct Produced {
    bytes: Vec<u8>,
    width: u32,
    height: u32,
    /// A resize or format change happened: the result is what the user asked
    /// for, not an optional optimization.
    transformed: bool,
    action: OutcomeAction,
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
    let converting = sniffed != concrete;
    let resize_target = planned_resize(width, height, options);
    let resizing = resize_target.is_some();

    // An explicit JPEG or WebP choice re-encodes at that format's quality even
    // when the source is already that format. AVIF input is not decoded here,
    // so an explicit AVIF output of an AVIF file is copied unless it is also
    // resized. `OutputFormat::Original` stays lossless or a copy. The re-encode
    // is optional: `plan_write` may still keep the original when it does not shrink.
    let explicit_lossy = options.output_format != crate::OutputFormat::Original
        && matches!(concrete, ImageFormat::Jpeg | ImageFormat::Webp)
        && sniffed == concrete;

    if !converting && !resizing && !explicit_lossy {
        return match sniffed {
            ImageFormat::Png => {
                progress(0.45);
                let bytes = optimize_png_bytes(original, options)?;
                progress(0.8);
                Ok(Produced {
                    bytes,
                    width,
                    height,
                    transformed: false,
                    action: OutcomeAction::Optimized,
                })
            }
            ImageFormat::Jpeg if options.strip != StripMode::None => {
                // A header that parses is not proof the scan data is intact.
                image::load_from_memory(original)?;
                progress(0.6);
                let bytes = strip_jpeg_metadata(original, options.strip)?;
                progress(0.8);
                Ok(Produced {
                    bytes,
                    width,
                    height,
                    transformed: false,
                    action: OutcomeAction::Optimized,
                })
            }
            _ => {
                // No lossless optimizer for this format, and the user did not
                // ask for a lossy re-encode: copy rather than losing quality.
                if sniffed != ImageFormat::Avif {
                    image::load_from_memory(original)?;
                }
                progress(0.8);
                Ok(Produced {
                    bytes: original.to_vec(),
                    width,
                    height,
                    transformed: false,
                    action: OutcomeAction::Copied,
                })
            }
        };
    }

    if is_animated(original, sniffed) {
        return Err(Error::Animated);
    }
    if sniffed == ImageFormat::Avif {
        // AVIF input is not decoded in this build (that needs libdav1d).
        return Err(Error::Message(
            current_locale()
                .pick(
                    "当前版本暂不支持解码 AVIF 原图进行缩放或转为其他格式（支持将其他格式导出为 AVIF）。不缩放时会原样复制。",
                    "Decoding AVIF inputs for resizing or converting to another format is not supported (exporting other formats to AVIF is supported). Without a resize, the file is copied as-is.",
                )
                .into(),
        ));
    }
    check_pixel_budget(width, height)?;

    progress(0.32);
    let decoded = decode_oriented(original)?;
    // Every strip mode keeps the ICC profile. Dropping it makes Display P3
    // photos from phones render gray, which is a color change, not cleanup.
    let icc = decoded.icc;
    let image = decoded.image;
    let (src_w, src_h) = (image.width(), image.height());
    // Orientation may swap the axes, so plan the resize on the rotated size.
    let target = planned_resize(src_w, src_h, options);
    let (dst_w, dst_h) = target.unwrap_or((src_w, src_h));
    validate_output_size(dst_w, dst_h)?;

    let high_bit_depth = concrete == ImageFormat::Png && image.color().bytes_per_pixel() > 4;
    let pixels = if high_bit_depth {
        let raw: Vec<u8> = image
            .into_rgba16()
            .into_raw()
            .into_iter()
            .flat_map(u16::to_ne_bytes)
            .collect();
        Pixels::Rgba16(raw)
    } else {
        Pixels::Rgba8(image.into_rgba8().into_raw())
    };
    let pixels = if (dst_w, dst_h) == (src_w, src_h) {
        pixels
    } else {
        progress(0.42);
        resize_pixels(pixels, src_w, src_h, dst_w, dst_h)?
    };
    progress(0.55);
    let bytes = encode_format(&pixels, dst_w, dst_h, concrete, options, icc)?;
    progress(0.8);
    let action = if converting {
        OutcomeAction::Converted
    } else if resizing {
        OutcomeAction::Resized
    } else {
        OutcomeAction::Optimized
    };
    Ok(Produced {
        bytes,
        width: dst_w,
        height: dst_h,
        // A same-format quality re-encode is optional, so a larger result can
        // still fall back to the original. A resize or format change cannot.
        transformed: converting || resizing,
        action,
    })
}

/// The size to resize to, or `None` when no resize applies. With
/// `shrink_only`, a target that would enlarge either edge is ignored.
pub fn planned_resize(width: u32, height: u32, options: &OptimizeOptions) -> Option<(u32, u32)> {
    let mode = options.resize_mode();
    if mode == crate::ResizeMode::KeepOriginal || width == 0 || height == 0 {
        return None;
    }
    let (w, h) = mode.target_size(width, height);
    if (w, h) == (width, height) {
        return None;
    }
    if options.shrink_only && (w > width || h > height) {
        return None;
    }
    Some((w, h))
}

fn check_pixel_budget(width: u32, height: u32) -> Result<(), Error> {
    if width > MAX_EDGE || height > MAX_EDGE || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err(Error::TooLarge);
    }
    Ok(())
}

struct Decoded {
    image: DynamicImage,
    icc: Option<Vec<u8>>,
}

/// Decode with allocation limits, read the ICC profile, and apply the EXIF
/// orientation so phone photos are not saved sideways.
fn decode_oriented(bytes: &[u8]) -> Result<Decoded, Error> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_PIXELS * 8);
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let icc = decoder.icc_profile().ok().flatten();
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(Decoded { image, icc })
}

enum Pixels {
    Rgba8(Vec<u8>),
    /// Native-endian 16-bit RGBA samples, as `image` encoders expect.
    Rgba16(Vec<u8>),
}

fn encode_format(
    pixels: &Pixels,
    width: u32,
    height: u32,
    format: ImageFormat,
    options: &OptimizeOptions,
    icc: Option<Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    let rgba8 = || match pixels {
        Pixels::Rgba8(data) => data.clone(),
        Pixels::Rgba16(data) => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| (u16::from_ne_bytes(*b) >> 8) as u8)
            .collect(),
    };
    match format {
        ImageFormat::Png => {
            let mut buf = Vec::new();
            let mut encoder = PngEncoder::new(&mut buf);
            if let Some(icc) = icc {
                let _ = encoder.set_icc_profile(icc);
            }
            match pixels {
                Pixels::Rgba8(data) => {
                    encoder.write_image(data, width, height, ExtendedColorType::Rgba8)?
                }
                Pixels::Rgba16(data) => {
                    encoder.write_image(data, width, height, ExtendedColorType::Rgba16)?
                }
            }
            optimize_png_bytes(&buf, options)
        }
        ImageFormat::Jpeg => encode_jpeg(&rgba8(), width, height, options.jpeg_quality, icc),
        ImageFormat::Webp => {
            let bytes = encode_webp(&rgba8(), width, height, f32::from(options.webp_quality))?;
            Ok(match icc {
                Some(icc) => embed_webp_icc(&bytes, &icc, width, height).unwrap_or(bytes),
                None => bytes,
            })
        }
        ImageFormat::Avif => encode_avif(
            &rgba8(),
            width,
            height,
            options.avif_quality,
            options.avif_threads,
        ),
        ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Tiff => {
            let label = format.label();
            Err(Error::Message(match current_locale() {
                Locale::ZhCn => {
                    format!("暂不支持重新编码为 {label} 格式，请在「输出格式」中选择 PNG、WebP、AVIF 或 JPEG。")
                }
                Locale::En => format!(
                    "Re-encoding to {label} is not supported. Choose PNG, WebP, AVIF, or JPEG in Output Format."
                ),
            }))
        }
    }
}

/// Quality the old single "compression level" implied, used to migrate
/// configs written before quality had its own fields.
pub fn legacy_jpeg_quality(level: u8) -> u8 {
    match level.clamp(1, 6) {
        1 => 95,
        2 => 92,
        3 => 88,
        4 => 84,
        5 => 78,
        _ => 72,
    }
}

pub fn legacy_webp_quality(level: u8) -> u8 {
    match level.clamp(1, 6) {
        1 => 92,
        2 => 88,
        3 => 82,
        4 => 76,
        5 => 70,
        _ => 62,
    }
}

pub fn legacy_avif_quality(level: u8) -> u8 {
    match level.clamp(1, 6) {
        1 => 80,
        2 => 74,
        3 => 68,
        4 => 60,
        5 => 52,
        _ => 42,
    }
}

fn encode_jpeg(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    icc: Option<Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    let rgb = flatten_on_white(rgba);
    let mut buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    if let Some(icc) = icc {
        let _ = encoder.set_icc_profile(icc);
    }
    encoder.write_image(&rgb, width, height, ExtendedColorType::Rgb8)?;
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
    let memory = encoder.encode(quality.clamp(1.0, 100.0));
    Ok(memory.to_vec())
}

/// Add an ICCP chunk to a WebP file, converting a simple (`VP8 ` / `VP8L`)
/// file to the extended `VP8X` layout when needed. Returns `None` when the
/// container is not one this function understands.
pub fn embed_webp_icc(webp: &[u8], icc: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if webp.len() < 20 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return None;
    }
    let body = &webp[12..];
    let chunk = |name: &[u8; 4], data: &[u8]| {
        let mut out = Vec::with_capacity(data.len() + 9);
        out.extend_from_slice(name);
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        out
    };
    let mut payload = Vec::new();
    match &body[0..4] {
        b"VP8X" => {
            let mut vp8x = body.to_vec();
            vp8x[8] |= 0x20; // ICC flag
            payload.extend_from_slice(&vp8x[..18]);
            payload.extend(chunk(b"ICCP", icc));
            payload.extend_from_slice(&vp8x[18..]);
        }
        kind @ (b"VP8 " | b"VP8L") => {
            let alpha = kind == b"VP8L" && body.len() > 12 && body[12] & 0x10 != 0;
            let mut header = vec![0u8; 10];
            header[0] = 0x20 | if alpha { 0x10 } else { 0 };
            let w = width.checked_sub(1)?;
            let h = height.checked_sub(1)?;
            header[4..7].copy_from_slice(&w.to_le_bytes()[..3]);
            header[7..10].copy_from_slice(&h.to_le_bytes()[..3]);
            payload.extend(chunk(b"VP8X", &header));
            payload.extend(chunk(b"ICCP", icc));
            payload.extend_from_slice(body);
        }
        _ => return None,
    }
    let mut out = Vec::with_capacity(payload.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&((payload.len() + 4) as u32).to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend(payload);
    Some(out)
}

fn encode_avif(
    rgba: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    threads: usize,
) -> Result<Vec<u8>, Error> {
    let mut cursor = Cursor::new(Vec::new());
    AvifEncoder::new_with_speed_quality(&mut cursor, 6, quality.clamp(1, 100))
        .with_num_threads(Some(threads.max(1)))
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

/// Remove JPEG metadata segments without touching the compressed scan data.
///
/// Kept: JFIF (APP0), Adobe (APP14, it changes how colors decode), and the
/// ICC profile. EXIF is dropped, except that a minimal EXIF block carrying
/// the orientation is written back so photos do not turn sideways.
pub fn strip_jpeg_metadata(bytes: &[u8], strip: StripMode) -> Result<Vec<u8>, Error> {
    let corrupt = || {
        Error::Message(
            current_locale()
                .pick("JPEG 文件结构损坏", "The JPEG file structure is corrupted")
                .into(),
        )
    };
    if strip == StripMode::None {
        return Ok(bytes.to_vec());
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(corrupt());
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut orientation: Option<u8> = None;
    let mut kept: Vec<&[u8]> = Vec::new();
    let mut pos = 2;
    loop {
        // Fill bytes before a marker are allowed.
        while bytes.get(pos) == Some(&0xFF) && bytes.get(pos + 1) == Some(&0xFF) {
            pos += 1;
        }
        let (Some(&0xFF), Some(&marker)) = (bytes.get(pos), bytes.get(pos + 1)) else {
            return Err(corrupt());
        };
        if marker == 0xDA || marker == 0xD9 {
            // Start of scan (or an empty image): everything from here is image data.
            let insert_exif = orientation.filter(|o| *o > 1).map(minimal_exif_segment);
            for segment in kept {
                out.extend_from_slice(segment);
            }
            if let Some(exif) = insert_exif {
                out.extend(exif);
            }
            out.extend_from_slice(&bytes[pos..]);
            return Ok(out);
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            kept.push(&bytes[pos..pos + 2]);
            pos += 2;
            continue;
        }
        let len = bytes
            .get(pos + 2..pos + 4)
            .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
            .ok_or_else(corrupt)?;
        let end = pos + 2 + len;
        if len < 2 || end > bytes.len() {
            return Err(corrupt());
        }
        let segment = &bytes[pos..end];
        let data = &bytes[pos + 4..end];
        let keep = match marker {
            0xE0 => data.starts_with(b"JFIF\0"),
            0xE1 => {
                if let Some(tiff) = data.strip_prefix(b"Exif\0\0") {
                    if orientation.is_none() {
                        orientation = Orientation::from_exif_chunk(tiff).map(|o| o.to_exif());
                    }
                }
                false
            }
            0xE2 => data.starts_with(b"ICC_PROFILE\0"),
            0xEE => true,
            0xE3..=0xED | 0xEF | 0xFE => false,
            _ => true,
        };
        if keep {
            kept.push(segment);
        }
        pos = end;
    }
}

/// An APP1 segment holding a one-entry EXIF IFD: Orientation.
fn minimal_exif_segment(orientation: u8) -> Vec<u8> {
    let mut tiff = Vec::new();
    tiff.extend_from_slice(b"MM\0\x2A");
    tiff.extend_from_slice(&8u32.to_be_bytes()); // IFD0 offset
    tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
    tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_be_bytes()); // count
    tiff.extend_from_slice(&u16::from(orientation).to_be_bytes());
    tiff.extend_from_slice(&[0, 0]); // value padding
    tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    let mut data = b"Exif\0\0".to_vec();
    data.extend(tiff);
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
    segment.extend(data);
    segment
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
        // "All" still keeps the chunks that decide how colors are displayed.
        // oxipng's `All` drops iCCP, which turns Display P3 PNGs gray.
        StripMode::All => oxipng::StripChunks::Keep(oxipng::indexset! {
            *b"iCCP", *b"sRGB", *b"cICP", *b"gAMA", *b"cHRM",
        }),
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
        || width > MAX_EDGE
        || height > MAX_EDGE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(Error::Message(
            current_locale()
                .pick(
                    "目标尺寸超出处理上限（单边最大 32,768 px，总像素上限 1 亿）",
                    "Target dimensions exceed processing limits (max 32,768 px per edge, 100M pixels total)",
                )
                .into(),
        ));
    }
    Ok(())
}

fn resize_pixels(
    src: Pixels,
    width: u32,
    height: u32,
    target_w: u32,
    target_h: u32,
) -> Result<Pixels, Error> {
    let locale = current_locale();
    type Wrap = fn(Vec<u8>) -> Pixels;
    let (data, pixel_type, wrap): (Vec<u8>, PixelType, Wrap) = match src {
        Pixels::Rgba8(data) => (data, PixelType::U8x4, Pixels::Rgba8),
        Pixels::Rgba16(data) => (data, PixelType::U16x4, Pixels::Rgba16),
    };
    let src_image = Image::from_vec_u8(width, height, data, pixel_type).map_err(|err| {
        Error::Message(match locale {
            Locale::ZhCn => format!("无法读取像素: {err:?}"),
            Locale::En => format!("Failed to read pixels: {err:?}"),
        })
    })?;
    let mut dst_image = Image::new(target_w, target_h, pixel_type);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_image, &mut dst_image, None)
        .map_err(|err| {
            Error::Message(match locale {
                Locale::ZhCn => format!("缩放失败: {err:?}"),
                Locale::En => format!("Resize failed: {err:?}"),
            })
        })?;
    Ok(wrap(dst_image.into_vec()))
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
    atomic_write_mode(dest, bytes, true)
}

/// [`atomic_write`], refusing to replace an existing `dest` unless `replace`.
/// The no-replace check happens at rename time, so a file that appeared
/// after the job started is not clobbered either.
pub fn atomic_write_mode(dest: &Path, bytes: &[u8], replace: bool) -> Result<(), Error> {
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
    if replace {
        persist_temp(tmp, dest)
    } else {
        match tmp.persist_noclobber(dest) {
            Ok(_) => Ok(()),
            Err(err) if err.error.kind() == std::io::ErrorKind::AlreadyExists => {
                Err(Error::TargetExists(dest.to_path_buf()))
            }
            Err(err) => Err(Error::Io(err.error)),
        }
    }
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
        let plan = plan_write(8, 20, true, false, true);
        assert_eq!(plan, WritePlan::KeepExisting);
        assert!(bytes_to_commit(plan, b"ORIGINAL", b"ORIGINAL-PLUS-EXTRA").is_none());
        // The commit path used by optimize_file: no bytes means no write.
        assert_eq!(fs::read(&input).unwrap(), b"ORIGINAL");

        let smaller = plan_write(8, 4, true, false, true);
        assert_eq!(smaller, WritePlan::WriteOptimized);
        let bytes = bytes_to_commit(smaller, b"ORIGINAL", b"TINY").unwrap();
        atomic_write(&input, bytes).unwrap();
        assert_eq!(fs::read(&input).unwrap(), b"TINY");

        // A later, larger candidate must not clobber the file we just wrote.
        let again = plan_write(4, 9, true, false, true);
        assert!(bytes_to_commit(again, b"TINY", b"MUCH-LARGER").is_none());
        assert_eq!(fs::read(&input).unwrap(), b"TINY");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn different_directory_copies_original_when_result_is_bigger() {
        let plan = plan_write(100, 150, false, false, true);
        assert_eq!(plan, WritePlan::CopyOriginal);
        assert_eq!(
            bytes_to_commit(plan, b"original-bytes", b"bigger-optimized"),
            Some(&b"original-bytes"[..])
        );
        // A requested resize or conversion is written even when it grows.
        let converted = plan_write(100, 150, false, true, true);
        assert_eq!(converted, WritePlan::WriteOptimized);
        assert_eq!(
            bytes_to_commit(converted, b"abc", b"defg"),
            Some(&b"defg"[..])
        );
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
