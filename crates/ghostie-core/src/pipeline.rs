//! Decode, resize, encode, and lossless PNG / JPEG optimization.
//!
//! Bytes are fully read before anything is written. Output goes to a temp file
//! in the destination directory and is renamed into place, so a crash or a
//! failed encode cannot truncate the original.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use fast_image_resize::images::{Image, ImageRef};
use fast_image_resize::{PixelType, Resizer};
use image::codecs::avif::AvifEncoder;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, EncodableLayout, ExtendedColorType, ImageDecoder, ImageEncoder, Limits};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

use crate::paths::{output_path, resolve_format};
use crate::{Error, InterlaceMode, OptimizeOptions, StripMode};

/// Largest image (input or output) the pipeline will decode or allocate.
pub const MAX_PIXELS: u64 = 100_000_000;
/// Largest single edge the pipeline will decode or allocate.
pub const MAX_EDGE: u32 = 32_768;
/// Largest edge supported by the WebP bitstream (14-bit width/height).
pub const WEBP_MAX_DIMENSION: u32 = 16_383;
/// Largest input file size (512 MiB) read into memory.
pub const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
/// Approximate cap (~1.5 GiB) on concurrent decoded pixel buffers across a batch.
const BATCH_PIXEL_BUDGET_BYTES: u64 = 1536 * 1024 * 1024;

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
    if bytes.len() >= 16 && &bytes[4..8] == b"ftyp" && is_avif_ftyp(bytes) {
        return Some(ImageFormat::Avif);
    }
    let _ = path;
    None
}

/// `mif1` / `msf1` are generic HEIF brands that HEIC photos use too, so an
/// AVIF file must name `avif` / `avis` as its major or a compatible brand.
fn is_avif_ftyp(bytes: &[u8]) -> bool {
    if bytes.len() < 16 {
        return false;
    }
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

/// Whether `bytes` is a classic little- or big-endian TIFF containing more than one IFD page.
pub fn is_multipage_tiff(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let le = match &bytes[0..4] {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return false,
    };
    let read_u16 = |b: &[u8]| -> u16 {
        let arr = [b[0], b[1]];
        if le {
            u16::from_le_bytes(arr)
        } else {
            u16::from_be_bytes(arr)
        }
    };
    let read_u32 = |b: &[u8]| -> u32 {
        let arr = [b[0], b[1], b[2], b[3]];
        if le {
            u32::from_le_bytes(arr)
        } else {
            u32::from_be_bytes(arr)
        }
    };
    let ifd0_offset = read_u32(&bytes[4..8]) as usize;
    if ifd0_offset < 8 {
        return false;
    }
    let Some(count_bytes) = ifd0_offset
        .checked_add(2)
        .and_then(|end| bytes.get(ifd0_offset..end))
    else {
        return false;
    };
    let entry_count = usize::from(read_u16(count_bytes));
    let Some(next_pos) = ifd0_offset
        .checked_add(2)
        .and_then(|p| p.checked_add(entry_count * 12))
    else {
        return false;
    };
    let Some(next_bytes) = next_pos
        .checked_add(4)
        .and_then(|end| bytes.get(next_pos..end))
    else {
        return false;
    };
    read_u32(next_bytes) != 0
}

#[derive(Debug, Clone)]
pub struct Probe {
    pub file_size: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub format: Option<ImageFormat>,
    pub thumbnail_png: Option<Vec<u8>>,
}

/// Fast header-only probe: reads file size, sniffs format via first 64 bytes
/// (with extension fallback), and reads oriented image dimensions without decoding pixels.
pub fn probe_header(path: &Path) -> Probe {
    let file_size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut header = [0u8; 64];
    let format = fs::File::open(path)
        .ok()
        .and_then(|mut file| file.read(&mut header).ok())
        .and_then(|len| sniff_format(&header[..len], path))
        .or_else(|| ImageFormat::from_path(path));
    let dims = image::ImageReader::open(path)
        .ok()
        .and_then(|r| r.with_guessed_format().ok())
        .and_then(|r| r.into_decoder().ok())
        .map(|mut decoder| {
            let (raw_w, raw_h) = decoder.dimensions();
            let mut orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
            if orientation == Orientation::NoTransforms
                && matches!(format, Some(ImageFormat::Webp | ImageFormat::Png))
                && file_size > 0
                && file_size <= MAX_FILE_BYTES
            {
                if let Ok(bytes) = fs::read(path) {
                    orientation = fallback_container_orientation(&bytes, format)
                        .unwrap_or(Orientation::NoTransforms);
                }
            }
            oriented_dimensions(raw_w, raw_h, orientation)
        })
        .or_else(|| image::image_dimensions(path).ok());
    Probe {
        file_size,
        width: dims.map(|(w, _)| w),
        height: dims.map(|(_, h)| h),
        format,
        thumbnail_png: None,
    }
}

pub fn probe_image(path: &Path) -> Probe {
    let mut probe = probe_header(path);
    // Thumbnails of huge files are skipped so a batch of raw scans stays bounded.
    let small_enough = probe
        .width
        .zip(probe.height)
        .is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= 40_000_000);
    if probe.file_size > 0 && probe.file_size <= 80 * 1024 * 1024 && small_enough {
        probe.thumbnail_png = thumbnail_png(path, 72).ok();
    }
    probe
}

