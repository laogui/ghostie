//! Single-window desktop UI. All image work happens in `ghostie-core`.
//!
//! - `state`    – construction, presets, theme and language
//! - `jobs`     – importing files and running optimization batches
//! - `theme`    – colour palette
//! - `platform` – clipboard parsing and OS file-manager integration
//! - `views`    – everything that renders

mod jobs;
mod platform;
mod state;
mod theme;
mod views;

#[cfg(test)]
mod tests;

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use ghostie_core::{AppConfig, JobEvent, Locale, OutcomeAction, Probe};
use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::prelude::*;
use gpui_kit::{
    actions, px, size, App, AssetSource, Bounds, Entity, FocusHandle, Focusable, KeyBinding,
    Result as GpuiResult, ScrollHandle, SharedString, Subscription, Task, WindowBounds,
    WindowOptions,
};

actions!(ghostie, [PasteClipboard, StartOrPrimary, CloseSheet]);

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        CircleQuestionMark,
        Clock,
        Cpu,
        FileImage,
        FolderOpen,
        FolderOutput,
        Gauge,
        ImagePlus,
        Languages,
        Layers,
        Pencil,
        RotateCcw,
        Scaling,
        ShieldCheck,
        Trash,
        X,
        Zap
    ]
);

pub(super) struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> GpuiResult<Option<Cow<'static, [u8]>>> {
        if let Some(bytes) = ExtraIcons.load(path)? {
            return Ok(Some(bytes));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> GpuiResult<Vec<SharedString>> {
        let mut paths = gpui_kit::assets::Assets.list(path)?;
        paths.extend(ExtraIcons.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

const PASTE_HINT: &str = if cfg!(target_os = "macos") {
    "⌘V"
} else {
    "Ctrl+V"
};

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-v", PasteClipboard, Some("ghostie")),
        KeyBinding::new("ctrl-v", PasteClipboard, Some("ghostie")),
        KeyBinding::new("cmd-enter", StartOrPrimary, Some("ghostie")),
        KeyBinding::new("ctrl-enter", StartOrPrimary, Some("ghostie")),
        KeyBinding::new("escape", CloseSheet, Some("ghostie")),
    ]);
}

pub fn run() {
    gpui_kit::application().with_assets(AppAssets).run(|cx| {
        gpui_kit::init(cx);
        bind_keys(cx);

        let bounds = Bounds::centered(None, size(px(580.), px(660.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };

        gpui_kit::open_window(options, cx, |window, cx| {
            cx.new(|cx| GhostApp::new(window, cx))
        })
        .expect("无法打开窗口");
    });
}

enum RowStatus {
    Probing,
    Pending,
    Running {
        shown: f32,
    },
    Done {
        output: PathBuf,
        new_size: u64,
        action: OutcomeAction,
    },
    Failed {
        message: String,
    },
    Cancelled,
}

struct FileRow {
    id: u64,
    path: PathBuf,
    name: SharedString,
    width: Option<u32>,
    height: Option<u32>,
    original_size: Option<u64>,
    format_label: SharedString,
    thumb: Option<PathBuf>,
    status: RowStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PopMenu {
    Format,
    Threads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSection {
    CompressionOutput,
    General,
}

/// Why the overwrite-confirmation modal is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OverwritePrompt {
    /// Raised when an option edit transitions from saving new files to overwriting originals.
    /// Cancelling restores the `-min` filename suffix.
    SettingChange,
    /// Raised when starting a batch whose active options overwrite originals.
    /// Confirming runs this single batch; cancelling aborts starting.
    BatchStart,
}

/// Whether a batch start has already been confirmed to overwrite originals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OverwriteConsent {
    AskIfNeeded,
    ConfirmedForBatch,
}

/// High-level lifecycle of the batch worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BatchPhase {
    Idle,
    Running,
    Stopping,
}

/// Active batch worker state, or `Idle` when no worker is running.
enum BatchState {
    Idle,
    Running {
        cancel: Arc<AtomicBool>,
        events: Receiver<JobEvent>,
        /// When the batch started, to ignore an accidental double click turning
        /// "Start" straight into "Stop".
        started_at: std::time::Instant,
    },
    Stopping {
        cancel: Arc<AtomicBool>,
        events: Receiver<JobEvent>,
    },
}

impl BatchState {
    const fn phase(&self) -> BatchPhase {
        match self {
            Self::Idle => BatchPhase::Idle,
            Self::Running { .. } => BatchPhase::Running,
            Self::Stopping { .. } => BatchPhase::Stopping,
        }
    }

    const fn is_active(&self) -> bool {
        !matches!(self, Self::Idle)
    }

    const fn is_stopping(&self) -> bool {
        matches!(self, Self::Stopping { .. })
    }

    fn events(&self) -> Option<&Receiver<JobEvent>> {
        match self {
            Self::Idle => None,
            Self::Running { events, .. } | Self::Stopping { events, .. } => Some(events),
        }
    }
}

/// High-level state of the file queue and main window controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QueuePhase {
    /// No files in the queue.
    Empty,
    /// Files are queued (or failed/cancelled and ready to retry) and no batch is running.
    Ready { actionable: usize, has_done: bool },
    /// A batch worker is actively processing files.
    Running {
        done: usize,
        total: usize,
        stopping: bool,
    },
    /// Every file in the queue has finished and at least one succeeded.
    Completed { total: usize, failed: usize },
}

