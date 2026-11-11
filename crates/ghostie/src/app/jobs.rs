//! Importing files (drop, picker, clipboard) and running optimization batches.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use ghostie_core::{
    batch_overwrites_originals, collect_image_files_filtered, encode_png_rgba, paste_directory,
    paste_file_name, probe_image, run_batch, BatchItem, JobEvent, Probe, SaveMode, ScanFilter,
};
use gpui_kit::prelude::*;
use gpui_kit::{ExternalPaths, PathPromptOptions, SharedString, Window};

use crate::i18n::{
    pending_summary_text, reveal_label, size_change_label, start_compress_with_count,
    stop_with_progress, summary_text, tr,
};

use crate::app::platform::{path_from_clipboard_line, reveal_in_file_manager, unique_millis};
use crate::app::state::set_input;
use crate::app::{
    Banner, BatchState, FileRow, GhostApp, OverwriteConsent, OverwritePrompt, PrimaryAction,
    QueuePhase, RowStatus,
};

impl GhostApp {
    /// Import files and folders. Files are added at once; folders are scanned
    /// on a background thread so a huge tree does not freeze the window.
    pub(super) fn add_paths(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let filter = ScanFilter::from_options(&self.options());
        if paths.iter().any(|path| path.is_dir()) {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(collect_image_files_filtered(&paths, &filter, None));
            });
            self.scans.push(rx);
            self.banner = Some(Banner::ScanningFolders);
            self.ensure_poll(cx);
            cx.notify();
            return;
        }
        let found = collect_image_files_filtered(&paths, &filter, None);
        self.accept_found(found, cx);
    }

    fn accept_found(&mut self, found: Vec<PathBuf>, cx: &mut Context<Self>) {
        if found.is_empty() {
            self.banner = Some(Banner::NoSupportedImages);
            cx.notify();
            return;
        }
        let mut fresh = Vec::new();
        for path in found {
            if self.files.iter().any(|file| file.path == path) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| path.display().to_string());
            self.files.push(FileRow {
                id,
                path: path.clone(),
                name: name.into(),
                width: None,
                height: None,
                original_size: None,
                format_label: SharedString::default(),
                thumb: None,
                status: RowStatus::Probing,
            });
            fresh.push((id, path));
        }
        if fresh.is_empty() {
            self.banner = Some(Banner::AlreadyInList);
            cx.notify();
            return;
        }
        if !self.is_stopping() {
            self.banner = None;
        }
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (id, path) in fresh {
                let _ = tx.send((id, probe_image(&path)));
            }
        });
        self.probes.push(rx);
        self.ensure_poll(cx);
        cx.notify();
    }

    pub(super) fn add_dropped(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let list = paths.paths().to_vec();
        self.add_paths(list, cx);
    }

    pub(super) fn paste_clipboard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        let mut paths = Vec::new();
        match arboard::Clipboard::new() {
            Ok(mut clipboard) => {
                if let Ok(files) = clipboard.get().file_list() {
                    paths.extend(files);
                }
                if paths.is_empty() {
                    if let Ok(image) = clipboard.get_image() {
                        let width = image.width as u32;
                        let height = image.height as u32;
                        if let Ok(png) = encode_png_rgba(width, height, image.bytes.as_ref()) {
                            // A pasted image has no folder of its own. Save it where the
                            // user will find it (the output folder or Pictures/Compressed),
                            // never in the system temp folder.
                            let dir = paste_directory(&self.options());
                            let _ = fs::create_dir_all(&dir);
                            let path = dir.join(paste_file_name(unique_millis(), self.next_id));
                            if fs::write(&path, png).is_ok() {
                                paths.push(path);
                            }
                        }
                    }
                }
                if paths.is_empty() {
                    if let Ok(text) = clipboard.get_text() {
                        for line in text.lines() {
                            if let Some(path) = path_from_clipboard_line(line) {
                                paths.push(path);
                            }
                        }
                    }
                }
            }
            Err(err) => {
                self.banner = Some(Banner::ClipboardReadFailed(err.to_string()));
                cx.notify();
                return;
            }
        }
        if paths.is_empty() {
            self.banner = Some(Banner::ClipboardEmpty);
            cx.notify();
            return;
        }
        self.add_paths(paths, cx);
    }

    pub(super) fn pick_files(&mut self, cx: &mut Context<Self>) {
        let prompt = tr(self.locale).prompt_pick_files;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: true,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = selection.await;
            let _ = this.update(cx, |this, cx| match result {
                Ok(Ok(Some(paths))) => this.add_paths(paths, cx),
                Ok(Ok(None)) => {}
                error => {
                    this.banner = Some(Banner::FilePickerFailed(format!("{error:?}")));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn pick_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = tr(self.locale).prompt_pick_dir;
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = selection.await;
            let _ = this.update_in(cx, |this, window, cx| match result {
                Ok(Ok(Some(paths))) => {
                    if let Some(dir) = paths.first() {
                        let text = dir.to_string_lossy().into_owned();
                        set_input(&this.directory_input, &text, window, cx);
                        this.update_options(cx, |opts| {
                            opts.save_mode = SaveMode::Custom;
                            opts.custom_directory = text;
                        });
                    }
                }
                Ok(Ok(None)) => {}
                error => {
                    this.banner = Some(Banner::DirPickerFailed(format!("{error:?}")));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn start_batch(&mut self, cx: &mut Context<Self>) {
        self.start_batch_with(OverwriteConsent::AskIfNeeded, cx);
    }

    pub(super) fn start_batch_with(&mut self, consent: OverwriteConsent, cx: &mut Context<Self>) {
        if self.is_running() {
            return;
        }
        let opts = self.options();
        if opts.save_mode == SaveMode::Custom && opts.custom_directory.trim().is_empty() {
            self.banner = Some(Banner::SelectOutputDirFirst);
            cx.notify();
            return;
        }
        let items: Vec<BatchItem> = self
            .files
            .iter()
            .filter(|file| matches!(file.status, RowStatus::Pending | RowStatus::Probing))
            .map(|file| BatchItem {
                id: file.id,
                path: file.path.clone(),
                replace_ok: self.previous_outputs.get(&file.id).cloned(),
            })
            .collect();
        if items.is_empty() {
            return;
        }
        // Replacing originals cannot be undone: ask for every batch whenever any
        // item resolves to overwriting its own source path.
        if batch_overwrites_originals(&items, &opts) && consent == OverwriteConsent::AskIfNeeded {
            self.overwrite_prompt = Some(OverwritePrompt::BatchStart);
            cx.notify();
            return;
        }
        let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
        for file in &mut self.files {
            if ids.contains(&file.id) {
                file.status = RowStatus::Running { shown: 0.04 };
            }
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::channel();
        self.batch = BatchState::Running {
            cancel: cancel.clone(),
            events: rx,
            started_at: std::time::Instant::now(),
        };
        self.banner = None;
        std::thread::spawn(move || run_batch(items, opts, cancel, tx));
        self.ensure_poll(cx);
        cx.notify();
    }

    /// "再跑一次": retry failed and cancelled rows. When there are none, run
    /// the finished rows again, except those that replaced their own source:
    /// re-running those would compress an already compressed file (and, for
    /// lossy formats, lose quality each time).
    pub(super) fn rerun_all(&mut self, cx: &mut Context<Self>) {
        if self.is_running() {
            return;
        }
        let retry_failed = self
            .files
            .iter()
            .any(|file| matches!(file.status, RowStatus::Failed { .. } | RowStatus::Cancelled));
        for file in &mut self.files {
            let rerun = match &file.status {
                RowStatus::Failed { .. } | RowStatus::Cancelled => true,
                RowStatus::Done { output, .. } => !retry_failed && *output != file.path,
                _ => false,
            };
            if rerun {
                if let RowStatus::Done { output, .. } = &file.status {
                    self.previous_outputs.insert(file.id, output.clone());
                }
                file.status = RowStatus::Pending;
            }
        }
        self.start_batch(cx);
    }

    pub(super) fn request_stop(&mut self) {
        let next = match std::mem::replace(&mut self.batch, BatchState::Idle) {
            BatchState::Running { cancel, events, .. }
            | BatchState::Stopping { cancel, events } => {
                cancel.store(true, Ordering::Relaxed);
                BatchState::Stopping { cancel, events }
            }
            BatchState::Idle => BatchState::Idle,
        };
        self.batch = next;
    }

    pub(super) fn remove_file(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.is_running() {
            return;
        }
        self.files.retain(|file| file.id != id);
        if self.files.is_empty() {
            self.banner = None;
        }
        cx.notify();
    }

    pub(super) fn clear_files(&mut self, cx: &mut Context<Self>) {
        if self.is_running() {
            return;
        }
        self.request_stop();
        self.probes.clear();
        self.scans.clear();
        self.files.clear();
        self.previous_outputs.clear();
        self.banner = None;
        self.batch = BatchState::Idle;
        cx.notify();
    }

    pub(super) fn queue_phase(&self) -> QueuePhase {
        let phase = self.batch_phase();
        if phase != crate::app::BatchPhase::Idle {
            return QueuePhase::Running {
                done: self.processed_count(),
                total: self.files.len(),
                stopping: phase == crate::app::BatchPhase::Stopping,
            };
        }
        if self.files.is_empty() {
            return QueuePhase::Empty;
        }
        let has_done = self
            .files
            .iter()
            .any(|file| matches!(file.status, RowStatus::Done { .. }));
        let all_terminal = self.files.iter().all(|file| {
            matches!(
                file.status,
                RowStatus::Done { .. } | RowStatus::Failed { .. }
            )
        });
        if all_terminal && has_done {
            let failed = self
                .files
                .iter()
                .filter(|file| matches!(file.status, RowStatus::Failed { .. }))
                .count();
            QueuePhase::Completed {
                total: self.files.len(),
                failed,
            }
        } else {
            QueuePhase::Ready {
                actionable: self.actionable_count(),
                has_done,
            }
        }
    }

    pub(super) fn primary_action(&self) -> PrimaryAction {
        self.queue_phase().primary_action()
    }

    pub(super) fn show_controls(&self) -> bool {
        self.queue_phase().show_controls()
    }

    pub(super) fn on_primary(&mut self, cx: &mut Context<Self>) {
        match self.primary_action() {
            PrimaryAction::Stop { stopping, .. } => {
                if stopping {
                    return;
                }
                // A double click on "Start" must not immediately stop the batch.
                if let BatchState::Running { started_at, .. } = &self.batch {
                    if started_at.elapsed() < Duration::from_millis(600) {
                        return;
                    }
                }
                self.request_stop();
                self.banner = Some(Banner::StoppingBatch);
                cx.notify();
            }
            PrimaryAction::Reveal => {
                self.reveal();
            }
            PrimaryAction::Compress { .. } | PrimaryAction::Disabled => {
                for file in &mut self.files {
                    if matches!(file.status, RowStatus::Cancelled | RowStatus::Failed { .. }) {
                        file.status = RowStatus::Pending;
                    }
                }
                self.start_batch(cx);
            }
        }
    }

    /// Count of files waiting to be compressed (including cancelled/failed when ready to retry).
    pub(super) fn actionable_count(&self) -> usize {
        self.files
            .iter()
            .filter(|file| {
                matches!(
                    file.status,
                    RowStatus::Pending
                        | RowStatus::Probing
                        | RowStatus::Cancelled
                        | RowStatus::Failed { .. }
                )
            })
            .count()
    }

    /// True when the list is non-empty, every item has finished, and at least one succeeded.
    #[cfg(test)]
    pub(super) fn all_finished(&self) -> bool {
        matches!(self.queue_phase(), QueuePhase::Completed { .. })
    }

    pub(super) fn primary_button_text(&self) -> String {
        match self.primary_action() {
            PrimaryAction::Stop { done, total, .. } => stop_with_progress(self.locale, done, total),
            PrimaryAction::Reveal => reveal_label(self.locale).into(),
            PrimaryAction::Compress { count } => start_compress_with_count(self.locale, count),
            PrimaryAction::Disabled => start_compress_with_count(self.locale, 0),
        }
    }

    pub(super) fn processed_count(&self) -> usize {
        self.files
            .iter()
            .filter(|file| {
                matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. } | RowStatus::Cancelled
                )
            })
            .count()
    }

    pub(super) fn reveal(&self) {
        let path = self
            .files
            .iter()
            .find_map(|file| match &file.status {
                RowStatus::Done { output, .. } => Some(output.clone()),
                _ => None,
            })
            .or_else(|| self.files.first().map(|file| file.path.clone()));
        if let Some(path) = path {
            reveal_in_file_manager(&path);
        }
    }

    /// Poll scan, probe and job channels every 48 ms while any is open. The
    /// loop ends itself once everything is idle, so an idle window does not
    /// wake the CPU 20 times a second.
    pub(super) fn ensure_poll(&mut self, cx: &mut Context<Self>) {
        if self.polling {
            return;
        }
        self.polling = true;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(48))
                .await;
            let keep_going = this.update(cx, |view, cx| {
                if view.poll_jobs(cx) {
                    cx.notify();
                }
                let busy = !view.scans.is_empty()
                    || !view.probes.is_empty()
                    || view.batch.events().is_some();
                if !busy {
                    view.polling = false;
                }
                busy
            });
            if !matches!(keep_going, Ok(true)) {
                break;
            }
        })
        .detach();
    }

    pub(super) fn poll_jobs(&mut self, cx: &mut Context<Self>) -> bool {
        let mut changed = false;
        let mut scanned = Vec::new();
        let had_scans = !self.scans.is_empty();
        self.scans.retain(|rx| match rx.try_recv() {
            Ok(found) => {
                scanned.push(found);
                false
            }
            Err(TryRecvError::Empty) => true,
            Err(TryRecvError::Disconnected) => false,
        });
        for found in scanned {
            changed = true;
            self.accept_found(found, cx);
        }
        if had_scans
            && self.scans.is_empty()
            && matches!(self.banner, Some(Banner::ScanningFolders))
        {
            self.banner = None;
            changed = true;
        }
        let mut probe_batch = Vec::new();
        self.probes.retain(|rx| loop {
            match rx.try_recv() {
                Ok(item) => probe_batch.push(item),
                Err(TryRecvError::Empty) => return true,
                Err(TryRecvError::Disconnected) => return false,
            }
        });
        if !probe_batch.is_empty() {
            changed = true;
            for (id, probe) in probe_batch {
                self.apply_probe(id, probe);
            }
        }
        let mut job_batch = Vec::new();
        let mut jobs_closed = false;
        if let Some(rx) = self.batch.events() {
            loop {
                match rx.try_recv() {
                    Ok(event) => job_batch.push(event),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        jobs_closed = true;
                        break;
                    }
                }
            }
        }
        if !job_batch.is_empty() {
            changed = true;
            for event in job_batch {
                self.apply_event(event);
            }
        }
        if jobs_closed {
            let interrupted = tr(self.locale).worker_interrupted;
            for file in &mut self.files {
                if matches!(file.status, RowStatus::Running { .. }) {
                    file.status = RowStatus::Failed {
                        message: interrupted.into(),
                    };
                }
            }
            self.batch = BatchState::Idle;
            if matches!(self.banner, Some(Banner::StoppingBatch)) {
                self.banner = None;
            }
            changed = true;
        }
        changed
    }

    pub(super) fn apply_probe(&mut self, id: u64, probe: Probe) {
        let Some(file) = self.files.iter_mut().find(|file| file.id == id) else {
            return;
        };
        // A slow thumbnail decode must not replace the completed job's measurements.
        if !matches!(file.status, RowStatus::Done { .. }) {
            file.width = probe.width;
            file.height = probe.height;
            file.original_size = Some(probe.file_size);
        }
        if let Some(format) = probe.format {
            file.format_label = format.label().into();
        }
        if matches!(file.status, RowStatus::Probing) {
            file.status = RowStatus::Pending;
        }
        if let Some(png) = probe.thumbnail_png {
            let Some(cache) = &self.cache else { return };
            let path = cache.path().join(format!("thumb-{id}.png"));
            if fs::write(&path, png).is_ok() {
                file.thumb = Some(path);
            }
        }
    }

    pub(super) fn apply_event(&mut self, event: JobEvent) {
        let id = match &event {
            JobEvent::Progress { id, .. }
            | JobEvent::Finished { id, .. }
            | JobEvent::Failed { id, .. }
            | JobEvent::Cancelled { id } => *id,
        };
        let Some(file) = self.files.iter_mut().find(|file| file.id == id) else {
            return;
        };
        match event {
            JobEvent::Progress { progress, .. } => {
                if let RowStatus::Running { shown } = &mut file.status {
                    if progress > *shown {
                        *shown = progress;
                    }
                }
            }
            JobEvent::Finished { outcome, .. } => {
                self.previous_outputs.remove(&id);
                if outcome.width > 0 {
                    file.width = Some(outcome.width);
                }
                if outcome.height > 0 {
                    file.height = Some(outcome.height);
                }
                // The pipeline measured the bytes it read, before the temp file
                // was renamed into place. A probe racing that rename must not win.
                file.original_size = Some(outcome.original_size);
                file.status = RowStatus::Done {
                    output: outcome.output,
                    new_size: outcome.new_size,
                    action: outcome.action,
                };
            }
            JobEvent::Failed { message, .. } => {
                file.status = RowStatus::Failed { message };
            }
            JobEvent::Cancelled { .. } => {
                if !matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. }
                ) {
                    file.status = RowStatus::Cancelled;
                }
            }
        }
    }

    pub(super) fn summary(&self) -> (String, Option<String>) {
        if self.files.is_empty() {
            return (tr(self.locale).empty_summary.into(), None);
        }
        let total = self.files.len();
        let done = self.processed_count();
        if done == 0 && !self.is_running() {
            let total_bytes: u64 = self
                .files
                .iter()
                .filter_map(|file| file.original_size)
                .sum();
            return (pending_summary_text(self.locale, total, total_bytes), None);
        }
        let mut original = 0u64;
        let mut produced = 0u64;
        for file in &self.files {
            if let RowStatus::Done { new_size, .. } = &file.status {
                if let Some(size) = file.original_size {
                    original += size;
                    produced += *new_size;
                }
            }
        }
        let pct = if original == 0 {
            None
        } else {
            Some(size_change_label(self.locale, original, produced))
        };
        (
            summary_text(self.locale, done, total, original, produced),
            pct,
        )
    }

    pub(super) fn overall(&self) -> f32 {
        if self.files.is_empty() {
            return 0.0;
        }
        // Include the worker's current stage so the first image can advance
        // the bar. Reserve 100% for a terminal result, after the output is saved.
        self.files
            .iter()
            .map(|file| match file.status {
                RowStatus::Running { shown } => shown.clamp(0.0, 0.99),
                RowStatus::Done { .. } | RowStatus::Failed { .. } | RowStatus::Cancelled => 1.0,
                RowStatus::Pending | RowStatus::Probing => 0.0,
            })
            .sum::<f32>()
            / self.files.len() as f32
    }
}
