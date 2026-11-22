//! Background event bridge. No UI types cross the worker boundary.
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

use ghostie_core::{
    run_batch, BatchItem, ImageFormat, JobEvent, OptimizeOptions, MAX_EDGE, MAX_PIXELS,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

pub const MAX_CLIPBOARD_BYTES: u64 = 48 * 1024 * 1024;
const THUMB_MAX_FILE_BYTES: u64 = 80 * 1024 * 1024;
const THUMB_MAX_PIXELS: u64 = 40_000_000;

#[derive(Debug, Clone)]
pub struct HeaderProbe {
    pub file_size: u64,
    pub dimensions: Option<(u32, u32)>,
    pub format: Option<ImageFormat>,
}

/// Fast Phase-1 header probe without decoding pixel data or generating a thumbnail.
pub fn probe_header(path: &Path) -> HeaderProbe {
    let file_size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let mut header = [0u8; 64];
    let format = std::fs::File::open(path)
        .ok()
        .and_then(|mut file| file.read(&mut header).ok())
        .and_then(|len| ghostie_core::sniff_format(&header[..len], path))
        .or_else(|| ImageFormat::from_path(path));
    let dimensions = image::image_dimensions(path).ok();
    HeaderProbe {
        file_size,
        dimensions,
        format,
    }
}

pub fn should_generate_thumbnail(probe: &HeaderProbe) -> bool {
    probe.file_size > 0
        && probe.file_size <= THUMB_MAX_FILE_BYTES
        && probe
            .dimensions
            .is_some_and(|(w, h)| u64::from(w) * u64::from(h) <= THUMB_MAX_PIXELS)
}

pub fn generate_thumbnail_url(path: &Path, id: u64, cache_dir: &Path) -> Option<String> {
    let png = ghostie_core::thumbnail_png(path, 72).ok()?;
    let thumb_path = cache_dir.join(format!("{id}.png"));
    std::fs::write(&thumb_path, png).ok()?;
    url::Url::from_file_path(thumb_path)
        .ok()
        .map(|u| u.to_string())
}

/// Dropping the engine-side receiver ends the relay and requests cancellation.
/// Encoding already in progress may still finish; no worker is joined on the UI.
pub fn start(
    items: Vec<BatchItem>,
    options: OptimizeOptions,
    cancel: Arc<AtomicBool>,
) -> UnboundedReceiver<JobEvent> {
    let (core_tx, core_rx) = mpsc::channel();
    let (ui_tx, ui_rx) = unbounded_channel();
    let worker_cancel = cancel.clone();
    std::thread::spawn(move || run_batch(items, options, worker_cancel, core_tx));
    std::thread::spawn(move || {
        for event in core_rx {
            if ui_tx.send(event).is_err() {
                cancel.store(true, Ordering::Relaxed);
                break;
            }
        }
    });
    ui_rx
}

pub fn file_url(value: &str) -> Option<PathBuf> {
    let parsed = url::Url::parse(value).ok()?;
    if parsed.scheme() != "file" {
        return None;
    }
    #[cfg(target_os = "macos")]
    if parsed.path().starts_with("/.file/id=") {
        return resolve_macos_file_reference_url(value);
    }
    parsed.to_file_path().ok()
}

pub fn file_urls(urls: Vec<String>) -> Result<Vec<PathBuf>, String> {
    urls.into_iter()
        .map(|value| file_url(&value).ok_or_else(|| format!("Invalid local file URL: {value}")))
        .collect()
}

#[cfg(target_os = "macos")]
fn resolve_macos_file_reference_url(value: &str) -> Option<PathBuf> {
    use std::ffi::{c_void, OsString};
    use std::os::unix::ffi::OsStringExt;
    use std::ptr;

    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFURLCreateWithBytes(
            allocator: *const c_void,
            url_bytes: *const u8,
            length: isize,
            encoding: u32,
            base_url: *const c_void,
        ) -> *const c_void;
        fn CFURLCreateFilePathURL(
            allocator: *const c_void,
            url: *const c_void,
            error: *mut *const c_void,
        ) -> *const c_void;
        fn CFURLGetFileSystemRepresentation(
            url: *const c_void,
            resolve_against_base: u8,
            buffer: *mut u8,
            max_buf_len: isize,
        ) -> u8;
        fn CFRelease(cf: *const c_void);
    }

    struct CfRef(*const c_void);
    impl Drop for CfRef {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { CFRelease(self.0) };
            }
        }
    }

    let raw = unsafe {
        CFURLCreateWithBytes(
            ptr::null(),
            value.as_ptr(),
            isize::try_from(value.len()).ok()?,
            K_CF_STRING_ENCODING_UTF8,
            ptr::null(),
        )
    };
    let url = CfRef(raw);
    if url.0.is_null() {
        return None;
    }

    let resolved = CfRef(unsafe { CFURLCreateFilePathURL(ptr::null(), url.0, ptr::null_mut()) });
    if resolved.0.is_null() {
        return None;
    }

    let mut buf = vec![0u8; 8192];
    let ok = unsafe {
        CFURLGetFileSystemRepresentation(
            resolved.0,
            1,
            buf.as_mut_ptr(),
            isize::try_from(buf.len()).ok()?,
        )
    };
    if ok == 0 {
        return None;
    }
    let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    buf.truncate(len);
    (!buf.is_empty()).then(|| PathBuf::from(OsString::from_vec(buf)))
}

