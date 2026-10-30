//! Single-window desktop UI. All image work happens in `ghostie-core`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ghostie_core::{
    collect_image_files, config_file_path, encode_png_rgba, example_names, format_bytes,
    load_config_from, probe_image, run_batch, save_config_to, set_current_locale, AppConfig,
    BatchItem, InterlaceMode, JobEvent, LanguagePreference, Locale, OptimizeOptions, OutputFormat,
    Preset, Probe, SaveMode, StripMode, ThemePreference, ThreadSetting, DEFAULT_PRESET_ID,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{
    h_flex, set_locale, v_flex, ActiveTheme as _, Disableable as _, IconName, Sizable as _, Theme,
    ThemeMode,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    actions, deferred, div, img, px, relative, rgb, size, App, Bounds, Entity, ExternalPaths,
    FocusHandle, Focusable, KeyBinding, MouseButton, ObjectFit, PathPromptOptions, SharedString,
    Subscription, Task, Window, WindowAppearance, WindowBounds, WindowOptions,
};

use crate::i18n::{
    clipboard_read_failed, dir_picker_failed, drop_subtitle, file_list_header, file_picker_failed,
    new_preset_name, reveal_label, row_meta_line, size_change_label, summary_text, tr,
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

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    card: u32,
    border: u32,
    text: u32,
    muted: u32,
    accent: u32,
    accent_soft: u32,
    drop_bg: u32,
    drop_border: u32,
    track: u32,
    warn: u32,
    danger: u32,
    row_line: u32,
}

impl Palette {
    fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x161918,
                card: 0x222624,
                border: 0x313633,
                text: 0xE7EBE6,
                muted: 0x9AA399,
                accent: 0x3DDC97,
                accent_soft: 0x1A3328,
                drop_bg: 0x1C2420,
                drop_border: 0x3C4A42,
                track: 0x2C312E,
                warn: 0xE09A4A,
                danger: 0xF07178,
                row_line: 0x2A2F2C,
            }
        } else {
            Self {
                bg: 0xF4F5F2,
                card: 0xFFFFFF,
                border: 0xE4E7E2,
                text: 0x1C1F1C,
                muted: 0x8A908A,
                accent: 0x1F7A4D,
                accent_soft: 0xE7F3EC,
                drop_bg: 0xF3F8F5,
                drop_border: 0xC5D5CC,
                track: 0xECEEEA,
                warn: 0xC4552A,
                danger: 0xC4473A,
                row_line: 0xEEF0EC,
            }
        }
    }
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

