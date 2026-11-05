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

pub fn run() {
    gpui_kit::application().with_assets(AppAssets).run(|cx| {
        gpui_kit::init(cx);
        cx.bind_keys([
            KeyBinding::new("cmd-v", PasteClipboard, Some("ghostie")),
            KeyBinding::new("ctrl-v", PasteClipboard, Some("ghostie")),
            KeyBinding::new("cmd-enter", StartOrPrimary, Some("ghostie")),
            KeyBinding::new("ctrl-enter", StartOrPrimary, Some("ghostie")),
            KeyBinding::new("escape", CloseSheet, Some("ghostie")),
        ]);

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
        kept: bool,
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

enum PopMenu {
    Format,
    Threads,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsSection {
    CompressionOutput,
    General,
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
    running: bool,
    cancel: Option<Arc<AtomicBool>>,
    events: Option<Receiver<JobEvent>>,
    probes: Vec<Receiver<(u64, Probe)>>,
    scans: Vec<Receiver<Vec<PathBuf>>>,
    /// Outputs from earlier runs of a row, which its re-run may replace.
    previous_outputs: HashMap<u64, PathBuf>,
    cache: Option<tempfile::TempDir>,
    /// The 48 ms poll loop is running. It stops itself when nothing is pending.
    polling: bool,
    /// Pending debounced config save.
    save_task: Option<Task<()>>,
    /// When the current batch started, to ignore an accidental double click
    /// turning "Start" straight into "Stop".
    started_at: Option<std::time::Instant>,
    menu: Option<PopMenu>,
    settings_open: bool,
    settings_section: SettingsSection,
    settings_compression_scroll: ScrollHandle,
    settings_general_scroll: ScrollHandle,
    advanced_expanded: bool,
    overwrite_confirmed: bool,
    confirm_overwrite_open: bool,
    /// The open overwrite dialog was raised by "Start", not by a setting change.
    confirm_overwrite_for_start: bool,
    applied_dark: Option<bool>,
    banner: Option<String>,
    _subs: Vec<Subscription>,
}

impl Focusable for GhostApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