/// Decode only local clipboard data with strict dimension/memory limits and
/// write a new source with no clobbering.
pub fn save_clipboard(
    uri: &str,
    options: &OptimizeOptions,
    millis: u128,
    serial: u64,
) -> Result<PathBuf, String> {
    use base64::Engine as _;
    let bytes =
        if let Some((header, data)) = uri.strip_prefix("data:").and_then(|s| s.split_once(',')) {
            if !header.starts_with("image/") || !header.ends_with(";base64") {
                return Err("Unsupported clipboard image encoding".into());
            }
            if (data.len() as u64) > (MAX_CLIPBOARD_BYTES * 4 / 3) + 16 {
                return Err("Clipboard image exceeds 48 MB".into());
            }
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(|e| e.to_string())?
        } else {
            let path = file_url(uri).ok_or("Clipboard image is not a local image")?;
            let meta = std::fs::metadata(&path).map_err(|e| e.to_string())?;
            if meta.len() > MAX_CLIPBOARD_BYTES {
                return Err("Clipboard image exceeds 48 MB".into());
            }
            std::fs::read(path).map_err(|e| e.to_string())?
        };
    if bytes.len() as u64 > MAX_CLIPBOARD_BYTES {
        return Err("Clipboard image exceeds 48 MB".into());
    }
    let mut reader = image::ImageReader::new(Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_EDGE);
    limits.max_image_height = Some(MAX_EDGE);
    limits.max_alloc = Some(MAX_PIXELS * 8);
    reader.limits(limits);

    let dynamic = reader.decode().map_err(|e| e.to_string())?;
    if u64::from(dynamic.width()) * u64::from(dynamic.height()) > MAX_PIXELS {
        return Err("Clipboard image dimensions exceed safety limit".into());
    }
    let decoded = dynamic.to_rgba8();
    let png = ghostie_core::encode_png_rgba(decoded.width(), decoded.height(), decoded.as_raw())
        .map_err(|e| e.to_string())?;
    let dir = ghostie_core::paste_directory(options);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(ghostie_core::paste_file_name(millis, serial));
    ghostie_core::atomic_write_mode(&path, &png, false).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls_decode_unicode_spaces_and_percent_without_accepting_remote_urls() {
        let path = std::env::temp_dir().join("幽灵 100%.png");
        let uri = url::Url::from_file_path(&path).unwrap().to_string();
        assert_eq!(file_urls(vec![uri]).unwrap(), vec![path]);
        assert!(file_urls(vec!["https://example.com/a.png".into()]).is_err());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn file_urls_resolve_macos_file_reference_urls_for_nested_folders() {
        use std::ffi::c_void;
        use std::os::unix::ffi::OsStrExt;
        use std::ptr;

        const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;

        #[link(name = "CoreFoundation", kind = "framework")]
        unsafe extern "C" {
            fn CFURLCreateFromFileSystemRepresentation(
                allocator: *const c_void,
                buffer: *const u8,
                buf_len: isize,
                is_directory: u8,
            ) -> *const c_void;
            fn CFURLCreateFileReferenceURL(
                allocator: *const c_void,
                url: *const c_void,
                error: *mut *const c_void,
            ) -> *const c_void;
            fn CFURLGetString(url: *const c_void) -> *const c_void;
            fn CFStringGetLength(the_string: *const c_void) -> isize;
            fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
            fn CFStringGetCString(
                the_string: *const c_void,
                buffer: *mut u8,
                buffer_size: isize,
                encoding: u32,
            ) -> u8;
            fn CFRelease(cf: *const c_void);
        }

        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a").join("b");
        std::fs::create_dir_all(&nested).unwrap();
        let img = nested.join("pic.png");
        let bytes = ghostie_core::encode_png_rgba(2, 2, &[255; 16]).unwrap();
        std::fs::write(&img, &bytes).unwrap();

        let raw_path = dir.path().as_os_str().as_bytes();
        let ref_url_str = unsafe {
            let fs_url = CFURLCreateFromFileSystemRepresentation(
                ptr::null(),
                raw_path.as_ptr(),
                raw_path.len() as isize,
                1,
            );
            assert!(!fs_url.is_null());
            let ref_url = CFURLCreateFileReferenceURL(ptr::null(), fs_url, ptr::null_mut());
            CFRelease(fs_url);
            assert!(!ref_url.is_null());
            let cf_str = CFURLGetString(ref_url);
            let max = CFStringGetMaximumSizeForEncoding(
                CFStringGetLength(cf_str),
                K_CF_STRING_ENCODING_UTF8,
            );
            let mut buf = vec![0u8; max as usize + 1];
            let ok = CFStringGetCString(
                cf_str,
                buf.as_mut_ptr(),
                buf.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
            );
            CFRelease(ref_url);
            assert_ne!(ok, 0);
            let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
            buf.truncate(nul);
            String::from_utf8(buf).unwrap()
        };
        assert!(
            ref_url_str.starts_with("file:///.file/id="),
            "{ref_url_str}"
        );

        let resolved = file_urls(vec![ref_url_str]).unwrap();
        assert_eq!(resolved.len(), 1);
        assert_eq!(
            std::fs::canonicalize(&resolved[0]).unwrap(),
            std::fs::canonicalize(dir.path()).unwrap()
        );
        let found = ghostie_core::collect_image_files(&resolved);
        assert_eq!(found, vec![std::fs::canonicalize(&img).unwrap()]);
        assert!(file_urls(vec!["file:///.file/id=0.0".into()]).is_err());
    }

    #[test]
    fn bridge_delivers_real_png_result_and_closes() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("输入.png");
        let bytes = ghostie_core::encode_png_rgba(2, 2, &[255; 16]).unwrap();
        std::fs::write(&source, &bytes).unwrap();
        let mut events = start(
            vec![BatchItem::new(7, source.clone())],
            OptimizeOptions::default(),
            Arc::new(AtomicBool::new(false)),
        );
        let mut finished = None;
        while let Some(event) = events.blocking_recv() {
            if let JobEvent::Finished { id, outcome } = event {
                assert_eq!(id, 7);
                finished = Some(outcome);
            }
        }
        let outcome = finished.expect("terminal success event");
        assert_eq!(outcome.output, dir.path().join("输入-min.png"));
        assert!(outcome.output.exists());
        assert_eq!(std::fs::read(source).unwrap(), bytes);
    }

    #[test]
    fn cancelled_batch_reports_cancelled_and_closes() {
        let mut events = start(
            vec![BatchItem::new(9, PathBuf::from("not-read.png"))],
            OptimizeOptions::default(),
            Arc::new(AtomicBool::new(true)),
        );
        assert!(matches!(
            events.blocking_recv(),
            Some(JobEvent::Cancelled { id: 9 })
        ));
        assert!(events.blocking_recv().is_none());
    }

    #[test]
    fn save_clipboard_enforces_dimension_limits() {
        use base64::Engine as _;
        // Minimal 54-byte uncompressed 32-bpp BMP header claiming width = MAX_EDGE + 1 (32769 x 1)
        let width = MAX_EDGE + 1;
        let height = 1u32;
        let mut bmp = Vec::with_capacity(58);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&58u32.to_le_bytes());
        bmp.extend_from_slice(&0u32.to_le_bytes());
        bmp.extend_from_slice(&54u32.to_le_bytes());
        bmp.extend_from_slice(&40u32.to_le_bytes());
        bmp.extend_from_slice(&(width as i32).to_le_bytes());
        bmp.extend_from_slice(&(height as i32).to_le_bytes());
        bmp.extend_from_slice(&1u16.to_le_bytes());
        bmp.extend_from_slice(&32u16.to_le_bytes());
        bmp.extend_from_slice(&[0u8; 28]);
        let uri = format!(
            "data:image/bmp;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(&bmp)
        );
        let dir = tempfile::tempdir().unwrap();
        let options = OptimizeOptions {
            save_mode: ghostie_core::SaveMode::Custom,
            custom_directory: dir.path().to_string_lossy().into_owned(),
            ..OptimizeOptions::default()
        };
        let err = save_clipboard(&uri, &options, 1, 1).unwrap_err();
        assert!(
            err.to_ascii_lowercase().contains("limit"),
            "expected dimension limit error, got: {err}"
        );
    }
}
