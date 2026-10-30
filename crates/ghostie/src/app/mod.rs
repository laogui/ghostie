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

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;
use std::sync::Arc;

use ghostie_core::{AppConfig, JobEvent, Locale, Probe};
use gpui_kit::component::input::InputState;
use gpui_kit::component::slider::SliderState;
use gpui_kit::prelude::*;
use gpui_kit::{
    actions, px, size, App, Bounds, Entity, FocusHandle, Focusable, KeyBinding, SharedString,
    Subscription, Task, WindowBounds, WindowOptions,
};

actions!(ghostie, [PasteClipboard]);

const PASTE_HINT: &str = if cfg!(target_os = "macos") {
    "⌘V"
} else {
    "Ctrl+V"
};

pub fn run() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            cx.bind_keys([
                KeyBinding::new("cmd-v", PasteClipboard, Some("ghostie")),
                KeyBinding::new("ctrl-v", PasteClipboard, Some("ghostie")),
            ]);

            let bounds = Bounds::centered(None, size(px(980.), px(880.)), cx);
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

struct GhostApp {
    focus: FocusHandle,
    config: AppConfig,
    config_path: PathBuf,
    locale: Locale,
    files: Vec<FileRow>,
    next_id: u64,
    slider: Entity<SliderState>,
    subfolder_input: Entity<InputState>,
    suffix_input: Entity<InputState>,
    width_input: Entity<InputState>,
    height_input: Entity<InputState>,
    directory_input: Entity<InputState>,
    rename_input: Entity<InputState>,
    renaming_id: Option<String>,
    mute: bool,
    running: bool,
    autostart: bool,
    cancel: Option<Arc<AtomicBool>>,
    events: Option<Receiver<JobEvent>>,
    probes: Vec<Receiver<(u64, Probe)>>,
    cache: Option<tempfile::TempDir>,
    poll: Option<Task<()>>,
    menu: Option<PopMenu>,
    theme_open: bool,
    applied_dark: Option<bool>,
    banner: Option<String>,
    _subs: Vec<Subscription>,
}

impl Focusable for GhostApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