pub fn thumbnail_png(path: &Path, max_edge: u32) -> Result<Vec<u8>, Error> {
    let (bytes, _) = read_bounded_file(path)?;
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

/// Decode a local clipboard image into a PNG while rejecting animations/multi-page TIFFs,
/// applying EXIF orientation (including WebP `Exif\0\0` and PNG `eXIf`), and preserving
/// 16-bit depth, grayscale model, ICC profiles, and PNG color chunks.
pub fn decode_clipboard_to_png(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let sniffed = sniff_format(bytes, Path::new("clipboard"));
    if let Some(format) = sniffed {
        if is_animated(bytes, format) {
            return Err(Error::Animated);
        }
        if format == ImageFormat::Tiff && is_multipage_tiff(bytes) {
            return Err(Error::MultiPageTiff);
        }
        if format == ImageFormat::Avif {
            return Err(Error::AvifDecodeUnsupported);
        }
    }
    let decoded = decode_oriented(bytes)?;
    let (w, h) = (decoded.image.width(), decoded.image.height());
    check_pixel_budget(w, h)?;
    let (pixels_is_gray, color, owned_bytes): (bool, ExtendedColorType, Vec<u8>) =
        match decoded.image {
            DynamicImage::ImageLuma8(img) => (true, ExtendedColorType::L8, img.into_raw()),
            DynamicImage::ImageLumaA8(img) => (true, ExtendedColorType::La8, img.into_raw()),
            DynamicImage::ImageRgb8(img) => (false, ExtendedColorType::Rgb8, img.into_raw()),
            DynamicImage::ImageRgba8(img) => (false, ExtendedColorType::Rgba8, img.into_raw()),
            DynamicImage::ImageLuma16(img) => (
                true,
                ExtendedColorType::L16,
                EncodableLayout::as_bytes(img.as_raw().as_slice()).to_vec(),
            ),
            DynamicImage::ImageLumaA16(img) => (
                true,
                ExtendedColorType::La16,
                EncodableLayout::as_bytes(img.as_raw().as_slice()).to_vec(),
            ),
            DynamicImage::ImageRgb16(img) => (
                false,
                ExtendedColorType::Rgb16,
                EncodableLayout::as_bytes(img.as_raw().as_slice()).to_vec(),
            ),
            DynamicImage::ImageRgba16(img) => (
                false,
                ExtendedColorType::Rgba16,
                EncodableLayout::as_bytes(img.as_raw().as_slice()).to_vec(),
            ),
            other => {
                let rgba16 = other.into_rgba16();
                (
                    false,
                    ExtendedColorType::Rgba16,
                    EncodableLayout::as_bytes(rgba16.as_raw().as_slice()).to_vec(),
                )
            }
        };
    let mut buf = Vec::new();
    let mut encoder = PngEncoder::new(&mut buf);
    let mut wrote_icc = false;
    if let Some(icc) = decoded.icc {
        if icc_compatible_with(&icc, pixels_is_gray) && encoder.set_icc_profile(icc).is_ok() {
            wrote_icc = true;
        }
    }
    encoder.write_image(&owned_bytes, w, h, color)?;
    if !wrote_icc && !decoded.png_color_chunks.is_empty() {
        insert_png_chunks_after_ihdr(&mut buf, &decoded.png_color_chunks);
    }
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
    /// Nothing to optimize for this format: the original bytes were copied to a new target.
    Copied,
    /// Nothing to optimize for this format and the destination is the source itself: left untouched.
    Untouched,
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
            Self::Copied | Self::Untouched | Self::NotSmallerUntouched | Self::NotSmallerCopied
        )
    }

    /// True when bytes were actively optimized, converted, or resized.
    pub const fn shrunk_or_transformed(self) -> bool {
        matches!(self, Self::Optimized | Self::Converted | Self::Resized)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputFingerprint {
    pub path: PathBuf,
    pub len: u64,
    pub mtime_secs: i64,
    pub mtime_nanos: u32,
    pub sha256: [u8; 32],
    #[cfg(unix)]
    pub dev_ino: Option<(u64, u64)>,
}

impl OutputFingerprint {
    /// Capture on-disk identity and SHA-256 content hash for a newly written file.
    pub fn capture(path: &Path, bytes: &[u8]) -> Option<Self> {
        let meta = fs::metadata(path).ok()?;
        Some(Self::from_digest(path, &meta, Sha256::digest(bytes).into()))
    }

    fn from_file(path: &Path) -> Option<Self> {
        let file = fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        if meta.len() > MAX_FILE_BYTES {
            return None;
        }
        let mut hash = Sha256::new();
        if std::io::copy(&mut file.take(meta.len() + 1), &mut hash).ok()? != meta.len() {
            return None;
        }
        SourceStamp::from_metadata(&meta, meta.len())
            .verify_unmodified(path)
            .ok()?;
        Some(Self::from_digest(path, &meta, hash.finalize().into()))
    }

    fn from_digest(path: &Path, meta: &fs::Metadata, sha256: [u8; 32]) -> Self {
        let mtime = filetime::FileTime::from_last_modification_time(meta);
        #[cfg(unix)]
        let dev_ino = {
            use std::os::unix::fs::MetadataExt;
            Some((meta.dev(), meta.ino()))
        };
        Self {
            path: path.to_path_buf(),
            len: meta.len(),
            mtime_secs: mtime.unix_seconds(),
            mtime_nanos: mtime.nanoseconds(),
            sha256,
            #[cfg(unix)]
            dev_ino,
        }
    }

    /// True only when `dest` points to the same path and its metadata and bytes
    /// on disk still exactly match the previously written output.
    pub fn matches_on_disk(&self, dest: &Path) -> bool {
        if !paths_equal(&self.path, dest) {
            return false;
        }
        let Ok(meta) = fs::metadata(dest) else {
            return false;
        };
        if meta.len() != self.len {
            return false;
        }
        let mtime = filetime::FileTime::from_last_modification_time(&meta);
        if mtime.unix_seconds() != self.mtime_secs || mtime.nanoseconds() != self.mtime_nanos {
            return false;
        }
        #[cfg(unix)]
        if let Some(dev_ino) = self.dev_ino {
            use std::os::unix::fs::MetadataExt;
            if (meta.dev(), meta.ino()) != dev_ino {
                return false;
            }
        }
        let Ok(file) = fs::File::open(dest) else {
            return false;
        };
        let mut hash = Sha256::new();
        let read = std::io::copy(&mut file.take(self.len.saturating_add(1)), &mut hash);
        matches!(read, Ok(n) if n == self.len) && <[u8; 32]>::from(hash.finalize()) == self.sha256
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimizeOutcome {
    pub output: PathBuf,
    pub original_size: u64,
    pub new_size: u64,
    pub width: u32,
    pub height: u32,
    /// Actual oriented source dimensions observed when this run read the input.
    pub source_width: u32,
    pub source_height: u32,
    /// True when the output holds the original bytes (copied or untouched).
    pub kept_original: bool,
    pub action: OutcomeAction,
    /// Identity of the written output file, used to detect external changes before reprocessing.
    pub output_fingerprint: Option<OutputFingerprint>,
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
    /// Identity of the output this item produced in an earlier run of this
    /// session, allowed to be replaced only if the file on disk still matches.
    pub replace_ok: Option<OutputFingerprint>,
    /// All source paths in the active session list that must not be overwritten
    /// by another item's output, even when those rows are not part of this retry batch.
    pub protected_sources: Arc<[PathBuf]>,
    overwrite: Option<OverwriteApproval>,
}

#[derive(Debug, Clone)]
struct OverwriteApproval {
    source: OutputFingerprint,
    destination: PathBuf,
    resolved: PathBuf,
}

impl BatchItem {
    /// Prepare a single-use batch before showing the confirmation dialog.
    /// Discard the prepared items if the user declines.
    pub fn prepare_overwrite(&mut self, options: &OptimizeOptions) -> Option<&Path> {
        self.overwrite = None;
        let resolved = fs::canonicalize(&self.path).ok()?;
        let destination = planned_destination(&self.path, options)?;
        if resolve_path_for_key(&destination) != resolved {
            return None;
        }
        let source = OutputFingerprint::from_file(&self.path)?;
        self.overwrite = Some(OverwriteApproval {
            source,
            destination,
            resolved,
        });
        Some(&self.path)
    }

    fn verify_overwrite(&self, dest: &Path, original: Option<&[u8]>) -> Result<(), Error> {
        let approval = self.overwrite.as_ref().ok_or(Error::UnconfirmedOverwrite)?;
        if self.path != approval.source.path
            || dest != approval.destination
            || resolve_path_for_key(dest) != approval.resolved
            || fs::canonicalize(&self.path)? != approval.resolved
        {
            return Err(Error::UnconfirmedOverwrite);
        }
        let matches = match original {
            Some(bytes) => {
                OutputFingerprint::capture(&self.path, bytes).as_ref() == Some(&approval.source)
            }
            None => approval.source.matches_on_disk(&self.path),
        };
        if !matches {
            return Err(Error::SourceModified);
        }
        Ok(())
    }

    pub fn new(id: u64, path: PathBuf) -> Self {
        Self {
            id,
            path,
            replace_ok: None,
            protected_sources: Arc::from([]),
            overwrite: None,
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

struct MemoryBudget {
    cap: u64,
    state: Mutex<u64>,
    cvar: Condvar,
}

struct BudgetPermit<'a> {
    budget: &'a MemoryBudget,
    bytes: u64,
}

impl MemoryBudget {
    fn new(cap: u64) -> Self {
        Self {
            cap,
            state: Mutex::new(0),
            cvar: Condvar::new(),
        }
    }

    /// Acquire decoded-pixel budget. Always lets at least one worker proceed
    /// when `*used == 0`, even if `bytes > self.cap`, so large items never deadlock.
    fn acquire(&self, bytes: u64, cancel: Option<&AtomicBool>) -> Result<BudgetPermit<'_>, Error> {
        let bytes = bytes.max(1);
        let mut used = self.state.lock().unwrap_or_else(|e| e.into_inner());
        while *used > 0 && used.saturating_add(bytes) > self.cap {
            check_cancel(cancel)?;
            let (next_used, _) = self
                .cvar
                .wait_timeout(used, Duration::from_millis(50))
                .unwrap_or_else(|e| e.into_inner());
            used = next_used;
        }
        check_cancel(cancel)?;
        *used = used.saturating_add(bytes);
        Ok(BudgetPermit {
            budget: self,
            bytes,
        })
    }
}

impl Drop for BudgetPermit<'_> {
    fn drop(&mut self) {
        let mut used = self.budget.state.lock().unwrap_or_else(|e| e.into_inner());
        *used = used.saturating_sub(self.bytes);
        self.budget.cvar.notify_all();
    }
}

fn check_cancel(cancel: Option<&AtomicBool>) -> Result<(), Error> {
    if cancel.is_some_and(|c| c.load(Ordering::Acquire)) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

pub fn run_batch(
    items: Vec<BatchItem>,
    options: OptimizeOptions,
    cancel: Arc<AtomicBool>,
    tx: Sender<JobEvent>,
) {
    // Resolve the whole batch before writing: a flattened custom directory or
    // format conversion can otherwise overwrite a sibling input or another result.
    let conflicts = if cancel.load(Ordering::Acquire) {
        HashSet::new()
    } else {
        batch_conflicts(&items, &options, &cancel)
    };
    let threads = options.threads.resolve().max(1);
    // Large AVIF encodes already use their own threads; avoid N×2 oversubscription.
    let mut options = options;
    options.avif_threads = if threads > 1 && items.len() > 1 { 1 } else { 2 };
    let options = options;
    let budget = MemoryBudget::new(BATCH_PIXEL_BUDGET_BYTES);
    let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build();
    let work = |item: &BatchItem| {
        let id = item.id;
        if cancel.load(Ordering::Acquire) {
            let _ = tx.send(JobEvent::Cancelled { id });
            return;
        }
        if conflicts.contains(&id) {
            let _ = tx.send(JobEvent::Failed {
                id,
                message: Error::BatchConflict.to_string(),
            });
            return;
        }
        let _ = tx.send(JobEvent::Progress { id, progress: 0.02 });
        let tx_progress = tx.clone();
        let result = optimize_file_inner(
            &item.path,
            &options,
            item.replace_ok.as_ref(),
            Some(item),
            Some(&cancel),
            Some(&budget),
            &|progress| {
                let _ = tx_progress.send(JobEvent::Progress { id, progress });
            },
        );
        match result {
            Ok(outcome) => {
                let _ = tx.send(JobEvent::Finished { id, outcome });
            }
            Err(Error::Cancelled) => {
                let _ = tx.send(JobEvent::Cancelled { id });
            }
            Err(err) => {
                let _ = tx.send(JobEvent::Failed {
                    id,
                    message: err.to_string(),
                });
            }
        }
    };
    match pool {
        Ok(pool) => pool.install(|| items.par_iter().for_each(work)),
        Err(_) => items.iter().for_each(work),
    }
}

/// Resolve a path component-by-component, following symlinks for existing
/// prefixes and collapsing `nonexistent/..` only when `nonexistent` is truly
/// absent (so `create_dir_all` would create a normal directory, not a symlink).
fn resolve_path_for_key(path: &Path) -> PathBuf {
    if let Ok(canon) = fs::canonicalize(path) {
        return canon;
    }
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut resolved = PathBuf::new();
    let mut on_disk = true;
    for comp in absolute.components() {
        match comp {
            std::path::Component::Prefix(p) => {
                resolved.push(p.as_os_str());
            }
            std::path::Component::RootDir => {
                resolved.push(std::path::Component::RootDir.as_os_str());
            }
            std::path::Component::CurDir => {}
            std::path::Component::Normal(seg) => {
                resolved.push(seg);
                if on_disk {
                    match fs::canonicalize(&resolved) {
                        Ok(canon) => resolved = canon,
                        Err(_) => on_disk = false,
                    }
                }
            }
            std::path::Component::ParentDir => {
                if on_disk {
                    resolved.push("..");
                    if let Ok(canon) = fs::canonicalize(&resolved) {
                        resolved = canon;
                    } else {
                        resolved.pop();
                        resolved.pop();
                    }
                } else {
                    let is_absent = matches!(
                        fs::symlink_metadata(&resolved),
                        Err(err) if err.kind() == std::io::ErrorKind::NotFound
                    );
                    if is_absent && resolved.pop() {
                        if let Ok(canon) = fs::canonicalize(&resolved) {
                            resolved = canon;
                            on_disk = true;
                        }
                    } else {
                        resolved.push("..");
                    }
                }
            }
        }
    }
    resolved
}

fn case_normalized(path: PathBuf) -> PathBuf {
    // Conservative fallback on platforms whose default filesystem is case insensitive.
    if cfg!(any(target_os = "macos", target_os = "windows")) {
        PathBuf::from(path.to_string_lossy().to_lowercase().replace('ς', "σ"))
    } else {
        path
    }
}

fn nearest_existing_dir(path: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cur = path.to_path_buf();
    let mut tail = Vec::new();
    loop {
        if let Ok(meta) = fs::metadata(&cur) {
            if meta.is_dir() {
                if let Ok(canon) = fs::canonicalize(&cur) {
                    let mut rel = PathBuf::new();
                    for seg in tail.into_iter().rev() {
                        rel.push(seg);
                    }
                    return Some((canon, rel));
                }
            }
        }
        let name = cur.file_name()?.to_os_string();
        tail.push(name);
        if !cur.pop() {
            return None;
        }
    }
}

fn planned_destination(input: &Path, options: &OptimizeOptions) -> Option<PathBuf> {
    let mut header = [0; 64];
    let format = fs::File::open(input)
        .ok()
        .and_then(|mut file| file.read(&mut header).ok())
        .and_then(|len| sniff_format(&header[..len], input))
        .or_else(|| ImageFormat::from_path(input));
    output_path(
        input,
        options,
        resolve_format(format?, options.output_format),
    )
    .ok()
}

pub fn input_overwrites_source(input: &Path, options: &OptimizeOptions) -> bool {
    let Some(dest) = planned_destination(input, options) else {
        return false;
    };
    let resolved_dest = resolve_path_for_key(&dest);
    if resolved_dest
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return true;
    }
    paths_equal(input, &dest)
}

/// True when any item in `items` will write back over its own source file.
pub fn batch_overwrites_originals(items: &[BatchItem], options: &OptimizeOptions) -> bool {
    items
        .iter()
        .any(|item| input_overwrites_source(&item.path, options))
}

fn protected_source_keys(
    items: &[BatchItem],
    cancel: &AtomicBool,
    mut resolve: impl FnMut(&Path) -> PathBuf,
) -> Option<HashSet<PathBuf>> {
    // Track canonical source paths for BOTH active items AND protected sibling
    // sources from the session list (e.g. already-finished rows during a retry).
    let mut groups = HashSet::new();
    let mut sources = HashSet::new();
    for item in items {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        sources.insert(&item.path);
        // Rows in a session share one Arc. Traverse each allocation only once.
        if groups.insert(Arc::as_ptr(&item.protected_sources)) {
            for path in item.protected_sources.iter() {
                if cancel.load(Ordering::Relaxed) {
                    return None;
                }
                sources.insert(path);
            }
        }
    }
    let mut exact_sources = HashSet::new();
    for path in sources {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        exact_sources.insert(resolve(path));
    }

    Some(exact_sources)
}

fn batch_conflicts(
    items: &[BatchItem],
    options: &OptimizeOptions,
    cancel: &AtomicBool,
) -> HashSet<u64> {
    let Some(exact_sources) = protected_source_keys(items, cancel, resolve_path_for_key) else {
        return HashSet::new();
    };
    let mut conflicts = HashSet::new();
    // Group planned destinations by their nearest existing ancestor directory so
    // we can probe actual filesystem name-equivalence rules (APFS Unicode
    // normalization, Greek sigma / case folding, case-sensitive vs insensitive).
    let mut by_ancestor: HashMap<PathBuf, Vec<(u64, PathBuf, PathBuf)>> = HashMap::new();
    let mut fallback_outputs: HashMap<PathBuf, Vec<u64>> = HashMap::new();

    for item in items {
        if cancel.load(Ordering::Relaxed) {
            return HashSet::new();
        }
        let Some(dest) = planned_destination(&item.path, options) else {
            continue;
        };
        let src_resolved = resolve_path_for_key(&item.path);
        let dest_resolved = resolve_path_for_key(&dest);
        // Because every protected source exists on disk, `resolve_path_for_key(&dest)`
        // canonicalizes case/Unicode-equivalent paths on the host filesystem directly
        // to the existing source's canonical path.
        if dest_resolved != src_resolved && exact_sources.contains(&dest_resolved) {
            conflicts.insert(item.id);
        }
        if let Some((ancestor, rel)) = nearest_existing_dir(&dest_resolved) {
            if !rel.as_os_str().is_empty() {
                by_ancestor
                    .entry(ancestor)
                    .or_default()
                    .push((item.id, rel, dest_resolved));
                continue;
            }
        }
        fallback_outputs
            .entry(case_normalized(dest_resolved))
            .or_default()
            .push(item.id);
    }

    for (ancestor, entries) in by_ancestor {
        if cancel.load(Ordering::Relaxed) {
            return HashSet::new();
        }
        if entries.len() < 2 {
            continue;
        }
        let probe_dir = tempfile::Builder::new()
            .prefix(".ghostie-probe-")
            .tempdir_in(&ancestor);
        match probe_dir {
            Ok(dir) => {
                for (id, rel, _) in &entries {
                    if cancel.load(Ordering::Relaxed) {
                        return HashSet::new();
                    }
                    let target = dir.path().join(rel);
                    if let Some(parent) = target.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    match fs::OpenOptions::new()
                        .write(true)
                        .create_new(true)
                        .open(&target)
                    {
                        Ok(mut file) => {
                            let _ = file.write_all(&id.to_le_bytes());
                        }
                        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {
                            conflicts.insert(*id);
                            if let Ok(bytes) = fs::read(&target) {
                                if bytes.len() == 8 {
                                    let owner = u64::from_le_bytes([
                                        bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5],
                                        bytes[6], bytes[7],
                                    ]);
                                    conflicts.insert(owner);
                                }
                            }
                        }
                        Err(_) => {}
                    }
                }
            }
            Err(_) => {
                for (id, _, dest_resolved) in entries {
                    fallback_outputs
                        .entry(case_normalized(dest_resolved))
                        .or_default()
                        .push(id);
                }
            }
        }
    }

    for ids in fallback_outputs.values().filter(|ids| ids.len() > 1) {
        conflicts.extend(ids);
    }
    conflicts
}

struct SourceStamp {
    len: u64,
    mtime: filetime::FileTime,
    perms: fs::Permissions,
    #[cfg(unix)]
    dev_ino: (u64, u64),
}

impl SourceStamp {
    fn from_metadata(meta: &fs::Metadata, actual_len: u64) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            len: actual_len,
            mtime: filetime::FileTime::from_last_modification_time(meta),
            perms: meta.permissions(),
            #[cfg(unix)]
            dev_ino: (meta.dev(), meta.ino()),
        }
    }

    fn verify_unmodified(&self, path: &Path) -> Result<(), Error> {
        let cur = match fs::metadata(path) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::SourceModified);
            }
            Err(err) => return Err(Error::Io(err)),
        };
        let cur_mtime = filetime::FileTime::from_last_modification_time(&cur);
        if cur.len() != self.len || cur_mtime != self.mtime {
            return Err(Error::SourceModified);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            if (cur.dev(), cur.ino()) != self.dev_ino {
                return Err(Error::SourceModified);
            }
        }
        Ok(())
    }
}

