//! App construction, widget syncing, presets, theme and language.

use std::path::PathBuf;

use ghostie_core::{
    config_file_path, load_config_from, save_config_to, set_current_locale, LanguagePreference,
    Locale, OptimizeOptions, Preset, SaveMode, ThemePreference, DEFAULT_PRESET_ID,
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::component::{set_locale, Theme, ThemeMode};
use gpui_kit::prelude::*;
use gpui_kit::{Entity, Subscription, Window};
use std::time::Duration;

use crate::i18n::{new_preset_name, tr};

use crate::app::platform::unique_millis;
use crate::app::theme::is_dark;
use crate::app::{
    Banner, BatchPhase, BatchState, GhostApp, OverwriteConsent, OverwritePrompt, PopMenu,
    SettingsSection,
};

impl GhostApp {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self::new_with_config_path(window, cx, config_file_path())
    }

    pub(super) fn new_with_config_path(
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
        let quality_slider = cx.new(|_| {
            SliderState::new()
                .min(1.0)
                .max(100.0)
                .step(1.0)
                .default_value(f32::from(current_quality(&opts).unwrap_or(82)))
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
                    this.update_options_debounced(cx, |opts| opts.compression_level = value);
                });
            },
        );
        let quality_sub = cx.subscribe_in(
            &quality_slider,
            window,
            |_this, state, event: &SliderEvent, window, cx| {
                if !matches!(event, SliderEvent::Change(_)) {
                    return;
                }
                let value = state.read(cx).value().start().round().clamp(1.0, 100.0) as u8;
                cx.defer_in(window, move |this, _, cx| {
                    if this.mute {
                        return;
                    }
                    this.update_options_debounced(cx, |opts| set_current_quality(opts, value));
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
            quality_slider,
            subfolder_input,
            suffix_input,
            width_input,
            height_input,
            directory_input,
            rename_input,
            renaming_id: None,
            mute: false,
            batch: BatchState::Idle,
            probes: Vec::new(),
            scans: Vec::new(),
            previous_outputs: Default::default(),
            cache: tempfile::Builder::new()
                .prefix("ghostie-session-")
                .tempdir()
                .ok(),
            polling: false,
            save_task: None,
            menu: None,
            settings_open: false,
            settings_section: SettingsSection::CompressionOutput,
            settings_compression_scroll: Default::default(),
            settings_general_scroll: Default::default(),
            advanced_expanded: false,
            overwrite_prompt: None,
            applied_dark: None,
            banner: None,
            _subs: vec![
                slider_sub,
                quality_sub,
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

    pub(super) fn options(&self) -> OptimizeOptions {
        self.config.active().options.clone()
    }

    pub(super) const fn is_running(&self) -> bool {
        self.batch.is_active()
    }

    pub(super) const fn is_stopping(&self) -> bool {
        self.batch.is_stopping()
    }

    pub(super) const fn batch_phase(&self) -> BatchPhase {
        self.batch.phase()
    }

    pub(super) const fn confirm_overwrite_open(&self) -> bool {
        self.overwrite_prompt.is_some()
    }

    pub(super) fn open_settings(&mut self, cx: &mut Context<Self>) {
        self.commit_rename(cx);
        self.settings_section = SettingsSection::CompressionOutput;
        self.settings_open = true;
        self.menu = None;
        cx.notify();
    }

    pub(super) fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(cx);
        self.menu = None;
        self.settings_open = false;
        self.focus.focus(window, cx);
        cx.notify();
    }

    pub(super) fn toggle_advanced(&mut self, cx: &mut Context<Self>) {
        self.advanced_expanded = !self.advanced_expanded;
        if !self.advanced_expanded && matches!(self.menu, Some(PopMenu::Threads)) {
            self.menu = None;
        }
        cx.notify();
    }

    /// Pop the topmost active UI layer in strict priority order on Escape (`CloseSheet`).
    pub(super) fn dismiss_top_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.overwrite_prompt.is_some() {
            self.cancel_overwrite(window, cx);
        } else if self.menu.is_some() {
            self.menu = None;
            cx.notify();
        } else if self.renaming_id.is_some() {
            self.commit_rename(cx);
            self.focus.focus(window, cx);
            cx.notify();
        } else if self.settings_open {
            self.close_settings(window, cx);
        }
    }

    pub(super) fn select_settings_section(
        &mut self,
        section: SettingsSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings_section == section {
            return;
        }
        self.commit_rename(cx);
        self.menu = None;
        self.settings_section = section;
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Change the active preset and save it right away.
    pub(super) fn update_options(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut OptimizeOptions),
    ) {
        self.apply_options(cx, mutate, false);
    }

    /// Change the active preset and save it once typing or dragging pauses,
    /// instead of rewriting and fsyncing the config on every keystroke.
    pub(super) fn update_options_debounced(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut OptimizeOptions),
    ) {
        self.apply_options(cx, mutate, true);
    }

    fn apply_options(
        &mut self,
        cx: &mut Context<Self>,
        mutate: impl FnOnce(&mut OptimizeOptions),
        debounce: bool,
    ) {
        if self.mute {
            return;
        }
        let preset = self.config.active_mut();
        let was_overwriting = preset.options.overwrites_originals();
        let mut next = preset.options.clone();
        mutate(&mut next);
        let next = next.normalized();
        let now_overwriting = next.overwrites_originals();
        preset.options = next;
        if !was_overwriting && now_overwriting {
            self.overwrite_prompt = Some(OverwritePrompt::SettingChange);
        } else if !now_overwriting {
            self.overwrite_prompt = None;
        }
        if debounce {
            self.save_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
                let _ = this.update(cx, |this, cx| this.save_now(cx));
            }));
        } else {
            self.save_now(cx);
        }
        cx.notify();
    }

    pub(super) fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save_task = None;
        if let Err(err) = save_config_to(&self.config, &self.config_path) {
            self.banner = Some(Banner::ConfigSaveFailed(err.to_string()));
            cx.notify();
        }
    }

    pub(super) fn confirm_overwrite(&mut self, cx: &mut Context<Self>) {
        if self.overwrite_prompt.take() == Some(OverwritePrompt::BatchStart) {
            // Consent covers this one batch only.
            self.start_batch_with(OverwriteConsent::ConfirmedForBatch, cx);
        }
        cx.notify();
    }

    pub(super) fn cancel_overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(prompt) = self.overwrite_prompt.take() else {
            return;
        };
        if prompt == OverwritePrompt::BatchStart {
            cx.notify();
            return;
        }
        self.update_options(cx, |opts| {
            opts.add_suffix = true;
            if ghostie_core::safe_suffix(&opts.suffix).is_empty() {
                opts.suffix = "-min".into();
            }
        });
        self.sync_widgets(window, cx);
        cx.notify();
    }

    /// Whether the active preset is one of the 3 built-in modes and its options
    /// have been tweaked away from that mode's reference defaults.
    pub(super) fn active_mode_is_modified(&self) -> bool {
        let active = self.config.active();
        Preset::reference_options_for_id(&active.id)
            .is_some_and(|reference| reference != active.options)
    }

    pub(super) fn reset_preset_by_id(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.commit_rename(cx);
        let reference = Preset::reference_options_for_id(id).unwrap_or_default();
        if let Some(preset) = self.config.presets.iter_mut().find(|p| p.id == id) {
            preset.options = reference;
        }
        self.menu = None;
        self.overwrite_prompt = None;
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub(super) fn reset_active_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.config.active().id.clone();
        self.reset_preset_by_id(&id, window, cx);
    }

    pub(super) fn select_preset_by_id(
        &mut self,
        id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(index) = self.config.presets.iter().position(|p| p.id == id) {
            self.select_preset(index, window, cx);
        }
    }

    pub(super) fn sync_widgets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.mute = true;
        let opts = self.options();
        self.slider.update(cx, |state, cx| {
            state.set_value(opts.compression_level as f32, window, cx);
        });
        if let Some(quality) = current_quality(&opts) {
            self.quality_slider.update(cx, |state, cx| {
                state.set_value(f32::from(quality), window, cx);
            });
        }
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

    pub(super) fn select_preset(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(preset) = self.config.presets.get(index) else {
            return;
        };
        let next_id = preset.id.clone();
        self.commit_rename(cx);
        self.menu = None;
        self.overwrite_prompt = None;
        self.config.active_preset_id = next_id;
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub(super) fn add_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.commit_rename(cx);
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

    pub(super) fn begin_rename(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        if !self.config.presets.iter().any(|preset| preset.id == id) {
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
        self.menu = None;
        self.renaming_id = Some(id);
        self.mute = true;
        set_input(&self.rename_input, &name, window, cx);
        self.mute = false;
        self.rename_input
            .update(cx, |state, cx| state.focus(window, cx));
        cx.notify();
    }

    pub(super) fn commit_rename(&mut self, cx: &mut Context<Self>) {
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
            preset.name = name;
        }
        let _ = save_config_to(&self.config, &self.config_path);
        cx.notify();
    }

    pub(super) fn delete_preset(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .config
            .presets
            .iter()
            .any(|preset| preset.id == id && preset.builtin)
        {
            return;
        }
        if self.renaming_id.as_deref() == Some(id) {
            self.renaming_id = None;
        } else {
            self.commit_rename(cx);
        }
        self.menu = None;
        self.overwrite_prompt = None;
        self.config.presets.retain(|preset| preset.id != id);
        if self.config.active_preset_id == id {
            self.config.active_preset_id = DEFAULT_PRESET_ID.into();
        }
        self.config.normalize();
        let _ = save_config_to(&self.config, &self.config_path);
        self.sync_widgets(window, cx);
        cx.notify();
    }

    pub(super) fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn sync_system_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.config.theme != ThemePreference::System {
            return;
        }
        let dark = is_dark(window.appearance());
        if self.applied_dark == Some(dark) {
            return;
        }
        self.apply_theme(window, cx);
    }

    pub(super) fn set_theme(
        &mut self,
        pref: ThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.theme = pref;
        self.applied_dark = None;
        let _ = save_config_to(&self.config, &self.config_path);
        self.apply_theme(window, cx);
        cx.notify();
    }

    pub(super) fn apply_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    pub(super) fn set_language(
        &mut self,
        pref: LanguagePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.config.language = pref;
        let _ = save_config_to(&self.config, &self.config_path);
        self.apply_language(window, cx);
        cx.notify();
    }
}

/// The quality the slider edits: the one for the chosen lossy output format.
pub(super) fn current_quality(options: &OptimizeOptions) -> Option<u8> {
    options.active_quality()
}

pub(super) fn set_current_quality(options: &mut OptimizeOptions, value: u8) {
    options.set_active_quality(value);
}

pub(super) fn subscribe_text(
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
                this.update_options_debounced(cx, |opts| apply(opts, value));
            });
        },
    )
}

pub(super) fn set_input(
    input: &Entity<InputState>,
    value: &str,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) {
    let value = value.to_string();
    input.update(cx, |state, cx| {
        state.set_value(value, window, cx);
    });
}

pub(super) fn set_placeholder(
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

pub(super) fn resolve_language(pref: LanguagePreference) -> Locale {
    #[cfg(test)]
    if pref == LanguagePreference::System {
        return Locale::ZhCn;
    }
    pref.resolve()
}

pub(super) fn valid_dimension_input(value: &str) -> bool {
    value.is_empty()
        || (value.bytes().all(|b| b.is_ascii_digit())
            && value.parse::<u32>().is_ok_and(|n| n <= 32768))
}