impl GhostApp {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_config_path(window, cx, config_file_path())
    }

    fn new_with_config_path(
        window: &mut Window,
        cx: &mut Context<Self>,
        config_path: PathBuf,
    ) -> Self {
        let mut config = load_config_from(&config_path);
        config.normalize();
        let locale = resolve_language(config.language);
        set_current_locale(locale);
        set_locale(locale.code());
        let strings = tr(locale);
        let opts = config.active().options.clone();

        let slider = cx.new(|_| {
            SliderState::new()
                .min(1.0)
                .max(6.0)
                .step(1.0)
                .default_value(opts.compression_level as f32)
        });
        let subfolder_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(strings.subfolder_placeholder)
                .default_value(opts.subfolder_name.clone())
        });
        let suffix_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("-min")
                .default_value(opts.suffix.clone())
        });
        let width_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .default_value(opts.resize_width.to_string())
                .validate(|value, _| valid_dimension_input(value))
        });
        let height_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("0")
                .default_value(opts.resize_height.to_string())
                .validate(|value, _| valid_dimension_input(value))
        });
        let directory_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(strings.directory_placeholder)
                .default_value(opts.custom_directory.clone())
        });
        let rename_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(strings.preset_name_placeholder));

        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        window.set_window_title(strings.window_title);

        let slider_sub = cx.subscribe_in(
            &slider,
            window,
            |_this, state, event: &SliderEvent, window, cx| {
                if !matches!(event, SliderEvent::Change(_)) {
                    return;
                }
                let value = state.read(cx).value().start().round() as u8;
                cx.defer_in(window, move |this, _, cx| {
                    if this.mute {
                        return;
                    }
                    this.update_options(cx, |opts| opts.compression_level = value);
                });
            },
        );
        let subfolder_sub = subscribe_text(&subfolder_input, window, cx, |opts, value| {
            opts.subfolder_name = value;
        });
        let suffix_sub =
            subscribe_text(&suffix_input, window, cx, |opts, value| opts.suffix = value);
        let width_sub = subscribe_text(&width_input, window, cx, |opts, value| {
            if value.is_empty() || value.chars().all(|c| c.is_ascii_digit()) {
                opts.resize_width = value.parse().unwrap_or(0);
            }
        });
        let height_sub = subscribe_text(&height_input, window, cx, |opts, value| {
            if value.is_empty() || value.chars().all(|c| c.is_ascii_digit()) {
                opts.resize_height = value.parse().unwrap_or(0);
            }
        });
        let directory_sub = subscribe_text(&directory_input, window, cx, |opts, value| {
            opts.custom_directory = value;
            opts.save_mode = SaveMode::Custom;
        });
        let rename_sub = cx.subscribe_in(
            &rename_input,
            window,
            |_this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                    cx.defer_in(window, |this, _, cx| this.commit_rename(cx));
                }
            },
        );

        let mut app = Self {
            focus,
            config,
            config_path,
            locale,
            files: Vec::new(),
            next_id: 1,
            slider,
            subfolder_input,
            suffix_input,
            width_input,
            height_input,
            directory_input,
            rename_input,
            renaming_id: None,
            mute: false,
            running: false,
            autostart: false,
            cancel: None,
            events: None,
            probes: Vec::new(),
            cache: tempfile::Builder::new()
                .prefix("ghostie-session-")
                .tempdir()
                .ok(),
            poll: None,
            menu: None,
            theme_open: false,
            applied_dark: None,
            banner: None,
            _subs: vec![
                slider_sub,
                subfolder_sub,
                suffix_sub,
                width_sub,
                height_sub,
                directory_sub,
                rename_sub,
            ],
        };
        app.apply_theme(window, cx);
        app
    }

    fn options(&self) -> OptimizeOptions {
        self.config.active().options.clone()
    }

    fn update_options(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut OptimizeOptions),
    ) {
        if self.mute {
            return;
        }
        let preset = self.config.active_mut();
        let mut next = preset.options.clone();
        mutate(&mut next);
        preset.options = next.normalized();
        if let Err(err) = save_config_to(&self.config, &self.config_path) {
            self.banner = Some(err.to_string());
        }
        cx.notify();
    }

    fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mute = true;
        let opts = self.options();
        self.slider.update(cx, |state, cx| {
            state.set_value(opts.compression_level as f32, window, cx);
        });
        set_input(&self.subfolder_input, &opts.subfolder_name, window, cx);
        set_input(&self.suffix_input, &opts.suffix, window, cx);
        set_input(
            &self.width_input,
            &opts.resize_width.to_string(),
            window,
            cx,
        );
        set_input(
            &self.height_input,
            &opts.resize_height.to_string(),
            window,
            cx,
        );
        set_input(&self.directory_input, &opts.custom_directory, window, cx);
        self.mute = false;
    }

    fn select_preset(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(preset) = self.config.presets.get(index) else {
            return;
        };
        self.renaming_id = None;
        self.menu = None;
        self.config.active_preset_id = preset.id.clone();
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    fn add_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let options = self.options();
        let id = format!("p{}", unique_millis());
        let preset = Preset {
            id: id.clone(),
            name: new_preset_name(self.locale, self.config.presets.len()),
            builtin: false,
            options,
        };
        self.config.presets.push(preset);
        self.config.active_preset_id = id.clone();
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        self.begin_rename(id, window, cx);
    }

    fn begin_rename(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .config
            .presets
            .iter()
            .any(|preset| preset.id == id && preset.builtin)
        {
            return;
        }
        let locale = self.locale;
        let name = self
            .config
            .presets
            .iter()
            .find(|preset| preset.id == id)
            .map(|preset| preset.display_name(locale).to_string())
            .unwrap_or_default();
        self.renaming_id = Some(id);
        self.mute = true;
        set_input(&self.rename_input, &name, window, cx);
        self.mute = false;
        self.rename_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    fn commit_rename(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.renaming_id.clone() else {
            return;
        };
        let name = self.rename_input.read(cx).value().trim().to_string();
        self.renaming_id = None;
        if name.is_empty() {
            cx.notify();
            return;
        }
        if let Some(preset) = self
            .config
            .presets
            .iter_mut()
            .find(|preset| preset.id == id)
        {
            if !preset.builtin {
                preset.name = name;
            }
        }
        let _ = save_config_to(&self.config, &self.config_path);
        cx.notify();
    }

    fn delete_preset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .config
            .presets
            .iter()
            .any(|preset| preset.id == id && preset.builtin)
        {
            return;
        }
        self.config.presets.retain(|preset| preset.id != id);
        if self.config.active_preset_id == id {
            self.config.active_preset_id = DEFAULT_PRESET_ID.into();
        }
        self.config.normalize();
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = match self.config.theme {
            ThemePreference::Light => false,
            ThemePreference::Dark => true,
            ThemePreference::System => is_dark(window.appearance()),
        };
        self.applied_dark = Some(dark);
        Theme::change(
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            Some(window),
            cx,
        );
        #[cfg(target_os = "linux")]
        Theme::update(cx, |theme| {
            theme.font_family = "Noto Sans CJK SC".into();
        });
    }

    fn sync_system_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.theme != ThemePreference::System {
            return;
        }
        let dark = is_dark(window.appearance());
        if self.applied_dark == Some(dark) {
            return;
        }
        self.apply_theme(window, cx);
    }

    fn set_theme(&mut self, pref: ThemePreference, window: &mut Window, cx: &mut Context<Self>) {
        self.config.theme = pref;
        self.applied_dark = None;
        let _ = save_config_to(&self.config, &self.config_path);
        self.theme_open = false;
        self.apply_theme(window, cx);
        cx.notify();
    }

    fn apply_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = resolve_language(self.config.language);
        self.locale = locale;
        set_current_locale(locale);
        set_locale(locale.code());
        let strings = tr(locale);
        window.set_window_title(strings.window_title);
        set_placeholder(
            &self.subfolder_input,
            strings.subfolder_placeholder,
            window,
            cx,
        );
        set_placeholder(
            &self.directory_input,
            strings.directory_placeholder,
            window,
            cx,
        );
        set_placeholder(
            &self.rename_input,
            strings.preset_name_placeholder,
            window,
            cx,
        );
    }

    fn set_language(
        &mut self,
        pref: LanguagePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.language = pref;
        let _ = save_config_to(&self.config, &self.config_path);
        self.theme_open = false;
        self.apply_language(window, cx);
        cx.notify();
    }

    fn add_paths(&mut self, paths: Vec<PathBuf>, autostart: bool, cx: &mut Context<Self>) {
        let found = collect_image_files(&paths);
        if found.is_empty() {
            self.banner = Some(tr(self.locale).no_supported_images.into());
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
            self.banner = Some(tr(self.locale).already_in_list.into());
            cx.notify();
            return;
        }
        self.banner = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for (id, path) in fresh {
                let _ = tx.send((id, probe_image(&path)));
            }
        });
        self.probes.push(rx);
        if autostart {
            self.autostart = true;
            self.start_batch(cx);
        }
        self.ensure_poll(cx);
        cx.notify();
    }

    fn add_dropped(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let list = paths.paths().to_vec();
        self.add_paths(list, true, cx);
    }

    fn paste_clipboard(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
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
                            // Clipboard sources may also be the user's final output. Keep
                            // them outside the disposable thumbnail cache.
                            let dir = std::env::temp_dir().join("ghostie-paste");
                            let _ = fs::create_dir_all(&dir);
                            let path = dir.join(format!(
                                "paste-{}-{}.png",
                                std::process::id(),
                                unique_millis()
                            ));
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
                self.banner = Some(clipboard_read_failed(self.locale, &err));
                cx.notify();
                return;
            }
        }
        if paths.is_empty() {
            self.banner = Some(tr(self.locale).clipboard_empty.into());
            cx.notify();
            return;
        }
        self.add_paths(paths, true, cx);
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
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
                Ok(Ok(Some(paths))) => this.add_paths(paths, true, cx),
                Ok(Ok(None)) => {}
                error => {
                    this.banner = Some(file_picker_failed(this.locale, &error));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn pick_dir(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
                    this.banner = Some(dir_picker_failed(this.locale, &error));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_batch(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        let opts = self.options();
        if opts.save_mode == SaveMode::Custom && opts.custom_directory.trim().is_empty() {
            self.autostart = false;
            self.banner = Some(tr(self.locale).select_output_dir_first.into());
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
            })
            .collect();
        if items.is_empty() {
            return;
        }
        let ids: Vec<u64> = items.iter().map(|item| item.id).collect();
        for file in &mut self.files {
            if ids.contains(&file.id) {
                file.status = RowStatus::Running { shown: 0.04 };
            }
        }
        self.running = true;
        self.banner = None;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        std::thread::spawn(move || run_batch(items, opts, cancel, tx));
        self.ensure_poll(cx);
        cx.notify();
    }

    fn rerun_all(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        for file in &mut self.files {
            file.status = RowStatus::Pending;
        }
        self.autostart = true;
        self.running = false;
        self.start_batch(cx);
    }

    fn request_stop(&mut self) {
        self.autostart = false;
        if let Some(cancel) = &self.cancel {
            cancel.store(true, Ordering::Relaxed);
        }
    }

    fn clear_files(&mut self, cx: &mut Context<Self>) {
        if self.running {
            return;
        }
        self.request_stop();
        self.probes.clear();
        self.files.clear();
        self.banner = None;
        self.running = false;
        cx.notify();
    }

    fn on_primary(&mut self, cx: &mut Context<Self>) {
        if self.running {
            self.request_stop();
            self.banner = Some(tr(self.locale).stopping_banner.into());
            cx.notify();
            return;
        }
        if self.primary_is_rerun() {
            self.rerun_all(cx);
        } else {
            for file in &mut self.files {
                if matches!(file.status, RowStatus::Cancelled | RowStatus::Failed { .. }) {
                    file.status = RowStatus::Pending;
                }
            }
            self.autostart = true;
            self.start_batch(cx);
        }
    }

    fn primary_is_rerun(&self) -> bool {
        !self.files.is_empty()
            && self.files.iter().all(|file| {
                matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. }
                )
            })
    }

    fn primary_label(&self) -> &'static str {
        let strings = tr(self.locale);
        if self.running {
            strings.stop
        } else if self.primary_is_rerun() {
            strings.recompress
        } else {
            strings.start_compress
        }
    }

    fn reveal(&self) {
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

    fn ensure_poll(&mut self, cx: &mut Context<Self>) {
        if self.poll.is_some() {
            return;
        }
        self.poll = Some(cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(48))
                .await;
            let alive = this.update(cx, |view, cx| {
                if view.poll_jobs() {
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        }));
    }

    fn poll_jobs(&mut self) -> bool {
        let mut changed = false;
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
        if let Some(rx) = &self.events {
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
            self.events = None;
            self.running = false;
            self.cancel = None;
            changed = true;
        }
        changed
    }

    fn kick_autostart(&mut self, cx: &mut Context<Self>) {
        if self.running || !self.autostart || self.events.is_some() {
            return;
        }
        let waiting = self
            .files
            .iter()
            .any(|file| matches!(file.status, RowStatus::Pending | RowStatus::Probing));
        if waiting {
            self.start_batch(cx);
        }
    }

    fn apply_probe(&mut self, id: u64, probe: Probe) {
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
        if let Some(png) = probe.thumbnail_png {
            let Some(cache) = &self.cache else { return };
            let path = cache.path().join(format!("thumb-{id}.png"));
            if fs::write(&path, png).is_ok() {
                file.thumb = Some(path);
            }
        }
    }

    fn apply_event(&mut self, event: JobEvent) {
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
                    kept: outcome.kept_original,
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

    fn summary(&self) -> (String, Option<String>) {
        if self.files.is_empty() {
            return (tr(self.locale).empty_summary.into(), None);
        }
        let total = self.files.len();
        let done = self
            .files
            .iter()
            .filter(|file| {
                matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. } | RowStatus::Cancelled
                )
            })
            .count();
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

    fn overall(&self) -> f32 {
        if self.files.is_empty() {
            return 0.0;
        }
        let processed = self
            .files
            .iter()
            .filter(|file| {
                matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. } | RowStatus::Cancelled
                )
            })
            .count();
        processed as f32 / self.files.len() as f32
    }
}