fn read_bounded_file(input: &Path) -> Result<(Vec<u8>, SourceStamp), Error> {
    let file = fs::File::open(input)?;
    let meta = file.metadata()?;
    let meta_len = meta.len();
    if meta_len > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    let cap = usize::try_from(meta_len).map_err(|_| Error::TooLarge)?;
    let mut bytes = Vec::with_capacity(cap);
    file.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes)?;
    let actual_len = bytes.len() as u64;
    if actual_len > MAX_FILE_BYTES {
        return Err(Error::TooLarge);
    }
    if actual_len != meta_len {
        return Err(Error::SourceModified);
    }
    Ok((bytes, SourceStamp::from_metadata(&meta, actual_len)))
}

pub fn optimize_file(
    input: &Path,
    options: &OptimizeOptions,
    progress: &dyn Fn(f32),
) -> Result<OptimizeOutcome, Error> {
    optimize_file_with(input, options, None, progress)
}

/// [`optimize_file`], additionally allowed to replace `replace_ok` when it is
/// the target and its on-disk identity/contents still match the earlier output.
pub fn optimize_file_with(
    input: &Path,
    options: &OptimizeOptions,
    replace_ok: Option<&OutputFingerprint>,
    progress: &dyn Fn(f32),
) -> Result<OptimizeOutcome, Error> {
    optimize_file_cancellable(input, options, replace_ok, None, progress)
}

/// [`optimize_file_with`] with cooperative cancellation before decode/encode and before disk commit.
pub fn optimize_file_cancellable(
    input: &Path,
    options: &OptimizeOptions,
    replace_ok: Option<&OutputFingerprint>,
    cancel: Option<&AtomicBool>,
    progress: &dyn Fn(f32),
) -> Result<OptimizeOutcome, Error> {
    optimize_file_inner(input, options, replace_ok, None, cancel, None, progress)
}

