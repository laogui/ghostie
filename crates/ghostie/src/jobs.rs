//! Background event bridge. No UI types cross the worker boundary.
use std::path::PathBuf;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

use ghostie_core::{run_batch, BatchItem, JobEvent, OptimizeOptions};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver};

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

pub fn file_urls(urls: Vec<String>) -> Result<Vec<PathBuf>, String> {
    urls.into_iter()
        .map(|value| {
            url::Url::parse(&value)
                .ok()
                .and_then(|url| url.to_file_path().ok())
                .ok_or_else(|| format!("Invalid local file URL: {value}"))
        })
        .collect()
}

/// Decode only local clipboard data and write a new source with no clobbering.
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
            base64::engine::general_purpose::STANDARD
                .decode(data)
                .map_err(|e| e.to_string())?
        } else {
            let path = url::Url::parse(uri)
                .ok()
                .and_then(|u| u.to_file_path().ok())
                .ok_or("Clipboard image is not a local image")?;
            std::fs::read(path).map_err(|e| e.to_string())?
        };
    if bytes.len() > 48 * 1024 * 1024 {
        return Err("Clipboard image exceeds 48 MB".into());
    }
    let decoded = image::load_from_memory(&bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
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
        let path = PathBuf::from("/tmp/幽灵 100%.png");
        let uri = url::Url::from_file_path(&path).unwrap().to_string();
        assert_eq!(file_urls(vec![uri]).unwrap(), vec![path]);
        assert!(file_urls(vec!["https://example.com/a.png".into()]).is_err());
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
}