impl Focusable for GhostApp {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GhostApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_system_theme(window, cx);
        self.kick_autostart(cx);
        let palette = Palette::new(cx.theme().mode.is_dark());
        let options = self.options();
        let banner = self.banner.clone();
        let header = self.header(window, cx, &palette);
        let files = if self.files.is_empty() {
            self.drop_zone(window, cx, &palette).into_any_element()
        } else {
            self.file_list(window, cx, &palette).into_any_element()
        };
        let presets = self.preset_bar(window, cx, &palette);
        let settings = self.settings(window, cx, &palette, &options);
        let footer = self.footer(window, cx, &palette);
        let theme = self
            .theme_open
            .then(|| self.theme_popover(window, cx, &palette));

        div()
            .id("ghostie-root")
            .key_context("ghostie")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PasteClipboard, window, cx| {
                this.paste_clipboard(window, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_dropped(paths, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.bg))
            .text_color(rgb(palette.text))
            .child(header)
            .when_some(banner, |el, text| {
                el.child(
                    div()
                        .px(px(18.))
                        .text_sm()
                        .text_color(rgb(palette.warn))
                        .child(text),
                )
            })
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(16.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(files)
                    .child(presets)
                    .child(settings),
            )
            .child(footer)
            .when_some(theme, |el, theme| {
                el.child(deferred(theme).with_priority(20))
            })
    }
}