fn optimize_file_inner(
    input: &Path,
    options: &OptimizeOptions,
    replace_ok: Option<&OutputFingerprint>,
    batch_item: Option<&BatchItem>,
    cancel: Option<&AtomicBool>,
    budget: Option<&MemoryBudget>,
    progress: &dyn Fn(f32),
) -> Result<OptimizeOutcome, Error> {
    check_cancel(cancel)?;
    progress(0.06);
    let (original, stamp) = read_bounded_file(input)?;
    let original_size = stamp.len;
    let sniffed = sniff_format(&original, input).ok_or(Error::UnsupportedFormat)?;
    let concrete = resolve_format(sniffed, options.output_format);
    let mut dim_reader = image::ImageReader::new(Cursor::new(&original)).with_guessed_format()?;
    dim_reader.limits(decode_limits());
    let (width, height) = match dim_reader.into_decoder() {
        Ok(mut decoder) => {
            let (raw_w, raw_h) = decoder.dimensions();
            let orientation = read_orientation(&original, Some(sniffed), &mut decoder);
            oriented_dimensions(raw_w, raw_h, orientation)
        }
        Err(_) if sniffed == ImageFormat::Avif => (0, 0),
        Err(image::ImageError::Limits(_)) => return Err(Error::TooLarge),
        Err(err) => return Err(Error::Image(err)),
    };
    check_pixel_budget(width, height)?;

    let dest = output_path(input, options, concrete)?;
    let same_path = paths_equal(input, &dest);
    if let Some(item) = batch_item {
        if same_path || item.overwrite.is_some() {
            item.verify_overwrite(&dest, Some(&original))?;
        }
    }
    let resolved_dest = resolve_path_for_key(&dest);
    let verified_replace_ok = if !same_path && !options.replace_existing && dest.exists() {
        match replace_ok {
            Some(fp) if fp.matches_on_disk(&dest) => Some(fp),
            _ => return Err(Error::TargetExists(dest)),
        }
    } else {
        None
    };
    let may_replace = same_path || options.replace_existing || verified_replace_ok.is_some();
    check_cancel(cancel)?;
    progress(0.18);

    let produced = produce_bytes(
        &original, sniffed, concrete, options, width, height, cancel, budget, progress,
    )?;
    let plan = plan_write(
        original_size,
        produced.bytes.len() as u64,
        same_path,
        produced.transformed,
        options.keep_original_if_bigger,
    );
    progress(0.9);
    check_cancel(cancel)?;

    let identical = produced.action == OutcomeAction::Copied;
    let written = if identical && same_path {
        // Byte-identical copy onto itself: nothing to write.
        None
    } else {
        bytes_to_commit(plan, &original, &produced.bytes)
    };
    let (new_size, output_fingerprint) = match written {
        Some(bytes) => {
            atomic_write_checked(&dest, bytes, may_replace, || {
                progress(0.97);
                check_cancel(cancel)?;
                if same_path {
                    stamp.verify_unmodified(input)?;
                    if let Some(item) = batch_item {
                        item.verify_overwrite(&dest, None)?;
                    }
                } else if let Some(fp) = verified_replace_ok {
                    if !fp.matches_on_disk(&dest) {
                        return Err(Error::TargetExists(dest.clone()));
                    }
                }
                if resolve_path_for_key(&dest) != resolved_dest
                    || paths_equal(input, &dest) != same_path
                {
                    return Err(Error::UnconfirmedOverwrite);
                }
                check_cancel(cancel)
            })?;
            if options.preserve_timestamps {
                let _ = filetime::set_file_mtime(&dest, stamp.mtime);
            }
            let _ = fs::set_permissions(&dest, stamp.perms);
            let fp = OutputFingerprint::capture(&dest, bytes);
            (bytes.len() as u64, fp)
        }
        None => (original_size, None),
    };

    progress(1.0);
    let action = if identical && same_path {
        OutcomeAction::Untouched
    } else {
        match plan {
            WritePlan::WriteOptimized => produced.action,
            WritePlan::KeepExisting => OutcomeAction::NotSmallerUntouched,
            WritePlan::CopyOriginal if identical => OutcomeAction::Copied,
            WritePlan::CopyOriginal => OutcomeAction::NotSmallerCopied,
        }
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
        source_width: width,
        source_height: height,
        kept_original,
        action,
        output_fingerprint,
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

#[allow(clippy::too_many_arguments)]
fn produce_bytes(
    original: &[u8],
    sniffed: ImageFormat,
    concrete: ImageFormat,
    options: &OptimizeOptions,
    width: u32,
    height: u32,
    cancel: Option<&AtomicBool>,
    budget: Option<&MemoryBudget>,
    progress: &dyn Fn(f32),
) -> Result<Produced, Error> {
    let converting = sniffed != concrete;
    if sniffed == ImageFormat::Avif
        && (converting || options.resize_mode() != crate::ResizeMode::KeepOriginal)
    {
        // AVIF input is not decoded in this build (that needs libdav1d), so
        // dimensions cannot be inspected for resizing or conversion.
        return Err(Error::AvifDecodeUnsupported);
    }
    check_exact_shrink_only_conflict(width, height, options)?;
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
                let est = u64::from(width)
                    .saturating_mul(u64::from(height))
                    .saturating_mul(4);
                let _permit = budget.map(|b| b.acquire(est, cancel)).transpose()?;
                progress(0.45);
                let must_strip = png_has_strippable_metadata(original, options.strip);
                let bytes = optimize_png_bytes(original, options)?;
                progress(0.8);
                Ok(Produced {
                    bytes,
                    width,
                    height,
                    transformed: must_strip,
                    action: OutcomeAction::Optimized,
                })
            }
            ImageFormat::Jpeg if options.strip != StripMode::None => {
                // A header that parses is not proof the scan data is intact.
                validate_image_bounded(original, budget, cancel)?;
                progress(0.6);
                let bytes = strip_jpeg_metadata(original, options.strip)?;
                progress(0.8);
                let stripped_changed = bytes != original;
                let action = if !stripped_changed {
                    OutcomeAction::Copied
                } else {
                    OutcomeAction::Optimized
                };
                Ok(Produced {
                    bytes,
                    width,
                    height,
                    transformed: stripped_changed,
                    action,
                })
            }
            ImageFormat::Webp if options.strip != StripMode::None => {
                validate_image_bounded(original, budget, cancel)?;
                progress(0.6);
                let bytes = strip_webp_metadata(original)?;
                progress(0.8);
                let stripped_changed = bytes != original;
                let action = if !stripped_changed {
                    OutcomeAction::Copied
                } else {
                    OutcomeAction::Optimized
                };
                Ok(Produced {
                    bytes,
                    width,
                    height,
                    transformed: stripped_changed,
                    action,
                })
            }
            _ => {
                // No lossless optimizer for this format, and the user did not
                // ask for a lossy re-encode: copy rather than losing quality.
                if sniffed != ImageFormat::Avif {
                    validate_image_bounded(original, budget, cancel)?;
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
    if sniffed == ImageFormat::Tiff && is_multipage_tiff(original) {
        return Err(Error::MultiPageTiff);
    }
    if sniffed == ImageFormat::Avif {
        // AVIF input is not decoded in this build (that needs libdav1d).
        return Err(Error::AvifDecodeUnsupported);
    }
    check_pixel_budget(width, height)?;
    check_cancel(cancel)?;

    let (est_dst_w, est_dst_h) = resize_target.unwrap_or((width, height));
    let est_bytes = u64::from(width)
        .saturating_mul(u64::from(height))
        .saturating_add(u64::from(est_dst_w).saturating_mul(u64::from(est_dst_h)))
        .saturating_mul(4);
    let _permit = budget.map(|b| b.acquire(est_bytes, cancel)).transpose()?;

    progress(0.32);
    let decoded = decode_oriented(original)?;
    // Every strip mode keeps the ICC profile. Dropping it makes Display P3
    // photos from phones render gray, which is a color change, not cleanup.
    let icc = decoded.icc;
    let png_color_chunks = decoded.png_color_chunks;
    let image = decoded.image;
    let (src_w, src_h) = (image.width(), image.height());
    // Orientation may swap the axes, so check & plan the resize on the rotated size.
    check_exact_shrink_only_conflict(src_w, src_h, options)?;
    let target = planned_resize(src_w, src_h, options);
    let actual_resizing = target.is_some();
    let (dst_w, dst_h) = target.unwrap_or((src_w, src_h));
    validate_output_size(dst_w, dst_h)?;
    if concrete == ImageFormat::Webp && (dst_w > WEBP_MAX_DIMENSION || dst_h > WEBP_MAX_DIMENSION) {
        return Err(Error::FormatOutputTooLarge {
            format: ImageFormat::Webp,
            max_edge: WEBP_MAX_DIMENSION,
        });
    }
    check_cancel(cancel)?;

    let high_bit_depth = concrete == ImageFormat::Png
        && image.color().bytes_per_pixel() > image.color().channel_count();
    let keep_gray = matches!(concrete, ImageFormat::Png | ImageFormat::Jpeg)
        && matches!(
            image,
            DynamicImage::ImageLuma8(_)
                | DynamicImage::ImageLumaA8(_)
                | DynamicImage::ImageLuma16(_)
                | DynamicImage::ImageLumaA16(_)
        )
        && icc.as_deref().and_then(icc_color_space) != Some(b"RGB ");
    let pixels = if keep_gray {
        match (image, high_bit_depth) {
            (DynamicImage::ImageLuma8(img), _) => Pixels::Luma8(img.into_raw()),
            (DynamicImage::ImageLumaA8(img), _) => Pixels::LumaA8(img.into_raw()),
            (DynamicImage::ImageLuma16(img), true) => Pixels::Luma16U16(img.into_raw()),
            (DynamicImage::ImageLumaA16(img), true) => Pixels::LumaA16U16(img.into_raw()),
            (DynamicImage::ImageLuma16(img), false) => {
                Pixels::Luma8(Pixels::Luma16U16(img.into_raw()).into_luma8())
            }
            (DynamicImage::ImageLumaA16(img), false) => {
                Pixels::LumaA8(Pixels::LumaA16U16(img.into_raw()).into_luma_a8())
            }
            (other, true) => Pixels::Rgba16U16(other.into_rgba16().into_raw()),
            (other, false) => Pixels::Rgba8(other.into_rgba8().into_raw()),
        }
    } else if high_bit_depth {
        Pixels::Rgba16U16(image.into_rgba16().into_raw())
    } else {
        Pixels::Rgba8(image.into_rgba8().into_raw())
    };
    let pixels = if (dst_w, dst_h) == (src_w, src_h) {
        pixels
    } else {
        progress(0.42);
        resize_pixels(pixels, src_w, src_h, dst_w, dst_h)?
    };
    check_cancel(cancel)?;
    progress(0.55);
    let mut bytes = encode_format(
        pixels,
        dst_w,
        dst_h,
        concrete,
        options,
        icc,
        &png_color_chunks,
    )?;
    progress(0.8);

    let mut transformed = converting || actual_resizing;
    // Issue 09: When explicit same-format lossy re-encoding also requests metadata
    // stripping, never fall back to the unstripped original. Instead, losslessly
    // strip the original first and compare against that clean candidate.
    if explicit_lossy && !converting && !actual_resizing && options.strip != StripMode::None {
        let stripped = match sniffed {
            ImageFormat::Jpeg => strip_jpeg_metadata(original, options.strip)?,
            ImageFormat::Webp => strip_webp_metadata(original)?,
            _ => original.to_vec(),
        };
        if stripped != original {
            transformed = true;
            if options.keep_original_if_bigger && bytes.len() >= stripped.len() {
                bytes = stripped;
            }
        }
    }

    let action = if converting {
        OutcomeAction::Converted
    } else if actual_resizing {
        OutcomeAction::Resized
    } else {
        OutcomeAction::Optimized
    };
    Ok(Produced {
        bytes,
        width: dst_w,
        height: dst_h,
        transformed,
        action,
    })
}

fn check_exact_shrink_only_conflict(
    width: u32,
    height: u32,
    options: &OptimizeOptions,
) -> Result<(), Error> {
    if options.shrink_only && width > 0 && height > 0 {
        if let crate::ResizeMode::Exact(tw, th) = options.resize_mode() {
            if tw > width || th > height {
                return Err(Error::ResizeShrinkOnlyConflict {
                    src_w: width,
                    src_h: height,
                    dst_w: tw,
                    dst_h: th,
                });
            }
        }
    }
    Ok(())
}

fn oriented_dimensions(width: u32, height: u32, orientation: Orientation) -> (u32, u32) {
    match orientation {
        Orientation::Rotate90
        | Orientation::Rotate270
        | Orientation::Rotate90FlipH
        | Orientation::Rotate270FlipH => (height, width),
        _ => (width, height),
    }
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

fn decode_limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_PIXELS * 8);
    limits
}

/// Validate scan data with allocation and dimension bounds without keeping decoded pixels.
fn validate_image_bounded(
    bytes: &[u8],
    budget: Option<&MemoryBudget>,
    cancel: Option<&AtomicBool>,
) -> Result<(), Error> {
    check_cancel(cancel)?;
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(decode_limits());
    let decoder = match reader.into_decoder() {
        Ok(d) => d,
        Err(image::ImageError::Limits(_)) => return Err(Error::TooLarge),
        Err(err) => return Err(Error::Image(err)),
    };
    let (w, h) = decoder.dimensions();
    check_pixel_budget(w, h)?;
    let total_bytes = decoder.total_bytes();
    if total_bytes > MAX_PIXELS * 8 {
        return Err(Error::TooLarge);
    }
    let _permit = budget.map(|b| b.acquire(total_bytes, cancel)).transpose()?;
    match DynamicImage::from_decoder(decoder) {
        Ok(_) => Ok(()),
        Err(image::ImageError::Limits(_)) => Err(Error::TooLarge),
        Err(err) => Err(Error::Image(err)),
    }
}

struct Decoded {
    image: DynamicImage,
    icc: Option<Vec<u8>>,
    png_color_chunks: Vec<([u8; 4], Vec<u8>)>,
}

fn read_orientation(
    bytes: &[u8],
    format: Option<ImageFormat>,
    decoder: &mut impl ImageDecoder,
) -> Orientation {
    let from_decoder = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    if from_decoder != Orientation::NoTransforms {
        return from_decoder;
    }
    fallback_container_orientation(bytes, format).unwrap_or(Orientation::NoTransforms)
}

fn fallback_container_orientation(
    bytes: &[u8],
    format: Option<ImageFormat>,
) -> Option<Orientation> {
    let fmt = format.or_else(|| sniff_format(bytes, Path::new("")))?;
    match fmt {
        ImageFormat::Webp => {
            extract_webp_container_orientation(bytes).and_then(Orientation::from_exif)
        }
        ImageFormat::Png => extract_png_exif_orientation(bytes).and_then(Orientation::from_exif),
        _ => None,
    }
}

fn extract_webp_container_orientation(bytes: &[u8]) -> Option<u8> {
    if bytes.len() < 20 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let container_end = 8usize.checked_add(riff_size)?;
    if riff_size < 12 || container_end > bytes.len() {
        return None;
    }
    let mut pos = 12usize;
    while pos + 8 <= container_end {
        let fourcc = &bytes[pos..pos + 4];
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_start = pos + 8;
        let data_end = data_start.checked_add(chunk_size)?;
        if data_end > container_end {
            return None;
        }
        if fourcc == b"EXIF" {
            if let Some(orient) = extract_webp_exif_orientation(&bytes[data_start..data_end]) {
                return Some(orient);
            }
        }
        pos = if chunk_size % 2 == 1 && data_end < container_end {
            data_end + 1
        } else {
            data_end
        };
    }
    None
}

fn icc_color_space(icc: &[u8]) -> Option<&[u8]> {
    icc.get(16..20)
}

fn icc_compatible_with(icc: &[u8], is_gray: bool) -> bool {
    match icc_color_space(icc) {
        Some(b"GRAY") => is_gray,
        Some(b"RGB ") => !is_gray,
        _ => true,
    }
}

/// Decode with allocation limits, read the ICC profile & PNG color chunks, and
/// apply the EXIF orientation so phone photos are not saved sideways.
fn decode_oriented(bytes: &[u8]) -> Result<Decoded, Error> {
    let sniffed = sniff_format(bytes, Path::new(""));
    let mut reader = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    reader.limits(decode_limits());
    let mut decoder = match reader.into_decoder() {
        Ok(d) => d,
        Err(image::ImageError::Limits(_)) => return Err(Error::TooLarge),
        Err(err) => return Err(Error::Image(err)),
    };
    let (w, h) = decoder.dimensions();
    check_pixel_budget(w, h)?;
    if decoder.total_bytes() > MAX_PIXELS * 8 {
        return Err(Error::TooLarge);
    }
    let icc = decoder.icc_profile().ok().flatten();
    let orientation = read_orientation(bytes, sniffed, &mut decoder);
    let png_color_chunks = if sniffed == Some(ImageFormat::Png) {
        extract_png_color_chunks(bytes)
    } else {
        Vec::new()
    };
    let mut image = match DynamicImage::from_decoder(decoder) {
        Ok(img) => img,
        Err(image::ImageError::Limits(_)) => return Err(Error::TooLarge),
        Err(err) => return Err(Error::Image(err)),
    };
    image.apply_orientation(orientation);
    Ok(Decoded {
        image,
        icc,
        png_color_chunks,
    })
}

enum Pixels {
    Luma8(Vec<u8>),
    LumaA8(Vec<u8>),
    Luma16U16(Vec<u16>),
    Luma16Bytes(Vec<u8>),
    LumaA16U16(Vec<u16>),
    LumaA16Bytes(Vec<u8>),
    Rgba8(Vec<u8>),
    /// 16-bit RGBA samples directly from `ImageBuffer<Rgba<u16>, Vec<u16>>`.
    Rgba16U16(Vec<u16>),
    /// Native-endian 16-bit RGBA bytes produced by `fast_image_resize`.
    Rgba16Bytes(Vec<u8>),
}

#[inline]
fn u16_to_u8_rounded(v: u16) -> u8 {
    ((u32::from(v) + 128) / 257) as u8
}

fn ne_u16_bytes_to_u8(mut data: Vec<u8>) -> Vec<u8> {
    let count = data.len() / 2;
    for i in 0..count {
        let v = u16::from_ne_bytes([data[i * 2], data[i * 2 + 1]]);
        data[i] = u16_to_u8_rounded(v);
    }
    data.truncate(count);
    data
}

impl Pixels {
    fn is_gray(&self) -> bool {
        matches!(
            self,
            Self::Luma8(_)
                | Self::LumaA8(_)
                | Self::Luma16U16(_)
                | Self::Luma16Bytes(_)
                | Self::LumaA16U16(_)
                | Self::LumaA16Bytes(_)
        )
    }

    fn as_png_bytes(&self) -> (&[u8], ExtendedColorType) {
        match self {
            Self::Luma8(data) => (data.as_slice(), ExtendedColorType::L8),
            Self::LumaA8(data) => (data.as_slice(), ExtendedColorType::La8),
            Self::Luma16U16(data) => (
                EncodableLayout::as_bytes(data.as_slice()),
                ExtendedColorType::L16,
            ),
            Self::Luma16Bytes(data) => (data.as_slice(), ExtendedColorType::L16),
            Self::LumaA16U16(data) => (
                EncodableLayout::as_bytes(data.as_slice()),
                ExtendedColorType::La16,
            ),
            Self::LumaA16Bytes(data) => (data.as_slice(), ExtendedColorType::La16),
            Self::Rgba8(data) => (data.as_slice(), ExtendedColorType::Rgba8),
            Self::Rgba16U16(data) => (
                EncodableLayout::as_bytes(data.as_slice()),
                ExtendedColorType::Rgba16,
            ),
            Self::Rgba16Bytes(data) => (data.as_slice(), ExtendedColorType::Rgba16),
        }
    }

    fn into_luma8(self) -> Vec<u8> {
        match self {
            Self::Luma8(data) => data,
            Self::Luma16U16(data) => data.into_iter().map(u16_to_u8_rounded).collect(),
            Self::Luma16Bytes(data) => ne_u16_bytes_to_u8(data),
            Self::LumaA8(data) => flatten_luma_a_on_white(&data),
            Self::LumaA16U16(data) => {
                let la8: Vec<u8> = data.into_iter().map(u16_to_u8_rounded).collect();
                flatten_luma_a_on_white(&la8)
            }
            Self::LumaA16Bytes(data) => {
                let la8 = ne_u16_bytes_to_u8(data);
                flatten_luma_a_on_white(&la8)
            }
            other => {
                let rgba = other.into_rgba8();
                rgba.as_chunks::<4>().0.iter().map(|px| px[0]).collect()
            }
        }
    }

    fn into_luma_a8(self) -> Vec<u8> {
        match self {
            Self::LumaA8(data) => data,
            Self::LumaA16U16(data) => data.into_iter().map(u16_to_u8_rounded).collect(),
            Self::LumaA16Bytes(data) => ne_u16_bytes_to_u8(data),
            other => {
                let luma = other.into_luma8();
                let mut out = Vec::with_capacity(luma.len() * 2);
                for y in luma {
                    out.push(y);
                    out.push(255);
                }
                out
            }
        }
    }

    /// Move an 8-bit buffer with zero copying, or round 16-bit samples via `(v + 128) / 257`.
    fn into_rgba8(self) -> Vec<u8> {
        match self {
            Self::Rgba8(data) => data,
            Self::Rgba16U16(data) => data.into_iter().map(u16_to_u8_rounded).collect(),
            Self::Rgba16Bytes(data) => ne_u16_bytes_to_u8(data),
            Self::Luma8(data) => {
                let mut out = Vec::with_capacity(data.len() * 4);
                for y in data {
                    out.extend_from_slice(&[y, y, y, 255]);
                }
                out
            }
            Self::LumaA8(data) => {
                let mut out = Vec::with_capacity(data.len() * 2);
                for px in data.as_chunks::<2>().0 {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                out
            }
            Self::Luma16U16(data) => {
                let mut out = Vec::with_capacity(data.len() * 4);
                for v in data {
                    let y = u16_to_u8_rounded(v);
                    out.extend_from_slice(&[y, y, y, 255]);
                }
                out
            }
            Self::Luma16Bytes(data) => Self::Luma8(ne_u16_bytes_to_u8(data)).into_rgba8(),
            Self::LumaA16U16(data) => {
                let la8: Vec<u8> = data.into_iter().map(u16_to_u8_rounded).collect();
                Self::LumaA8(la8).into_rgba8()
            }
            Self::LumaA16Bytes(data) => Self::LumaA8(ne_u16_bytes_to_u8(data)).into_rgba8(),
        }
    }
}

fn flatten_luma_a_on_white(la: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(la.len() / 2);
    for px in la.as_chunks::<2>().0 {
        let a = u16::from(px[1]);
        let inv = 255 - a;
        let mixed = (u16::from(px[0]) * a + 255 * inv) / 255;
        out.push(mixed as u8);
    }
    out
}

fn encode_format(
    pixels: Pixels,
    width: u32,
    height: u32,
    format: ImageFormat,
    options: &OptimizeOptions,
    icc: Option<Vec<u8>>,
    png_color_chunks: &[([u8; 4], Vec<u8>)],
) -> Result<Vec<u8>, Error> {
    match format {
        ImageFormat::Png => {
            let is_gray = pixels.is_gray();
            let mut buf = Vec::new();
            let mut encoder = PngEncoder::new(&mut buf);
            let mut wrote_icc = false;
            if let Some(icc) = icc {
                if icc_compatible_with(&icc, is_gray) && encoder.set_icc_profile(icc).is_ok() {
                    wrote_icc = true;
                }
            }
            let (raw, color) = pixels.as_png_bytes();
            encoder.write_image(raw, width, height, color)?;
            drop(pixels);
            if !wrote_icc && !png_color_chunks.is_empty() {
                insert_png_chunks_after_ihdr(&mut buf, png_color_chunks);
            }
            optimize_png_bytes(&buf, options)
        }
        ImageFormat::Jpeg => {
            if pixels.is_gray() {
                let luma = pixels.into_luma8();
                let icc = icc.filter(|b| icc_compatible_with(b, true));
                encode_jpeg_luma(&luma, width, height, options.jpeg_quality, icc)
            } else {
                let rgba = pixels.into_rgba8();
                let rgb = flatten_on_white(&rgba);
                drop(rgba);
                let icc = icc.filter(|b| icc_compatible_with(b, false));
                encode_jpeg_rgb(&rgb, width, height, options.jpeg_quality, icc)
            }
        }
        ImageFormat::Webp => {
            let rgba = pixels.into_rgba8();
            let bytes = encode_webp(&rgba, width, height, f32::from(options.webp_quality))?;
            drop(rgba);
            let icc = icc.filter(|b| icc_compatible_with(b, false));
            Ok(match icc {
                Some(icc) => embed_webp_icc(&bytes, &icc, width, height).unwrap_or(bytes),
                None => bytes,
            })
        }
        ImageFormat::Avif => {
            let rgba = pixels.into_rgba8();
            encode_avif(
                &rgba,
                width,
                height,
                options.avif_quality,
                options.avif_threads,
            )
        }
        ImageFormat::Gif | ImageFormat::Bmp | ImageFormat::Tiff => {
            Err(Error::ReencodeUnsupported(format))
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

fn encode_jpeg_rgb(
    rgb: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    icc: Option<Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    if let Some(icc) = icc {
        let _ = encoder.set_icc_profile(icc);
    }
    encoder.write_image(rgb, width, height, ExtendedColorType::Rgb8)?;
    Ok(buf)
}

fn encode_jpeg_luma(
    luma: &[u8],
    width: u32,
    height: u32,
    quality: u8,
    icc: Option<Vec<u8>>,
) -> Result<Vec<u8>, Error> {
    let mut buf = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    if let Some(icc) = icc {
        let _ = encoder.set_icc_profile(icc);
    }
    encoder.write_image(luma, width, height, ExtendedColorType::L8)?;
    Ok(buf)
}

fn encode_webp(rgba: &[u8], width: u32, height: u32, quality: f32) -> Result<Vec<u8>, Error> {
    if width == 0 || height == 0 || width > WEBP_MAX_DIMENSION || height > WEBP_MAX_DIMENSION {
        return Err(Error::FormatOutputTooLarge {
            format: ImageFormat::Webp,
            max_edge: WEBP_MAX_DIMENSION,
        });
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(4))
        .ok_or(Error::InvalidWebpBuffer)?;
    if rgba.len() < expected {
        return Err(Error::InvalidWebpBuffer);
    }
    let encoder = webp::Encoder::from_rgba(rgba, width, height);
    let memory = encoder
        .encode_simple(false, quality.clamp(1.0, 100.0))
        .map_err(|err| Error::Message(format!("WebP encode failed: {err:?}")))?;
    Ok(memory.to_vec())
}

/// Add or replace an ICCP chunk in a WebP file, converting a simple (`VP8 ` / `VP8L`)
/// file to the extended `VP8X` layout when needed. Returns `None` when the
/// container is not one this function understands.
pub fn embed_webp_icc(webp: &[u8], icc: &[u8], width: u32, height: u32) -> Option<Vec<u8>> {
    if webp.len() < 20 || &webp[0..4] != b"RIFF" || &webp[8..12] != b"WEBP" {
        return None;
    }
    let riff_size = u32::from_le_bytes([webp[4], webp[5], webp[6], webp[7]]) as usize;
    let container_end = 8usize.checked_add(riff_size)?;
    if riff_size < 12 || container_end > webp.len() {
        return None;
    }
    let body = &webp[12..container_end];
    let chunk = |name: &[u8; 4], data: &[u8]| -> Option<Vec<u8>> {
        let len = u32::try_from(data.len()).ok()?;
        let mut out = Vec::with_capacity(data.len() + 9);
        out.extend_from_slice(name);
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(data);
        if data.len() % 2 == 1 {
            out.push(0);
        }
        Some(out)
    };
    let mut payload = Vec::new();
    match &body[0..4] {
        b"VP8X" => {
            if body.len() < 18 {
                return None;
            }
            let vp8x_size = u32::from_le_bytes([body[4], body[5], body[6], body[7]]) as usize;
            let vp8x_end = 8usize.checked_add(vp8x_size)?;
            if vp8x_size < 10 || vp8x_end > body.len() {
                return None;
            }
            let mut vp8x_data = body[8..vp8x_end].to_vec();
            vp8x_data[0] |= 0x20; // ICC flag
            payload.extend(chunk(b"VP8X", &vp8x_data)?);
            payload.extend(chunk(b"ICCP", icc)?);
            // Copy remaining chunks while replacing any pre-existing ICCP chunk.
            let mut pos = if vp8x_size % 2 == 1 && vp8x_end < body.len() {
                vp8x_end + 1
            } else {
                vp8x_end
            };
            while pos < body.len() {
                let header_end = pos.checked_add(8)?;
                if header_end > body.len() {
                    return None;
                }
                let fourcc: [u8; 4] = body[pos..pos + 4].try_into().ok()?;
                let chunk_size = u32::from_le_bytes([
                    body[pos + 4],
                    body[pos + 5],
                    body[pos + 6],
                    body[pos + 7],
                ]) as usize;
                let data_end = header_end.checked_add(chunk_size)?;
                if data_end > body.len() {
                    return None;
                }
                pos = if chunk_size % 2 == 1 && data_end < body.len() {
                    data_end + 1
                } else {
                    data_end
                };
                if &fourcc != b"ICCP" {
                    payload.extend(chunk(&fourcc, &body[header_end..data_end])?);
                }
            }
        }
        kind @ (b"VP8 " | b"VP8L") => {
            let alpha = kind == b"VP8L" && body.len() > 12 && body[12] & 0x10 != 0;
            let mut header = vec![0u8; 10];
            header[0] = 0x20 | if alpha { 0x10 } else { 0 };
            let w = width.checked_sub(1)?;
            let h = height.checked_sub(1)?;
            if w >= (1 << 24) || h >= (1 << 24) {
                return None;
            }
            header[4..7].copy_from_slice(&w.to_le_bytes()[..3]);
            header[7..10].copy_from_slice(&h.to_le_bytes()[..3]);
            payload.extend(chunk(b"VP8X", &header)?);
            payload.extend(chunk(b"ICCP", icc)?);
            payload.extend_from_slice(body);
        }
        _ => return None,
    }
    let new_riff_size = u32::try_from(payload.len().checked_add(4)?).ok()?;
    let mut out = Vec::with_capacity(payload.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&new_riff_size.to_le_bytes());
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

/// Extract a non-default EXIF orientation (2..=8) from a WebP `EXIF` chunk,
/// accepting either the RFC 9649 raw TIFF payload or an `Exif\0\0`-prefixed one.
fn extract_webp_exif_orientation(data: &[u8]) -> Option<u8> {
    Orientation::from_exif_chunk(data)
        .or_else(|| {
            data.strip_prefix(b"Exif\0\0")
                .and_then(Orientation::from_exif_chunk)
        })
        .map(Orientation::to_exif)
        .filter(|&o| o > 1)
}

/// Losslessly strip `EXIF` and `XMP ` RIFF chunks from a WebP container while
/// preserving `VP8 `, `VP8L`, `ALPH`, `ICCP`, `ANIM`, `ANMF`, and any
/// non-default EXIF orientation (`0x0112` > 1, replaced with a minimal TIFF
/// `EXIF` chunk), updating `VP8X` EXIF (`0x08`) / XMP (`0x04`) flag bits and
/// the top-level RIFF payload size.
pub fn strip_webp_metadata(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    if bytes.len() < 20 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return Err(Error::CorruptWebp);
    }
    let riff_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]) as usize;
    let container_end = 8usize.checked_add(riff_size).ok_or(Error::CorruptWebp)?;
    if riff_size < 12 || container_end > bytes.len() {
        return Err(Error::CorruptWebp);
    }

    let mut payload = Vec::with_capacity(riff_size.saturating_sub(4));
    let mut changed = false;
    let mut has_image_chunk = false;
    let mut vp8x_pos: Option<usize> = None;
    let mut vp8x_orig_flags = 0u8;
    let mut orientation: Option<u8> = None;
    let mut exif_count = 0usize;
    let mut first_exif: Option<&[u8]> = None;
    let mut pos = 12usize;

    let push_riff_chunk = |dst: &mut Vec<u8>, fourcc: &[u8; 4], data: &[u8]| {
        dst.extend_from_slice(fourcc);
        dst.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dst.extend_from_slice(data);
        if data.len() % 2 == 1 {
            dst.push(0);
        }
    };

    while pos < container_end {
        let header_end = pos.checked_add(8).ok_or(Error::CorruptWebp)?;
        if header_end > container_end {
            return Err(Error::CorruptWebp);
        }
        let mut fourcc = [0u8; 4];
        fourcc.copy_from_slice(&bytes[pos..pos + 4]);
        let chunk_size = u32::from_le_bytes([
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ]) as usize;
        let data_end = header_end
            .checked_add(chunk_size)
            .ok_or(Error::CorruptWebp)?;
        if data_end > container_end {
            return Err(Error::CorruptWebp);
        }
        let data = &bytes[header_end..data_end];
        pos = if chunk_size % 2 == 1 && data_end < container_end {
            data_end + 1
        } else {
            data_end
        };

        match &fourcc {
            b"XMP " => {
                changed = true;
            }
            b"EXIF" => {
                exif_count += 1;
                if first_exif.is_none() {
                    first_exif = Some(data);
                }
                if orientation.is_none() {
                    orientation = extract_webp_exif_orientation(data);
                }
            }
            b"VP8X" => {
                if data.len() < 10 {
                    return Err(Error::CorruptWebp);
                }
                if vp8x_pos.is_none() {
                    vp8x_pos = Some(payload.len());
                    vp8x_orig_flags = data[0];
                }
                push_riff_chunk(&mut payload, &fourcc, data);
            }
            other => {
                if matches!(other, b"VP8 " | b"VP8L" | b"ANMF") {
                    has_image_chunk = true;
                }
                push_riff_chunk(&mut payload, &fourcc, data);
            }
        }
    }

    if !has_image_chunk {
        return Err(Error::CorruptWebp);
    }

    let minimal_exif = orientation
        .filter(|_| vp8x_pos.is_some())
        .map(minimal_exif_tiff);
    if let Some(ref exif_bytes) = minimal_exif {
        if exif_count != 1 || first_exif != Some(exif_bytes.as_slice()) {
            changed = true;
        }
        push_riff_chunk(&mut payload, b"EXIF", exif_bytes);
    } else if exif_count > 0 {
        changed = true;
    }

    if let Some(vp8x_offset) = vp8x_pos {
        let desired_flags = if minimal_exif.is_some() {
            (vp8x_orig_flags & !0x04) | 0x08
        } else {
            vp8x_orig_flags & !(0x08 | 0x04)
        };
        if desired_flags != vp8x_orig_flags {
            payload[vp8x_offset + 8] = desired_flags;
            changed = true;
        }
    }

    if !changed {
        return Ok(bytes.to_vec());
    }

    let new_riff_size = payload
        .len()
        .checked_add(4)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or(Error::TooLarge)?;
    let mut out = Vec::with_capacity(payload.len() + 12);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&new_riff_size.to_le_bytes());
    out.extend_from_slice(b"WEBP");
    out.extend_from_slice(&payload);
    Ok(out)
}

/// Remove JPEG metadata segments without touching the compressed scan data.
///
/// - `StripMode::Safe`: keeps `JFIF\0` (`APP0` 14-byte density/aspect header,
///   stripping any embedded thumbnail), non-default EXIF orientation, `ICC_PROFILE\0`
///   (`APP2`), and `Adobe` (`APP14`); drops EXIF/XMP/IPTC/COM and vendor tags.
/// - `StripMode::All`: strips everything non-color (including `APP0`), keeping only
///   non-default EXIF orientation, `ICC_PROFILE\0` (`APP2`), and `Adobe` (`APP14`).
///
/// Per the Exif specification, `minimal_exif_segment` (`APP1`) is emitted immediately
/// after `SOI` (and after `JFIF` `APP0` when kept), strictly before `DQT`/`SOF`/`DHT`.
pub fn strip_jpeg_metadata(bytes: &[u8], strip: StripMode) -> Result<Vec<u8>, Error> {
    if strip == StripMode::None {
        return Ok(bytes.to_vec());
    }
    if !bytes.starts_with(&[0xFF, 0xD8]) {
        return Err(Error::CorruptJpeg);
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&[0xFF, 0xD8]);
    let mut orientation: Option<u8> = None;
    let mut jfif_segments: Vec<Cow<'_, [u8]>> = Vec::new();
    let mut color_app_segments: Vec<&[u8]> = Vec::new();
    let mut table_frame_segments: Vec<&[u8]> = Vec::new();
    let mut flushed_headers = false;
    let mut pos = 2;
    loop {
        // Fill bytes before a marker are allowed.
        while bytes.get(pos) == Some(&0xFF) && bytes.get(pos + 1) == Some(&0xFF) {
            pos += 1;
        }
        let (Some(&0xFF), Some(&marker)) = (bytes.get(pos), bytes.get(pos + 1)) else {
            return Err(Error::CorruptJpeg);
        };
        if marker == 0xD9 {
            if !flushed_headers {
                for segment in jfif_segments.drain(..) {
                    out.extend_from_slice(&segment);
                }
                if let Some(exif) = orientation.filter(|o| *o > 1).map(minimal_exif_segment) {
                    out.extend_from_slice(&exif);
                }
                for segment in color_app_segments.drain(..) {
                    out.extend_from_slice(segment);
                }
                for segment in table_frame_segments.drain(..) {
                    out.extend_from_slice(segment);
                }
            }
            out.extend_from_slice(&[0xFF, 0xD9]);
            return Ok(out);
        }
        if marker == 0xDA {
            // Start of scan: flush header segments once in Exif-compliant order
            // (`SOI` -> `JFIF APP0` -> `Exif APP1` -> `ICC/Adobe` -> `DQT/SOF/DHT`),
            // copy this scan's SOS header and entropy-coded bytes, then continue
            // filtering inter-scan markers in progressive JPEGs.
            if !flushed_headers {
                for segment in jfif_segments.drain(..) {
                    out.extend_from_slice(&segment);
                }
                if let Some(exif) = orientation.filter(|o| *o > 1).map(minimal_exif_segment) {
                    out.extend_from_slice(&exif);
                }
                for segment in color_app_segments.drain(..) {
                    out.extend_from_slice(segment);
                }
                for segment in table_frame_segments.drain(..) {
                    out.extend_from_slice(segment);
                }
                flushed_headers = true;
            }
            let len = bytes
                .get(pos + 2..pos + 4)
                .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
                .ok_or(Error::CorruptJpeg)?;
            let sos_end = pos
                .checked_add(2)
                .and_then(|p| p.checked_add(len))
                .ok_or(Error::CorruptJpeg)?;
            if len < 2 || sos_end > bytes.len() {
                return Err(Error::CorruptJpeg);
            }
            out.extend_from_slice(&bytes[pos..sos_end]);
            let ecs_start = sos_end;
            let mut scan = ecs_start;
            let next_pos = loop {
                let Some(rel) = bytes[scan..].iter().position(|&b| b == 0xFF) else {
                    return Err(Error::CorruptJpeg);
                };
                let ff_pos = scan + rel;
                if bytes.get(ff_pos + 1) == Some(&0x00) {
                    // Byte-stuffed literal 0xFF inside entropy-coded data.
                    scan = ff_pos + 2;
                    continue;
                }
                let mut after_ff = ff_pos + 1;
                while bytes.get(after_ff) == Some(&0xFF) {
                    after_ff += 1;
                }
                let Some(&next_marker) = bytes.get(after_ff) else {
                    return Err(Error::CorruptJpeg);
                };
                if (0xD0..=0xD7).contains(&next_marker) {
                    // RST0..RST7 restart marker inside entropy-coded data.
                    scan = after_ff + 1;
                    continue;
                }
                out.extend_from_slice(&bytes[ecs_start..ff_pos]);
                break after_ff - 1;
            };
            pos = next_pos;
            continue;
        }
        if (0xD0..=0xD7).contains(&marker) || marker == 0x01 {
            if flushed_headers {
                out.extend_from_slice(&bytes[pos..pos + 2]);
            } else {
                table_frame_segments.push(&bytes[pos..pos + 2]);
            }
            pos += 2;
            continue;
        }
        let len = bytes
            .get(pos + 2..pos + 4)
            .map(|b| u16::from_be_bytes([b[0], b[1]]) as usize)
            .ok_or(Error::CorruptJpeg)?;
        let end = pos
            .checked_add(2)
            .and_then(|p| p.checked_add(len))
            .ok_or(Error::CorruptJpeg)?;
        if len < 2 || end > bytes.len() {
            return Err(Error::CorruptJpeg);
        }
        let segment = &bytes[pos..end];
        let data = &bytes[pos + 4..end];
        match marker {
            0xE0 => {
                if !flushed_headers
                    && strip == StripMode::Safe
                    && data.starts_with(b"JFIF\0")
                    && data.len() >= 14
                {
                    if data.len() == 14 && data[12] == 0 && data[13] == 0 {
                        jfif_segments.push(Cow::Borrowed(segment));
                    } else {
                        // Keep the 14-byte JFIF density/aspect header, drop embedded thumbnail.
                        let mut clean = Vec::with_capacity(18);
                        clean.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x10]);
                        clean.extend_from_slice(&data[..12]);
                        clean.extend_from_slice(&[0, 0]);
                        jfif_segments.push(Cow::Owned(clean));
                    }
                }
            }
            0xE1 => {
                if !flushed_headers {
                    if let Some(tiff) = data.strip_prefix(b"Exif\0\0") {
                        if orientation.is_none() {
                            orientation = Orientation::from_exif_chunk(tiff).map(|o| o.to_exif());
                        }
                    }
                }
            }
            0xE2 => {
                if data.starts_with(b"ICC_PROFILE\0") {
                    if flushed_headers {
                        out.extend_from_slice(segment);
                    } else {
                        color_app_segments.push(segment);
                    }
                }
            }
            0xEE => {
                if data.starts_with(b"Adobe") {
                    if flushed_headers {
                        out.extend_from_slice(segment);
                    } else {
                        color_app_segments.push(segment);
                    }
                }
            }
            0xE3..=0xED | 0xEF | 0xFE => {}
            _ => {
                if flushed_headers {
                    out.extend_from_slice(segment);
                } else {
                    table_frame_segments.push(segment);
                }
            }
        }
        pos = end;
    }
}

/// A minimal big-endian TIFF IFD containing only one entry: Orientation.
fn minimal_exif_tiff(orientation: u8) -> Vec<u8> {
    let mut tiff = Vec::with_capacity(26);
    tiff.extend_from_slice(b"MM\0\x2A");
    tiff.extend_from_slice(&8u32.to_be_bytes()); // IFD0 offset
    tiff.extend_from_slice(&1u16.to_be_bytes()); // one entry
    tiff.extend_from_slice(&0x0112u16.to_be_bytes()); // Orientation
    tiff.extend_from_slice(&3u16.to_be_bytes()); // SHORT
    tiff.extend_from_slice(&1u32.to_be_bytes()); // count
    tiff.extend_from_slice(&u16::from(orientation).to_be_bytes());
    tiff.extend_from_slice(&[0, 0]); // value padding
    tiff.extend_from_slice(&0u32.to_be_bytes()); // no next IFD
    tiff
}

/// An APP1 segment holding a one-entry EXIF IFD: Orientation.
fn minimal_exif_segment(orientation: u8) -> Vec<u8> {
    let mut data = b"Exif\0\0".to_vec();
    data.extend(minimal_exif_tiff(orientation));
    let mut segment = vec![0xFF, 0xE1];
    segment.extend_from_slice(&((data.len() + 2) as u16).to_be_bytes());
    segment.extend(data);
    segment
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

fn extract_png_exif_orientation(bytes: &[u8]) -> Option<u8> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return None;
    }
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let data_end = data_start.checked_add(len)?;
        let next = data_end.checked_add(4)?;
        if next > bytes.len() {
            return None;
        }
        if kind == b"eXIf" {
            if let Some(orient) = extract_webp_exif_orientation(&bytes[data_start..data_end]) {
                return Some(orient);
            }
        }
        if kind == b"IEND" {
            break;
        }
        pos = next;
    }
    None
}