impl QueuePhase {
    /// Whether the preset mode selector and quick save bar should be shown on the main window.
    const fn show_controls(self) -> bool {
        matches!(self, Self::Empty | Self::Ready { .. })
    }

    const fn primary_action(self) -> PrimaryAction {
        match self {
            Self::Empty | Self::Ready { actionable: 0, .. } => PrimaryAction::Disabled,
            Self::Ready { actionable, .. } => PrimaryAction::Compress { count: actionable },
            Self::Running {
                done,
                total,
                stopping,
            } => PrimaryAction::Stop {
                done,
                total,
                stopping,
            },
            Self::Completed { .. } => PrimaryAction::Reveal,
        }
    }
}

/// Semantic state of the footer's primary CTA button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PrimaryAction {
    Disabled,
    Compress {
        count: usize,
    },
    Stop {
        done: usize,
        total: usize,
        stopping: bool,
    },
    Reveal,
}

/// Semantic status or diagnostic banner shown beneath the top bar.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Banner {
    ScanningFolders,
    StoppingBatch,
    NoSupportedImages,
    AlreadyInList,
    ClipboardEmpty,
    SelectOutputDirFirst,
    ClipboardReadFailed(String),
    FilePickerFailed(String),
    DirPickerFailed(String),
    ConfigSaveFailed(String),
}

impl Banner {
    fn text(&self, locale: Locale) -> String {
        let strings = crate::i18n::tr(locale);
        match self {
            Self::ScanningFolders => strings.scanning_folders.into(),
            Self::StoppingBatch => strings.stopping_banner.into(),
            Self::NoSupportedImages => strings.no_supported_images.into(),
            Self::AlreadyInList => strings.already_in_list.into(),
            Self::ClipboardEmpty => strings.clipboard_empty.into(),
            Self::SelectOutputDirFirst => strings.select_output_dir_first.into(),
            Self::ClipboardReadFailed(err) => crate::i18n::clipboard_read_failed(locale, err),
            Self::FilePickerFailed(err) => crate::i18n::file_picker_failed(locale, err),
            Self::DirPickerFailed(err) => crate::i18n::dir_picker_failed(locale, err),
            Self::ConfigSaveFailed(err) => err.clone(),
        }
    }
}

struct GhostApp {
    focus: FocusHandle,
    config: AppConfig,
    config_path: PathBuf,
    locale: Locale,
    files: Vec<FileRow>,
    next_id: u64,
    slider: Entity<SliderState>,
    quality_slider: Entity<SliderState>,
    subfolder_input: Entity<InputState>,
    suffix_input: Entity<InputState>,
    width_input: Entity<InputState>,
    height_input: Entity<InputState>,
    directory_input: Entity<InputState>,
    rename_input: Entity<InputState>,
    renaming_id: Option<String>,
    mute: bool,
    batch: BatchState,
    probes: Vec<Receiver<(u64, Probe)>>,
    scans: Vec<Receiver<Vec<PathBuf>>>,
    /// Outputs from earlier runs of a row, which its re-run may replace.
    previous_outputs: HashMap<u64, PathBuf>,
    cache: Option<tempfile::TempDir>,
    /// The 48 ms poll loop is running. It stops itself when nothing is pending.
    polling: bool,
    /// Pending debounced config save.
    save_task: Option<Task<()>>,
    menu: Option<PopMenu>,
    settings_open: bool,
    settings_section: SettingsSection,
    settings_compression_scroll: ScrollHandle,
    settings_general_scroll: ScrollHandle,
    advanced_expanded: bool,
    overwrite_prompt: Option<OverwritePrompt>,
    applied_dark: Option<bool>,
    banner: Option<Banner>,
    _subs: Vec<Subscription>,
}

impl Focusable for GhostApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