impl GhostApp {
    fn header(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        _palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        h_flex()
            .px(px(8.))
            .h(px(28.))
            .justify_end()
            .items_center()
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .tooltip(strings.settings_tooltip)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.theme_open = !this.theme_open;
                        cx.notify();
                    })),
            )
    }

    fn theme_popover(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let current = self.config.theme.clone();
        let current_lang = self.config.language;
        div()
            .occlude()
            .absolute()
            .top(px(40.))
            .right(px(12.))
            .w(px(220.))
            .p(px(8.))
            .bg(rgb(palette.card))
            .border_1()
            .border_color(rgb(palette.border))
            .rounded(px(12.))
            .shadow_md()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(2.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.appearance_section),
            )
            .child(self.theme_choice(
                strings.theme_system,
                ThemePreference::System,
                current.clone(),
                window,
                cx,
                palette,
            ))
            .child(self.theme_choice(
                strings.theme_light,
                ThemePreference::Light,
                current.clone(),
                window,
                cx,
                palette,
            ))
            .child(self.theme_choice(
                strings.theme_dark,
                ThemePreference::Dark,
                current,
                window,
                cx,
                palette,
            ))
            .child(
                div()
                    .my(px(2.))
                    .h(px(1.))
                    .w_full()
                    .bg(rgb(palette.border)),
            )
            .child(
                div()
                    .px(px(8.))
                    .pt(px(2.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.language_section),
            )
            .child(self.language_choice(
                "lang-system",
                strings.lang_system,
                LanguagePreference::System,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(self.language_choice(
                "lang-zh",
                "简体中文",
                LanguagePreference::ZhCn,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(self.language_choice(
                "lang-en",
                "English",
                LanguagePreference::En,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.about_footer),
            )
    }

    fn theme_choice(
        &self,
        label: &'static str,
        pref: ThemePreference,
        current: ThemePreference,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let on = current == pref;
        div()
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(rgb(if on {
                palette.accent_soft
            } else {
                palette.card
            }))
            .hover(|style| style.bg(rgb(palette.accent_soft)))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_theme(pref.clone(), window, cx);
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn language_choice(
        &self,
        id: &'static str,
        label: &'static str,
        pref: LanguagePreference,
        current: LanguagePreference,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let on = current == pref;
        div()
            .id(id)
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .cursor_pointer()
            .bg(rgb(if on {
                palette.accent_soft
            } else {
                palette.card
            }))
            .hover(|style| style.bg(rgb(palette.accent_soft)))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_language(pref, window, cx);
                }),
            )
    }

    fn drop_zone(
        &self,
        _: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        v_flex()
            .h(px(210.))
            .rounded(px(16.))
            .border_1()
            .border_dashed()
            .border_color(rgb(palette.drop_border))
            .bg(rgb(palette.drop_bg))
            .items_center()
            .justify_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.pick_files(cx)),
            )
            .child(
                div()
                    .size(px(44.))
                    .rounded_full()
                    .bg(rgb(palette.card))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette.accent))
                    .child(IconName::ArrowUp),
            )
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(strings.drop_title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(palette.muted))
                    .child(drop_subtitle(self.locale, PASTE_HINT)),
            )
            .child(
                h_flex().gap(px(6.)).pt(px(4.)).children(
                    ["PNG", "JPEG", "WebP", "GIF", "TIFF"]
                        .into_iter()
                        .map(|label| {
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(rgb(palette.card))
                                .border_1()
                                .border_color(rgb(palette.border))
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(label)
                        }),
                ),
            )
    }

    fn file_list(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let progress = self.overall();
        let processed = self
            .files
            .iter()
            .filter(|file| {
                matches!(
                    file.status,
                    RowStatus::Done { .. } | RowStatus::Failed { .. } | RowStatus::Cancelled
                )
            })
            .count();
        v_flex()
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.card))
            .overflow_hidden()
            .child(
                h_flex()
                    .px(px(12.))
                    .h(px(36.))
                    .justify_between()
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .child(file_list_header(
                                locale,
                                self.running,
                                processed,
                                self.files.len(),
                            )),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(
                                Button::new("add-more")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label(strings.add_files)
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                            )
                            .child(
                                Button::new("paste")
                                    .ghost()
                                    .xsmall()
                                    .label(strings.paste)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.paste_clipboard(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("clear-top")
                                    .ghost()
                                    .xsmall()
                                    .label(strings.clear)
                                    .disabled(self.running)
                                    .on_click(cx.listener(|this, _, _, cx| this.clear_files(cx))),
                            ),
                    ),
            )
            .when(self.running, |el| {
                el.child(
                    div()
                        .h(px(3.))
                        .w_full()
                        .bg(rgb(palette.track))
                        .child(div().h_full().w(relative(progress)).bg(rgb(palette.accent))),
                )
            })
            .child(
                div()
                    .id("file-rows")
                    .max_h(px(320.))
                    .overflow_y_scroll()
                    .children(
                        self.files
                            .iter()
                            .map(|file| file_row(file, palette, locale)),
                    ),
            )
            .child(
                div()
                    .py(px(8.))
                    .text_xs()
                    .text_center()
                    .text_color(rgb(palette.muted))
                    .child(strings.drop_more_hint),
            )
    }

    fn preset_bar(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let active = self
            .config
            .presets
            .iter()
            .position(|preset| preset.id == self.config.active_preset_id)
            .unwrap_or(0);
        let renaming = self.renaming_id.clone();
        h_flex()
            .justify_between()
            .items_center()
            .child(
                h_flex()
                    .bg(rgb(palette.track))
                    .rounded(px(10.))
                    .p(px(3.))
                    .gap(px(2.))
                    .children(
                        self.config
                            .presets
                            .iter()
                            .enumerate()
                            .map(|(index, preset)| {
                                let on = index == active;
                                let builtin = preset.builtin;
                                let id = preset.id.clone();
                                let name = preset.display_name(locale).to_string();
                                let editing = renaming.as_deref() == Some(preset.id.as_str());
                                h_flex()
                                    .gap(px(2.))
                                    .px(px(4.))
                                    .py(px(2.))
                                    .rounded(px(8.))
                                    .bg(rgb(if on { palette.card } else { palette.track }))
                                    .border_1()
                                    .border_color(rgb(if on {
                                        palette.border
                                    } else {
                                        palette.track
                                    }))
                                    .child(
                                        div()
                                            .px(px(6.))
                                            .py(px(2.))
                                            .cursor_pointer()
                                            .text_sm()
                                            .when(!editing, |el| el.child(name.clone()))
                                            .when(editing, |el| {
                                                el.w(px(96.)).child(Input::new(&self.rename_input))
                                            })
                                            .on_mouse_up(
                                                MouseButton::Left,
                                                cx.listener(move |this, _, window, cx| {
                                                    if this.renaming_id.is_none() {
                                                        this.select_preset(index, window, cx);
                                                    }
                                                }),
                                            ),
                                    )
                                    .when(builtin, |el| {
                                        el.child(
                                            div()
                                                .px(px(4.))
                                                .text_xs()
                                                .text_color(rgb(palette.accent))
                                                .child(strings.builtin_badge),
                                        )
                                    })
                                    .when(on && !builtin, |el| {
                                        let id_edit = id.clone();
                                        el.child(
                                            Button::new(SharedString::from(format!("rename-{id}")))
                                                .ghost()
                                                .xsmall()
                                                .label(strings.rename_short)
                                                .tooltip(strings.rename_tooltip)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.begin_rename(
                                                            id_edit.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                        )
                                    })
                                    .when(on && !builtin, |el| {
                                        el.child(
                                            Button::new(SharedString::from(format!("del-{id}")))
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::Close)
                                                .tooltip(strings.delete_preset_tooltip)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.delete_preset(&id, window, cx);
                                                    },
                                                )),
                                        )
                                    })
                            }),
                    )
                    .child(
                        Button::new("add-preset")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Plus)
                            .tooltip(strings.new_preset_tooltip)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.add_preset(window, cx)),
                            ),
                    ),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(div().size(px(6.)).rounded_full().bg(rgb(palette.accent)))
                    .child(strings.autosave_hint),
            )
    }

    fn settings(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(860.);
        let left = self.left_column(window, cx, palette, options);
        let right = self.right_column(window, cx, palette, options);
        if narrow {
            v_flex()
                .gap(px(12.))
                .child(left)
                .child(right)
                .into_any_element()
        } else {
            h_flex()
                .gap(px(12.))
                .items_start()
                .child(div().flex_1().min_w(px(0.)).child(left))
                .child(div().w(relative(0.5)).child(right))
                .into_any_element()
        }
    }

    fn left_column(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let (sub_example, suffix_example) = example_names(options);
        v_flex()
            .gap(px(12.))
            .child(self.level_card(cx, palette, options))
            .child(self.save_card(window, cx, palette, options, &sub_example, &suffix_example))
    }

    fn level_card(
        &self,
        _cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child(strings.compression_level_title),
                                )
                                .child(parameter_help(
                                    "info-level",
                                    strings.compression_level_help,
                                )),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.accent))
                                .child(options.compression_level.to_string()),
                        ),
                )
                .child(Slider::new(&self.slider))
                .child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(palette.muted))
                        .child(strings.level_fast)
                        .child(strings.level_smallest),
                ),
        )
    }

    fn save_card(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
        sub_example: &str,
        suffix_example: &str,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let custom = options.save_mode == SaveMode::Custom;
        let has_subfolder = options.add_subfolder
            && ghostie_core::safe_subfolder(&options.subfolder_name).is_some();
        let has_suffix =
            options.add_suffix && !ghostie_core::safe_suffix(&options.suffix).is_empty();
        let saves_new = custom || has_subfolder || has_suffix;
        card(palette).child(
            v_flex()
                .gap(px(10.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                            parameter_label(
                                "info-save",
                                strings.save_into_title,
                                strings.save_into_help,
                            ),
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if saves_new {
                                    palette.muted
                                } else {
                                    palette.warn
                                }))
                                .child(if saves_new {
                                    strings.saves_new_file
                                } else {
                                    strings.overwrites_original
                                }),
                        ),
                )
                .child(self.save_mode_switch(cx, palette, options))
                .when(custom, |el| {
                    el.child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .child(div().flex_1().child(Input::new(&self.directory_input)))
                            .child(
                                Button::new("pick-dir")
                                    .small()
                                    .label(strings.browse_dir)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.pick_dir(window, cx)),
                                    ),
                            ),
                    )
                })
                .child(self.check_row(
                    "subfolder",
                    strings.add_subfolder,
                    sub_example,
                    options.add_subfolder,
                    &self.subfolder_input,
                    cx,
                    palette,
                    |opts, on| opts.add_subfolder = on,
                ))
                .child(self.check_row(
                    "suffix",
                    strings.add_suffix,
                    suffix_example,
                    options.add_suffix,
                    &self.suffix_input,
                    cx,
                    palette,
                    |opts, on| opts.add_suffix = on,
                )),
        )
    }

    fn save_mode_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let custom = options.save_mode == SaveMode::Custom;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(10.))
            .p(px(3.))
            .gap(px(4.))
            .child(self.mode_chip(
                "save-original",
                strings.save_original_mode,
                !custom,
                palette,
                cx,
                false,
            ))
            .child(self.mode_chip(
                "save-custom",
                strings.save_custom_mode,
                custom,
                palette,
                cx,
                true,
            ))
    }

    fn mode_chip(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
        custom: bool,
    ) -> impl IntoElement {
        div()
            .id(id)
            .flex_1()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(8.))
            .text_center()
            .text_sm()
            .cursor_pointer()
            .bg(rgb(if on { palette.accent } else { palette.track }))
            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.update_options(cx, |opts| {
                        opts.save_mode = if custom {
                            SaveMode::Custom
                        } else {
                            SaveMode::Original
                        };
                    });
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    fn check_row(
        &self,
        id: &'static str,
        label: &'static str,
        example: &str,
        checked: bool,
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
        palette: &Palette,
        set: impl Fn(&mut OptimizeOptions, bool) + 'static,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let example = example.to_string();
        let (help_id, help) = if id == "subfolder" {
            ("info-subfolder", strings.subfolder_help)
        } else {
            ("info-suffix", strings.suffix_help)
        };
        h_flex()
            .items_center()
            .gap(px(8.))
            .child(
                Checkbox::new(id)
                    .label(label)
                    .checked(checked)
                    .on_change(cx.listener(move |this, value: &bool, _, cx| {
                        let on = *value;
                        this.update_options(cx, |opts| set(opts, on));
                    })),
            )
            .child(parameter_help(help_id, help))
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(example),
            )
            .child(div().w(px(120.)).child(Input::new(input)))
    }

    fn right_column(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        v_flex()
            .gap(px(12.))
            .child(self.format_card(cx, palette, options))
            .child(self.resize_card(palette, options))
            .child(self.advanced_card(cx, palette, options))
    }

    fn format_card(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let open = matches!(self.menu, Some(PopMenu::Format));
        card(palette).child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .child(strings.output_format_title),
                        )
                        .child(parameter_help("info-format", strings.output_format_help)),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            Button::new("format-menu")
                                .small()
                                .label(options.output_format.label_in(locale).to_string())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.menu = match this.menu {
                                        Some(PopMenu::Format) => None,
                                        _ => Some(PopMenu::Format),
                                    };
                                    cx.notify();
                                })),
                        )
                        .when(open, |el| {
                            el.child(
                                self.option_menu(
                                    cx,
                                    palette,
                                    OutputFormat::all()
                                        .iter()
                                        .copied()
                                        .map(|format| {
                                            (
                                                format.label_in(locale).to_string(),
                                                format == options.output_format,
                                                MenuPick::Format(format),
                                            )
                                        })
                                        .collect(),
                                ),
                            )
                        }),
                ),
        )
    }

    fn resize_card(&self, palette: &Palette, options: &OptimizeOptions) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .justify_between()
                        .child(
                            div()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .child(parameter_label(
                                    "info-resize",
                                    strings.resize_title,
                                    strings.resize_help,
                                )),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(strings.keep_original_size_hint),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(palette.muted))
                                .child(strings.width_label),
                        )
                        .child(
                            div()
                                .w(px(88.))
                                .child(Input::new(&self.width_input).id("resize-width")),
                        )
                        .child(div().text_color(rgb(palette.muted)).child("×"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(palette.muted))
                                .child(strings.height_label),
                        )
                        .child(div().w(px(88.)).child(Input::new(&self.height_input))),
                )
                .child(div().text_xs().text_color(rgb(palette.muted)).child(
                    if options.resize_width == 0 && options.resize_height == 0 {
                        strings.resize_hint_both_zero.to_string()
                    } else if options.resize_width == 0 || options.resize_height == 0 {
                        strings.resize_hint_one_side.to_string()
                    } else {
                        strings.resize_hint_exact.to_string()
                    },
                )),
        )
    }

    fn advanced_card(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(10.))
                .child(
                    div()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(strings.advanced_title),
                )
                .child(self.labeled_row(
                    palette,
                    strings.strip_title,
                    "info-strip",
                    strings.strip_help,
                    self.strip_switch(cx, palette, options),
                ))
                .child(self.labeled_row(
                    palette,
                    strings.interlace_title,
                    "info-interlace",
                    strings.interlace_help,
                    self.interlace_switch(cx, palette, options),
                ))
                .child(
                    self.toggle_row("zopfli", true, options.zopfli, palette, cx, |opts, on| {
                        opts.zopfli = on
                    }),
                )
                .child(self.toggle_row(
                    "alpha",
                    false,
                    options.optimize_alpha,
                    palette,
                    cx,
                    |opts, on| opts.optimize_alpha = on,
                ))
                .child(self.toggle_row(
                    "mtime",
                    false,
                    options.preserve_timestamps,
                    palette,
                    cx,
                    |opts, on| opts.preserve_timestamps = on,
                ))
                .child(self.toggle_row(
                    "keep",
                    false,
                    options.keep_original_if_bigger,
                    palette,
                    cx,
                    |opts, on| opts.keep_original_if_bigger = on,
                ))
                .child(self.threads_row(cx, palette, options)),
        )
    }

    fn strip_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(8.))
            .p(px(2.))
            .children(StripMode::all().iter().copied().map(|mode| {
                let on = options.strip == mode;
                div()
                    .px(px(8.))
                    .py(px(3.))
                    .rounded(px(6.))
                    .text_xs()
                    .cursor_pointer()
                    .bg(rgb(if on { palette.accent } else { palette.track }))
                    .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
                    .child(mode.label_in(locale))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            this.update_options(cx, |opts| opts.strip = mode);
                        }),
                    )
            }))
    }

    fn interlace_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(8.))
            .p(px(2.))
            .children(
                [InterlaceMode::Off, InterlaceMode::Adam7]
                    .into_iter()
                    .map(|mode| {
                        let on = options.interlace == mode;
                        div()
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(rgb(if on { palette.accent } else { palette.track }))
                            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
                            .child(mode.label_in(locale))
                            .on_mouse_up(
                                MouseButton::Left,
                                cx.listener(move |this, _, _, cx| {
                                    this.update_options(cx, |opts| opts.interlace = mode);
                                }),
                            )
                    }),
            )
    }

    fn toggle_row(
        &self,
        id: &'static str,
        zopfli: bool,
        checked: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
        set: impl Fn(&mut OptimizeOptions, bool) + 'static,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let (title, hint) = if zopfli {
            (strings.zopfli_title, Some(strings.zopfli_slow_badge))
        } else if id == "alpha" {
            (strings.alpha_title, None)
        } else if id == "mtime" {
            (strings.mtime_title, None)
        } else {
            (strings.keep_bigger_title, None)
        };
        let (help_id, help) = match id {
            "zopfli" => ("info-zopfli", strings.zopfli_help),
            "alpha" => ("info-alpha", strings.alpha_help),
            "mtime" => ("info-mtime", strings.mtime_help),
            _ => ("info-keep", strings.keep_bigger_help),
        };
        h_flex()
            .justify_between()
            .items_center()
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(div().text_sm().child(parameter_label(help_id, title, help)))
                    .when_some(hint, |el, hint| {
                        el.child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded_full()
                                .text_xs()
                                .bg(rgb(0xFDE8D8))
                                .text_color(rgb(palette.warn))
                                .child(hint),
                        )
                    }),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .small()
                    .color(rgb(palette.accent))
                    .accessibility_label(title)
                    .on_change(cx.listener(move |this, value: &bool, _, cx| {
                        let on = *value;
                        this.update_options(cx, |opts| set(opts, on));
                    })),
            )
    }

    fn threads_row(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let open = matches!(self.menu, Some(PopMenu::Threads));
        let choices = thread_choices();
        h_flex()
            .justify_between()
            .items_center()
            .child(div().text_sm().child(parameter_label(
                "info-threads",
                strings.threads_title,
                strings.threads_help,
            )))
            .child(
                div()
                    .relative()
                    .child(
                        Button::new("threads-menu")
                            .small()
                            .label(options.threads.label_in(locale))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.menu = match this.menu {
                                    Some(PopMenu::Threads) => None,
                                    _ => Some(PopMenu::Threads),
                                };
                                cx.notify();
                            })),
                    )
                    .when(open, |el| {
                        let current = options.threads;
                        el.child(
                            self.option_menu(
                                cx,
                                palette,
                                choices
                                    .into_iter()
                                    .map(|choice| {
                                        let on = choice == current;
                                        (choice.label_in(locale), on, MenuPick::Threads(choice))
                                    })
                                    .collect(),
                            ),
                        )
                    }),
            )
    }

    fn option_menu(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        items: Vec<(String, bool, MenuPick)>,
    ) -> impl IntoElement {
        div()
            .absolute()
            .when(matches!(self.menu, Some(PopMenu::Threads)), |el| {
                el.bottom(px(30.))
            })
            .when(!matches!(self.menu, Some(PopMenu::Threads)), |el| {
                el.top(px(34.))
            })
            .right(px(0.))
            .child(
                deferred(
                    div()
                        .occlude()
                        .min_w(px(140.))
                        .p(px(4.))
                        .bg(rgb(palette.card))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .rounded(px(10.))
                        .shadow_md()
                        .flex()
                        .flex_col()
                        .children(items.into_iter().map(|(label, on, pick)| {
                            div()
                                .px(px(8.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .text_sm()
                                .cursor_pointer()
                                .bg(rgb(if on {
                                    palette.accent_soft
                                } else {
                                    palette.card
                                }))
                                .hover(|style| style.bg(rgb(palette.accent_soft)))
                                .child(label)
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.menu = None;
                                        match pick {
                                            MenuPick::Format(format) => {
                                                this.update_options(cx, |opts| {
                                                    opts.output_format = format
                                                });
                                            }
                                            MenuPick::Threads(threads) => {
                                                this.update_options(cx, |opts| {
                                                    opts.threads = threads
                                                });
                                            }
                                        }
                                    }),
                                )
                        })),
                )
                .with_priority(10),
            )
    }

    fn labeled_row(
        &self,
        palette: &Palette,
        label: &'static str,
        help_id: &'static str,
        help: &'static str,
        control: impl IntoElement,
    ) -> impl IntoElement {
        let _ = palette;
        h_flex()
            .justify_between()
            .items_center()
            .child(div().text_sm().child(parameter_label(help_id, label, help)))
            .child(control)
    }

    fn footer(
        &self,
        _: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let (text, pct) = self.summary();
        let empty = self.files.is_empty();
        let label = self.primary_label();
        h_flex()
            .px(px(16.))
            .h(px(56.))
            .justify_between()
            .items_center()
            .border_t_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.card))
            .child(
                h_flex()
                    .gap(px(8.))
                    .items_center()
                    .child(div().text_sm().text_color(rgb(palette.muted)).child(text))
                    .when_some(pct, |el, pct| {
                        el.child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .text_xs()
                                .bg(rgb(palette.accent_soft))
                                .text_color(rgb(palette.accent))
                                .child(pct),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap(px(8.))
                    .child(
                        Button::new("reveal")
                            .small()
                            .label(reveal_label(self.locale))
                            .disabled(empty)
                            .on_click(cx.listener(|this, _, _, _| this.reveal())),
                    )
                    .child(
                        Button::new("clear")
                            .small()
                            .label(strings.clear)
                            .disabled(empty || self.running)
                            .on_click(cx.listener(|this, _, _, cx| this.clear_files(cx))),
                    )
                    .child(
                        Button::new("primary-go")
                            .small()
                            .success()
                            .label(label.to_string())
                            .icon(IconName::Play)
                            .disabled(empty && !self.running)
                            .on_click(cx.listener(|this, _, _, cx| this.on_primary(cx))),
                    ),
            )
    }
}