fn extract_png_color_chunks(bytes: &[u8]) -> Vec<([u8; 4], Vec<u8>)> {
    let mut out = Vec::new();
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return out;
    }
    let mut pos = 8usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let mut kind = [0u8; 4];
        kind.copy_from_slice(&bytes[pos + 4..pos + 8]);
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        let Some(next) = data_end.checked_add(4) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        if matches!(&kind, b"sRGB" | b"cICP" | b"gAMA" | b"cHRM") {
            out.push((kind, bytes[data_start..data_end].to_vec()));
        }
        if &kind == b"IEND" {
            break;
        }
        pos = next;
    }
    out
}

fn insert_png_chunks_after_ihdr(png: &mut Vec<u8>, chunks: &[([u8; 4], Vec<u8>)]) {
    if chunks.is_empty() || !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() < 33 {
        return;
    }
    let ihdr_len = u32::from_be_bytes([png[8], png[9], png[10], png[11]]) as usize;
    let insert_at = 8usize
        .saturating_add(4)
        .saturating_add(4)
        .saturating_add(ihdr_len)
        .saturating_add(4);
    if insert_at > png.len() {
        return;
    }
    let mut encoded = Vec::new();
    for (kind, data) in chunks {
        let Ok(len) = u32::try_from(data.len()) else {
            continue;
        };
        encoded.extend_from_slice(&len.to_be_bytes());
        let crc_start = encoded.len();
        encoded.extend_from_slice(kind);
        encoded.extend_from_slice(data);
        let crc = png_crc32(&encoded[crc_start..]);
        encoded.extend_from_slice(&crc.to_be_bytes());
    }
    png.splice(insert_at..insert_at, encoded);
}

fn png_has_strippable_metadata(bytes: &[u8], strip: StripMode) -> bool {
    if strip == StripMode::None || !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return false;
    }
    let mut pos = 8usize;
    let mut exif_count = 0usize;
    while pos + 12 <= bytes.len() {
        let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]])
            as usize;
        let kind = &bytes[pos + 4..pos + 8];
        let data_start = pos + 8;
        let Some(data_end) = data_start.checked_add(len) else {
            break;
        };
        let Some(next) = data_end.checked_add(4) else {
            break;
        };
        if next > bytes.len() {
            break;
        }
        let kept = match kind {
            b"IHDR" | b"PLTE" | b"IDAT" | b"IEND" | b"tRNS" | b"iCCP" | b"sRGB" | b"cICP"
            | b"gAMA" | b"cHRM" | b"acTL" | b"fcTL" | b"fdAT" | b"pHYs" => true,
            b"bKGD" | b"sBIT" | b"hIST" | b"sPLT" => strip == StripMode::Safe,
            b"eXIf" => {
                exif_count += 1;
                let data = &bytes[data_start..data_end];
                let minimal = extract_webp_exif_orientation(data).map(minimal_exif_tiff);
                exif_count == 1 && minimal.as_deref() == Some(data)
            }
            _ => false,
        };
        if !kept {
            return true;
        }
        if kind == b"IEND" {
            break;
        }
        pos = next;
    }
    false
}