enum MenuPick {
    Format(OutputFormat),
    Threads(ThreadSetting),
}

fn parameter_help(id: &'static str, help: &'static str) -> impl IntoElement {
    Button::new(id).ghost().xsmall().label("?").tooltip(help)
}

fn parameter_label(id: &'static str, label: &'static str, help: &'static str) -> impl IntoElement {
    h_flex()
        .gap(px(4.))
        .items_center()
        .child(label)
        .child(parameter_help(id, help))
}

fn card(palette: &Palette) -> gpui_kit::Div {
    div()
        .p(px(14.))
        .bg(rgb(palette.card))
        .border_1()
        .border_color(rgb(palette.border))
        .rounded(px(14.))
}

fn file_row(file: &FileRow, palette: &Palette, locale: Locale) -> impl IntoElement {
    let strings = tr(locale);
    let running = matches!(file.status, RowStatus::Running { .. });
    let bg = if running {
        palette.accent_soft
    } else {
        palette.card
    };
    let dims = match (file.width, file.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w}×{h}"),
        _ => {
            if file.format_label.is_empty() {
                strings.reading_dims.into()
            } else {
                file.format_label.to_string()
            }
        }
    };
    let original = file
        .original_size
        .map(format_bytes)
        .unwrap_or_else(|| "…".into());
    let (right, detail) = match &file.status {
        RowStatus::Running { .. } => (strings.status_running.into(), None),
        RowStatus::Done { new_size, kept, .. } => {
            let detail = if *kept {
                Some(strings.status_kept_original.into())
            } else {
                file.original_size
                    .map(|size| size_change_label(locale, size, *new_size))
            };
            (format!("{original} → {}", format_bytes(*new_size)), detail)
        }
        RowStatus::Failed { message } => (strings.status_failed.into(), Some(message.clone())),
        RowStatus::Cancelled => (strings.status_cancelled.into(), None),
        RowStatus::Pending => (strings.status_pending.into(), None),
        RowStatus::Probing => (strings.status_probing.into(), None),
    };
    v_flex()
        .px(px(12.))
        .py(px(8.))
        .bg(rgb(bg))
        .border_b_1()
        .border_color(rgb(palette.row_line))
        .gap(px(6.))
        .child(
            h_flex()
                .gap(px(10.))
                .items_center()
                .child(thumb(file, palette))
                .child(
                    v_flex()
                        .flex_1()
                        .min_w(px(0.))
                        .child(div().text_sm().truncate().child(file.name.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(row_meta_line(locale, &dims, &original)),
                        ),
                )
                .child(
                    v_flex()
                        .items_end()
                        .gap(px(2.))
                        .max_w(relative(0.5))
                        .child(
                            div()
                                .text_sm()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .child(right),
                        )
                        .when_some(detail, |el, detail| {
                            el.child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(
                                        if matches!(file.status, RowStatus::Failed { .. }) {
                                            palette.danger
                                        } else if matches!(
                                            file.status,
                                            RowStatus::Done { kept: false, .. }
                                        ) {
                                            palette.accent
                                        } else {
                                            palette.muted
                                        },
                                    ))
                                    .child(detail),
                            )
                        }),
                )
                .child(status_mark(&file.status, palette)),
        )
}