pub fn optimize_png_bytes(data: &[u8], options: &OptimizeOptions) -> Result<Vec<u8>, Error> {
    let preserved_orientation = if options.strip != StripMode::None {
        extract_png_exif_orientation(data)
    } else {
        None
    };
    let mut oxipng_opts = oxipng::Options::from_preset(options.compression_level.clamp(1, 6));
    oxipng_opts.optimize_alpha = options.optimize_alpha;
    oxipng_opts.fix_errors = false;
    // Always return the candidate bytes. `keep_original_if_bigger` decides later.
    oxipng_opts.force = true;
    oxipng_opts.strip = match options.strip {
        StripMode::None => oxipng::StripChunks::None,
        // "Safe" strips private/text/EXIF/time metadata while keeping all color,
        // DPI, animation, and non-sensitive rendering hint chunks (`bKGD`/`sBIT`/`hIST`/`sPLT`).
        StripMode::Safe => oxipng::StripChunks::Keep(oxipng::indexset! {
            *b"iCCP", *b"sRGB", *b"cICP", *b"gAMA", *b"cHRM",
            *b"acTL", *b"fcTL", *b"fdAT", *b"pHYs",
            *b"bKGD", *b"sBIT", *b"hIST", *b"sPLT",
        }),
        // "All" is a strict subset of "Safe": it strips rendering hint chunks too,
        // while still keeping chunks that control color rendering, pixel aspect/DPI,
        // and APNG animation frames (`acTL`/`fcTL`/`fdAT`), so wide-gamut PNGs do not
        // shift and animated PNGs are never flattened into static single-frame PNGs.
        StripMode::All => oxipng::StripChunks::Keep(oxipng::indexset! {
            *b"iCCP", *b"sRGB", *b"cICP", *b"gAMA", *b"cHRM",
            *b"acTL", *b"fcTL", *b"fdAT", *b"pHYs",
        }),
    };
    oxipng_opts.interlace = Some(matches!(options.interlace, InterlaceMode::Adam7));
    if options.zopfli {
        oxipng_opts.deflater = oxipng::Deflater::Zopfli(oxipng::ZopfliOptions::default());
    }
    let mut optimized = oxipng::optimize_from_memory(data, &oxipng_opts)?;
    if let Some(orient) = preserved_orientation {
        insert_png_chunks_after_ihdr(&mut optimized, &[(*b"eXIf", minimal_exif_tiff(orient))]);
    }
    Ok(optimized)
}