fn thumb(file: &FileRow, palette: &Palette) -> gpui_kit::AnyElement {
    if let Some(path) = &file.thumb {
        img(path.as_path())
            .size(px(36.))
            .rounded(px(8.))
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    } else {
        let color = match file.format_label.as_ref() {
            "JPEG" => 0xE08A3C,
            "WebP" => 0x3C7CA8,
            "GIF" => 0x8A6BB8,
            "BMP" => 0x7D8480,
            "TIFF" => 0x3C8A86,
            "AVIF" => 0xC45A78,
            _ => palette.accent,
        };
        div()
            .size(px(36.))
            .rounded(px(8.))
            .bg(rgb(color))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(0xFFFFFF))
            .text_xs()
            .child(if file.format_label.is_empty() {
                "IMG".to_string()
            } else {
                file.format_label.chars().take(3).collect::<String>()
            })
            .into_any_element()
    }
}

fn status_mark(status: &RowStatus, palette: &Palette) -> impl IntoElement {
    let (text, color) = match status {
        RowStatus::Done { .. } => ("✓", palette.accent),
        RowStatus::Failed { .. } => ("!", palette.danger),
        RowStatus::Cancelled => ("–", palette.muted),
        RowStatus::Running { .. } => ("…", palette.accent),
        RowStatus::Pending | RowStatus::Probing => ("–", palette.muted),
    };
    div().w(px(16.)).text_color(rgb(color)).child(text)
}