fn validate_output_size(width: u32, height: u32) -> Result<(), Error> {
    if width == 0
        || height == 0
        || width > MAX_EDGE
        || height > MAX_EDGE
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(Error::OutputTooLarge);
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
    type Wrap = fn(Vec<u8>) -> Pixels;
    let (pixel_type, wrap): (PixelType, Wrap) = match &src {
        Pixels::Luma8(_) => (PixelType::U8, Pixels::Luma8),
        Pixels::LumaA8(_) => (PixelType::U8x2, Pixels::LumaA8),
        Pixels::Luma16U16(_) | Pixels::Luma16Bytes(_) => (PixelType::U16, Pixels::Luma16Bytes),
        Pixels::LumaA16U16(_) | Pixels::LumaA16Bytes(_) => (PixelType::U16x2, Pixels::LumaA16Bytes),
        Pixels::Rgba8(_) => (PixelType::U8x4, Pixels::Rgba8),
        Pixels::Rgba16U16(_) | Pixels::Rgba16Bytes(_) => (PixelType::U16x4, Pixels::Rgba16Bytes),
    };
    let raw_bytes: &[u8] = match &src {
        Pixels::Luma8(data) | Pixels::LumaA8(data) | Pixels::Rgba8(data) => data.as_slice(),
        Pixels::Luma16U16(data) | Pixels::LumaA16U16(data) | Pixels::Rgba16U16(data) => {
            EncodableLayout::as_bytes(data.as_slice())
        }
        Pixels::Luma16Bytes(data) | Pixels::LumaA16Bytes(data) | Pixels::Rgba16Bytes(data) => {
            data.as_slice()
        }
    };
    let src_image = ImageRef::new(width, height, raw_bytes, pixel_type)
        .map_err(|err| Error::Resize(format!("{err:?}")))?;
    let mut dst_image = Image::new(target_w, target_h, pixel_type);
    let mut resizer = Resizer::new();
    resizer
        .resize(&src_image, &mut dst_image, None)
        .map_err(|err| Error::Resize(format!("{err:?}")))?;
    drop(src);
    Ok(wrap(dst_image.into_vec()))
}

/// True when `a` and `b` refer to the same filesystem path, accounting for
/// symlinks, relative segments, non-existent leaf targets, and case-insensitive
/// filesystems (macOS / Windows).
pub fn paths_equal(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    if let (Ok(ca), Ok(cb)) = (fs::canonicalize(a), fs::canonicalize(b)) {
        return ca == cb;
    }
    let ra = resolve_path_for_key(a);
    let rb = resolve_path_for_key(b);
    if ra == rb {
        return true;
    }
    // If one side exists on disk and the other does not, their canonical forms
    // already reflect the host filesystem's case/normalization rules; only apply
    // conservative case folding when neither resolved path exists on disk.
    if ra.exists() || rb.exists() {
        return false;
    }
    case_normalized(ra) == case_normalized(rb)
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
    atomic_write_checked(dest, bytes, replace, || Ok(()))
}

fn atomic_write_checked(
    dest: &Path,
    bytes: &[u8],
    replace: bool,
    verify: impl Fn() -> Result<(), Error>,
) -> Result<(), Error> {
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
        persist_temp(tmp, dest, verify)
    } else {
        verify()?;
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
fn persist_temp(
    tmp: tempfile::NamedTempFile,
    dest: &Path,
    verify: impl Fn() -> Result<(), Error>,
) -> Result<(), Error> {
    #[cfg(windows)]
    {
        use std::io::ErrorKind;
        use std::time::Duration;

        let mut tmp = tmp;
        for attempt in 0..20 {
            verify()?;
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
        verify()?;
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

    #[test]
    fn shared_session_resolves_each_protected_source_once_and_stops_on_cancel() {
        let paths: Arc<[PathBuf]> = (0..1000)
            .map(|i| PathBuf::from(format!("{i}.png")))
            .collect();
        let items: Vec<_> = paths
            .iter()
            .enumerate()
            .map(|(i, path)| {
                let mut item = BatchItem::new(i as u64, path.clone());
                item.protected_sources = paths.clone();
                item
            })
            .collect();
        let cancel = AtomicBool::new(false);
        let mut calls = 0;
        let keys = protected_source_keys(&items, &cancel, |path| {
            calls += 1;
            path.to_owned()
        })
        .unwrap();
        assert_eq!(keys.len(), 1000);
        assert_eq!(calls, 1000);
        let mut calls = 0;
        assert!(protected_source_keys(&items, &cancel, |path| {
            calls += 1;
            cancel.store(true, Ordering::Relaxed);
            path.to_owned()
        })
        .is_none());
        assert_eq!(calls, 1);
    }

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

    #[test]
    fn pixels_zero_copy_rgba8_and_rounded_rgba16_conversion() {
        let buf = vec![10u8, 20, 30, 255];
        let ptr = buf.as_ptr();
        let moved = Pixels::Rgba8(buf).into_rgba8();
        assert_eq!(moved.as_ptr(), ptr, "Rgba8 must move without reallocating");

        let samples = vec![0u16, 255, 257, 32_896, 65_535];
        assert_eq!(
            Pixels::Rgba16U16(samples.clone()).into_rgba8(),
            vec![0, 1, 1, 128, 255]
        );
        let ne_bytes: Vec<u8> = samples.into_iter().flat_map(u16::to_ne_bytes).collect();
        assert_eq!(
            Pixels::Rgba16Bytes(ne_bytes).into_rgba8(),
            vec![0, 1, 1, 128, 255]
        );
    }

    #[test]
    fn memory_budget_caps_concurrency_and_never_deadlocks_oversized_item() {
        use std::sync::atomic::AtomicUsize;

        let budget = Arc::new(MemoryBudget::new(100));
        // A single item larger than the total cap must still proceed when *used == 0.
        let huge = budget.acquire(250, None).unwrap();
        let cancel = Arc::new(AtomicBool::new(false));
        let budget_waiter = budget.clone();
        let cancel_waiter = cancel.clone();
        let waiter =
            std::thread::spawn(move || budget_waiter.acquire(10, Some(&cancel_waiter)).map(drop));
        std::thread::sleep(Duration::from_millis(20));
        cancel.store(true, Ordering::Release);
        assert!(matches!(waiter.join().unwrap(), Err(Error::Cancelled)));
        drop(huge);

        // Concurrent permits stay bounded by `cap`.
        let budget = Arc::new(MemoryBudget::new(120));
        let active = Arc::new(AtomicUsize::new(0));
        let peak = Arc::new(AtomicUsize::new(0));
        let handles: Vec<_> = (0..4)
            .map(|_| {
                let budget = budget.clone();
                let active = active.clone();
                let peak = peak.clone();
                std::thread::spawn(move || {
                    let _permit = budget.acquire(60, None).unwrap();
                    let now = active.fetch_add(1, Ordering::SeqCst) + 1;
                    peak.fetch_max(now, Ordering::SeqCst);
                    std::thread::sleep(Duration::from_millis(25));
                    active.fetch_sub(1, Ordering::SeqCst);
                })
            })
            .collect();
        for h in handles {
            h.join().unwrap();
        }
        assert!(peak.load(Ordering::SeqCst) <= 2);
    }
}