fn subscribe_text(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<GhostApp>,
    apply: impl Fn(&mut OptimizeOptions, String) + 'static + Clone,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        move |_this, state, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let value = state.read(cx).value().to_string();
            let apply = apply.clone();
            cx.defer_in(window, move |this, _, cx| {
                if this.mute {
                    return;
                }
                this.update_options(cx, |opts| apply(opts, value));
            });
        },
    )
}

fn set_input(input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut gpui_kit::App) {
    let value = value.to_string();
    input.update(cx, |state, cx| {
        state.set_value(value, window, cx);
    });
}

fn set_placeholder(
    input: &Entity<InputState>,
    placeholder: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let placeholder = placeholder.to_string();
    input.update(cx, |state, cx| {
        state.set_placeholder(placeholder, window, cx);
    });
}

fn resolve_language(pref: LanguagePreference) -> Locale {
    #[cfg(test)]
    if pref == LanguagePreference::System {
        return Locale::ZhCn;
    }
    pref.resolve()
}

fn valid_dimension_input(value: &str) -> bool {
    value.is_empty()
        || (value.bytes().all(|b| b.is_ascii_digit())
            && value.parse::<u32>().is_ok_and(|n| n <= 32768))
}

fn thread_choices() -> Vec<ThreadSetting> {
    let mut choices = vec![ThreadSetting::Auto];
    for n in [1usize, 2, 4, 8, 12, 16] {
        choices.push(ThreadSetting::Fixed(n));
    }
    choices
}

fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}

fn unique_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

fn path_from_clipboard_line(line: &str) -> Option<PathBuf> {
    let line = line.trim().trim_matches('"').trim();
    if line.is_empty() {
        return None;
    }
    let decoded = if let Some(uri) = line
        .strip_prefix("file://localhost")
        .or_else(|| line.strip_prefix("file://"))
    {
        percent_decode(uri)
    } else {
        line.to_string()
    };
    let path = PathBuf::from(decoded);
    path.exists().then_some(path)
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            if let Ok(value) = u8::from_str_radix(
                std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or(""),
                16,
            ) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("-R")
            .arg(path)
            .spawn();
    }
    #[cfg(target_os = "windows")]
    {
        let _ = std::process::Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent().unwrap_or(path).to_path_buf()
        };
        let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::test::TestWindowExt;
    use gpui_kit::TestAppContext;

    fn test_app(
        cx: &mut TestAppContext,
    ) -> (
        gpui_kit::AnyWindowHandle,
        Entity<GhostApp>,
        tempfile::TempDir,
    ) {
        let dir = tempfile::tempdir().unwrap();
        cx.update(gpui_kit::init);
        let (handle, app) = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Default::default(),
                        size: size(px(980.), px(880.)),
                    })),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    cx.new(|cx| {
                        GhostApp::new_with_config_path(window, cx, dir.path().join("config.json"))
                    })
                },
            )
            .unwrap()
        });
        (handle, app, dir)
    }

    fn with_app(
        cx: &mut TestAppContext,
        test: impl FnOnce(&mut GhostApp, &mut Window, &mut Context<GhostApp>),
    ) {
        let (handle, app, _dir) = test_app(cx);
        cx.update_window(handle, |_, window, cx| {
            app.update(cx, |app, cx| test(app, window, cx))
        })
        .unwrap();
    }

    #[gpui_kit::test]
    fn theme_switch_persists_and_updates_palette(cx: &mut TestAppContext) {
        with_app(cx, |app, window, cx| {
            for pref in [
                ThemePreference::Dark,
                ThemePreference::Light,
                ThemePreference::Dark,
            ] {
                let dark = pref == ThemePreference::Dark;
                app.set_theme(pref.clone(), window, cx);
                assert_eq!(cx.theme().mode.is_dark(), dark);
                assert_eq!(load_config_from(&app.config_path).theme, pref);
            }
        });
    }

    #[gpui_kit::test]
    fn language_switch_persists_and_updates_ui(cx: &mut TestAppContext) {
        with_app(cx, |app, window, cx| {
            app.set_language(LanguagePreference::En, window, cx);
            assert_eq!(app.locale, Locale::En);
            assert_eq!(
                load_config_from(&app.config_path).language,
                LanguagePreference::En
            );
            assert_eq!(app.primary_label(), "Compress");
            assert!(app.summary().0.starts_with("Drop images to start"));
            assert_eq!(
                app.subfolder_input.read(cx).presentation().placeholder(),
                &SharedString::from("Folder name")
            );
            assert_eq!(app.config.active().display_name(app.locale), "Default");

            app.set_language(LanguagePreference::ZhCn, window, cx);
            assert_eq!(app.locale, Locale::ZhCn);
            assert_eq!(
                load_config_from(&app.config_path).language,
                LanguagePreference::ZhCn
            );
            assert_eq!(app.primary_label(), "开始压缩");
            assert!(app.summary().0.starts_with("拖入图片即可开始"));
            assert_eq!(
                app.subfolder_input.read(cx).presentation().placeholder(),
                &SharedString::from("文件夹名称")
            );
            assert_eq!(app.config.active().display_name(app.locale), "默认");
        });
    }

    #[gpui_kit::test]
    fn file_picker_can_cancel_without_blocking_the_app(cx: &mut TestAppContext) {
        let (_handle, app, _dir) = test_app(cx);
        app.update(cx, |app, cx| app.pick_files(cx));
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|options| {
            assert!(options.files && options.directories && options.multiple);
            None
        });
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert!(app.files.is_empty());
            assert!(app.banner.is_none());
        });
    }

    #[gpui_kit::test]
    fn directory_picker_updates_widgets_and_saved_config(cx: &mut TestAppContext) {
        let (handle, app, dir) = test_app(cx);
        cx.update_window(handle, |_, window, cx| {
            app.update(cx, |app, cx| app.pick_dir(window, cx))
        })
        .unwrap();
        assert!(cx.did_prompt_for_paths());
        cx.simulate_path_prompt_response(|options| {
            assert!(!options.files && options.directories && !options.multiple);
            Some(vec![dir.path().to_path_buf()])
        });
        cx.run_until_parked();
        app.read_with(cx, |app, cx| {
            assert_eq!(app.options().save_mode, SaveMode::Custom);
            assert_eq!(
                app.directory_input.read(cx).value(),
                dir.path().to_string_lossy().as_ref()
            );
            assert_eq!(
                load_config_from(&app.config_path)
                    .active()
                    .options
                    .custom_directory,
                dir.path().to_string_lossy()
            );
        });
    }

    #[gpui_kit::test]
    fn new_preset_name_is_committed_to_disk(cx: &mut TestAppContext) {
        let (handle, app, _dir) = test_app(cx);
        cx.update_window(handle, |_, window, cx| {
            window.click("add-preset", cx);
            window.press("cmd-a", cx);
            window.input("回归测试", cx);
            window.press("enter", cx);
        })
        .unwrap();
        cx.run_until_parked();
        app.read_with(cx, |app, _| {
            assert_eq!(app.config.active().name, "回归测试");
            assert_eq!(load_config_from(&app.config_path).active().name, "回归测试");
        });
    }

    fn row(id: u64, status: RowStatus) -> FileRow {
        FileRow {
            id,
            path: PathBuf::from(format!("{id}.png")),
            name: "image.png".into(),
            width: None,
            height: None,
            original_size: None,
            format_label: "PNG".into(),
            thumb: None,
            status,
        }
    }

    #[gpui_kit::test]
    fn late_probe_cannot_replace_completed_measurements(cx: &mut TestAppContext) {
        with_app(cx, |app, _, _| {
            app.files.push(row(1, RowStatus::Pending));
            app.apply_event(JobEvent::Finished {
                id: 1,
                outcome: ghostie_core::OptimizeOutcome {
                    output: "out.png".into(),
                    original_size: 100,
                    new_size: 50,
                    width: 32,
                    height: 24,
                    kept_original: false,
                },
            });
            app.apply_probe(
                1,
                Probe {
                    file_size: 50,
                    width: Some(64),
                    height: Some(48),
                    format: None,
                    thumbnail_png: None,
                },
            );
            assert_eq!(app.files[0].original_size, Some(100));
            assert_eq!(
                (app.files[0].width, app.files[0].height),
                (Some(32), Some(24))
            );
        });
    }

    #[gpui_kit::test]
    fn repeated_import_keeps_all_probe_receivers(cx: &mut TestAppContext) {
        with_app(cx, |app, _, cx| {
            let dir = tempfile::tempdir().unwrap();
            for i in 0..2 {
                let path = dir.path().join(format!("{i}.png"));
                fs::write(&path, encode_png_rgba(1, 1, &[255; 4]).unwrap()).unwrap();
                app.add_paths(vec![path], false, cx);
            }
            assert_eq!(app.files.len(), 2);
            assert_eq!(app.probes.len(), 2);
        });
    }

    #[gpui_kit::test]
    fn clear_does_not_detach_running_worker(cx: &mut TestAppContext) {
        with_app(cx, |app, _, cx| {
            app.files.push(row(1, RowStatus::Running { shown: 0.4 }));
            app.running = true;
            app.clear_files(cx);
            assert!(app.running);
            assert_eq!(app.files.len(), 1);
        });
    }

    #[gpui_kit::test]
    fn summary_counts_larger_outputs(cx: &mut TestAppContext) {
        with_app(cx, |app, _, _| {
            for (id, new_size) in [(1, 50), (2, 150)] {
                let mut file = row(
                    id,
                    RowStatus::Done {
                        output: "out.png".into(),
                        new_size,
                        kept: false,
                    },
                );
                file.original_size = Some(100);
                app.files.push(file);
            }
            assert_eq!(app.summary().1.as_deref(), Some("体积未变"));
            assert!(app.summary().0.contains("共节省 0 B"));
        });
    }

    #[test]
    fn literal_percent_in_clipboard_path_is_not_url_decoded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo%20one.png");
        fs::write(&path, b"test").unwrap();
        assert_eq!(
            path_from_clipboard_line(path.to_str().unwrap()),
            Some(path.clone())
        );
        let uri = format!("file://{}", path.to_string_lossy().replace('%', "%25"));
        assert_eq!(path_from_clipboard_line(&uri), Some(path));
    }

    #[test]
    fn dimension_validation_rejects_text_overflow_and_huge_allocations() {
        for valid in ["", "0", "1920", "32768"] {
            assert!(valid_dimension_input(valid));
        }
        for invalid in ["-1", "12px", "1.5", "32769", "99999999999999999"] {
            assert!(!valid_dimension_input(invalid));
        }
    }

    #[gpui_kit::test]
    fn clicking_size_input_keeps_focus_and_accepts_text(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (handle, app) = cx.update(|cx| {
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds {
                        origin: Default::default(),
                        size: size(px(980.), px(880.)),
                    })),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    cx.new(|cx| {
                        GhostApp::new_with_config_path(
                            window,
                            cx,
                            std::env::temp_dir()
                                .join(format!("ghostie-ui-test-{}.json", std::process::id())),
                        )
                    })
                },
            )
            .unwrap()
        });
        cx.update_window(handle, |_, window, cx| {
            window.click("resize-width", cx);
            window.input("320", cx);
            assert!(app.read(cx).width_input.read(cx).value().contains("320"));
        })
        .unwrap();
    }
}
