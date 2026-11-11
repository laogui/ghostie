use super::*;
use std::fs;
use std::path::PathBuf;

use ghostie_core::{
    encode_png_rgba, load_config_from, JobEvent, LanguagePreference, Locale, Probe, SaveMode,
    ThemePreference,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    px, size, Bounds, Entity, InputEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, SharedString, Window, WindowBounds, WindowOptions,
};

use crate::app::platform::path_from_clipboard_line;
use crate::app::state::valid_dimension_input;
use gpui_kit::test::TestWindowExt;
use gpui_kit::TestAppContext;

#[cfg(target_os = "macos")]
const SELECT_ALL: &str = "cmd-a";
#[cfg(not(target_os = "macos"))]
const SELECT_ALL: &str = "ctrl-a";

fn test_app(
    cx: &mut TestAppContext,
) -> (
    gpui_kit::AnyWindowHandle,
    Entity<GhostApp>,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        super::bind_keys(cx);
    });
    let (handle, app) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: Default::default(),
                    size: size(px(580.), px(660.)),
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
fn fresh_install_defaults_do_not_overwrite_originals(cx: &mut TestAppContext) {
    with_app(cx, |app, _, _| {
        let opts = app.options();
        assert_eq!(opts.save_mode, SaveMode::Original);
        assert!(opts.add_suffix);
        assert_eq!(opts.suffix, "-min");
        assert!(!opts.overwrites_originals());
    });
}

#[gpui_kit::test]
fn disabling_suffix_triggers_overwrite_confirmation(cx: &mut TestAppContext) {
    with_app(cx, |app, window, cx| {
        assert!(!app.confirm_overwrite_open());
        app.update_options(cx, |opts| opts.add_suffix = false);
        assert!(app.confirm_overwrite_open());
        assert_eq!(app.overwrite_prompt, Some(OverwritePrompt::SettingChange));

        app.cancel_overwrite(window, cx);
        assert!(!app.confirm_overwrite_open());
        assert!(app.options().add_suffix);
    });
}

#[gpui_kit::test]
fn adding_files_does_not_autostart_until_primary_is_clicked(cx: &mut TestAppContext) {
    with_app(cx, |app, _, cx| {
        let dir = tempfile::tempdir().unwrap();
        let path1 = dir.path().join("a.png");
        fs::write(&path1, encode_png_rgba(1, 1, &[255; 4]).unwrap()).unwrap();

        app.add_paths(vec![path1], cx);
        assert_eq!(app.files.len(), 1);
        assert!(!app.is_running());
        assert!(matches!(
            app.files[0].status,
            RowStatus::Probing | RowStatus::Pending
        ));
        assert_eq!(app.actionable_count(), 1);
        assert_eq!(app.primary_button_text(), "开始压缩 1 张");

        // Simulate finishing the first batch, then adding a second file:
        // the second file must stay pending and not autostart.
        app.apply_event(JobEvent::Finished {
            id: app.files[0].id,
            outcome: ghostie_core::OptimizeOutcome {
                output: dir.path().join("a-min.png"),
                original_size: 100,
                new_size: 60,
                width: 1,
                height: 1,
                kept_original: false,
                action: ghostie_core::OutcomeAction::Optimized,
            },
        });
        assert!(app.all_finished());

        let path2 = dir.path().join("b.png");
        fs::write(&path2, encode_png_rgba(1, 1, &[200; 4]).unwrap()).unwrap();
        app.add_paths(vec![path2], cx);
        assert!(!app.is_running());
        assert!(!app.all_finished());
        assert_eq!(app.actionable_count(), 1);
        assert_eq!(app.primary_button_text(), "开始压缩 1 张");
    });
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
        assert_eq!(app.primary_button_text(), "Compress");
        assert!(app.summary().0.starts_with("Drop images to begin"));
        assert_eq!(
            app.subfolder_input.read(cx).presentation().placeholder(),
            &SharedString::from("Subfolder name")
        );
        assert_eq!(app.config.active().display_name(app.locale), "Balanced");

        app.set_language(LanguagePreference::ZhCn, window, cx);
        assert_eq!(app.locale, Locale::ZhCn);
        assert_eq!(
            load_config_from(&app.config_path).language,
            LanguagePreference::ZhCn
        );
        assert_eq!(app.primary_button_text(), "开始压缩");
        assert!(app.summary().0.starts_with("拖入图片即可开始"));
        assert_eq!(
            app.subfolder_input.read(cx).presentation().placeholder(),
            &SharedString::from("子文件夹名称")
        );
        assert_eq!(app.config.active().display_name(app.locale), "均衡");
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
fn releasing_a_drag_over_the_drop_zone_does_not_open_the_file_picker(cx: &mut TestAppContext) {
    let (handle, _app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let position = window.bounds().center();
        let modifiers = Modifiers::default();
        // A drag from Explorer never presses the button on this window; GPUI
        // still sees hover and mouse-up, which is what drop handlers release.
        window.dispatch_event(
            MouseMoveEvent {
                position,
                pressed_button: None,
                modifiers,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers,
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    assert!(!cx.did_prompt_for_paths());

    // Guard the other direction: a real press and release must still open it.
    cx.update_window(handle, |_, window, cx| {
        let position = window.bounds().center();
        let modifiers = Modifiers::default();
        window.dispatch_event(
            MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers,
                click_count: 1,
                first_mouse: false,
            }
            .to_platform_input(),
            cx,
        );
        window.dispatch_event(
            MouseUpEvent {
                button: MouseButton::Left,
                position,
                modifiers,
                click_count: 1,
            }
            .to_platform_input(),
            cx,
        );
        window.render_frame(cx);
    })
    .unwrap();
    assert!(cx.did_prompt_for_paths());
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
        window.click("open-settings", cx);
        window.click("add-preset", cx);
        window.press(SELECT_ALL, cx);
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

#[gpui_kit::test]
fn active_file_progress_advances_batch_before_any_file_finishes(cx: &mut TestAppContext) {
    with_app(cx, |app, _, _| {
        app.files = vec![
            row(1, RowStatus::Running { shown: 0.04 }),
            row(2, RowStatus::Running { shown: 0.04 }),
        ];
        let (_tx, rx) = std::sync::mpsc::channel();
        app.batch = BatchState::Running {
            cancel: Arc::new(AtomicBool::new(false)),
            events: rx,
            started_at: std::time::Instant::now(),
        };
        app.apply_event(JobEvent::Progress {
            id: 1,
            progress: 0.6,
        });
        app.apply_event(JobEvent::Progress {
            id: 2,
            progress: 0.2,
        });
        assert_eq!(app.processed_count(), 0);
        assert!((app.overall() - 0.4).abs() < 0.001);
        app.apply_event(JobEvent::Progress {
            id: 1,
            progress: 0.18,
        });
        assert!((app.overall() - 0.4).abs() < 0.001);
        app.files[0].status = RowStatus::Cancelled;
        assert!((app.overall() - 0.6).abs() < 0.001);
        app.files.clear();
        assert_eq!(app.overall(), 0.0);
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
                action: ghostie_core::OutcomeAction::Optimized,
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
            app.add_paths(vec![path], cx);
        }
        assert_eq!(app.files.len(), 2);
        assert_eq!(app.probes.len(), 2);
    });
}

#[gpui_kit::test]
fn clear_does_not_detach_running_worker(cx: &mut TestAppContext) {
    with_app(cx, |app, _, cx| {
        app.files.push(row(1, RowStatus::Running { shown: 0.4 }));
        let (_tx, rx) = std::sync::mpsc::channel();
        app.batch = BatchState::Running {
            cancel: Arc::new(AtomicBool::new(false)),
            events: rx,
            started_at: std::time::Instant::now(),
        };
        app.clear_files(cx);
        assert!(app.is_running());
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
                    action: ghostie_core::OutcomeAction::Optimized,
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
                    size: size(px(580.), px(660.)),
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
        window.click("open-settings", cx);
        window.click("resize-width", cx);
        window.input("320", cx);
        assert!(app.read(cx).width_input.read(cx).value().contains("320"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn clicking_settings_background_blurs_size_input_without_losing_its_value(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        window.click("resize-width", cx);
        window.press(SELECT_ALL, cx);
        window.input("320", cx);
        assert_eq!(window.find("resize-width").focused(), Some(true));
        // The scroll area's left padding is outside every input and card.
        window.click_at(
            "settings-compression-scroll",
            gpui_kit::point(px(4.), px(4.)),
            cx,
        );
        assert_eq!(window.find("resize-width").focused(), Some(false));
        assert!(app.read(cx).focus.is_focused(window));
        window.input("7", cx);
        assert_eq!(app.read(cx).width_input.read(cx).value().as_str(), "320");
    })
    .unwrap();
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.options().resize_width, 320);
    });
}

#[gpui_kit::test]
fn input_clicks_keep_editing_and_background_click_commits_preset_name(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        window.click("resize-width", cx);
        window.click("resize-width", cx);
        assert_eq!(window.find("resize-width").focused(), Some(true));
        window.press(SELECT_ALL, cx);
        window.input("320", cx);
        window.click("resize-height", cx);
        assert_eq!(window.find("resize-width").focused(), Some(false));
        assert_eq!(window.find("resize-height").focused(), Some(true));
        window.press(SELECT_ALL, cx);
        window.input("180", cx);
        // Clicking the already-selected category must also leave text editing.
        window.click("settings-compression", cx);
        assert_eq!(window.find("resize-height").focused(), Some(false));
        window.click("edit-default", cx);
        window.press(SELECT_ALL, cx);
        window.input("常用尺寸", cx);
    })
    .unwrap();
    // Let the editor's focus observer settle, as it does between native events.
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert!(app
            .read(cx)
            .rename_input
            .read(cx)
            .focus_handle(cx)
            .is_focused(window));
        window.click_at(
            "settings-compression-scroll",
            gpui_kit::point(px(4.), px(4.)),
            cx,
        );
        assert!(app.read(cx).focus.is_focused(window));
    })
    .unwrap();
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.options().resize_width, 320);
        assert_eq!(app.options().resize_height, 180);
        assert!(app.renaming_id.is_none());
        assert_eq!(app.config.active().name, "常用尺寸");
        assert_eq!(load_config_from(&app.config_path).active().name, "常用尺寸");
    });
}

#[gpui_kit::test]
fn preset_tab_edit_renames_directly_and_bottom_buttons_reset_and_delete(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        // Clicking the pencil icon on the active tab starts editing its title directly.
        window.click("edit-default", cx);
        window.press(SELECT_ALL, cx);
        window.input("日常压图", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    app.read_with(cx, |app, _| {
        assert_eq!(app.config.active().name, "日常压图");
        assert_eq!(crate::i18n::tr(app.locale).close_settings, "关闭");
    });

    // Tweak an option and reset via the standalone bottom button.
    cx.update_window(handle, |_, window, cx| {
        app.update(cx, |app, cx| {
            app.update_options(cx, |opts| opts.compression_level = 5);
        });
        window.render_frame(cx);
        assert_eq!(app.read(cx).options().compression_level, 5);
        window.scroll(
            "settings-compression-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-1000.))),
            cx,
        );
        window.click("reset-preset", cx);
        assert_eq!(app.read(cx).options().compression_level, 2);

        // Add a custom preset, then delete it via the standalone bottom button.
        window.scroll(
            "settings-compression-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(1000.))),
            cx,
        );
        window.click("add-preset", cx);
        window.press("enter", cx);
        window.render_frame(cx);
        assert_eq!(app.read(cx).config.presets.len(), 4);
        window.scroll(
            "settings-compression-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-1000.))),
            cx,
        );
        window.click("delete-preset", cx);
        assert_eq!(app.read(cx).config.presets.len(), 3);
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_categories_commit_rename_and_reopen_at_compression(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        assert_eq!(
            app.read(cx).settings_section,
            SettingsSection::CompressionOutput
        );
        assert!(window.try_find("theme-dark").is_none());
        window.click("edit-default", cx);
        window.press(SELECT_ALL, cx);
        window.input("日常压图", cx);
        app.update(cx, |app, _| app.menu = Some(PopMenu::Format));
        window.click("settings-general", cx);
        assert_eq!(app.read(cx).settings_section, SettingsSection::General);
        assert_eq!(app.read(cx).config.active().name, "日常压图");
        assert!(app.read(cx).renaming_id.is_none());
        assert!(app.read(cx).menu.is_none());
        assert!(app.read(cx).focus.is_focused(window));
        assert!(window.find("theme-dark").visible());
        assert!(window.find("lang-en").visible());
        for id in [
            "add-preset",
            "reset-preset",
            "delete-preset",
            "preset-tabs",
            "toggle-advanced",
        ] {
            assert!(
                window.try_find(id).is_none(),
                "{id} belongs to compression settings"
            );
        }
        window.click("close-settings", cx);
        window.click("open-settings", cx);
        assert_eq!(
            app.read(cx).settings_section,
            SettingsSection::CompressionOutput
        );
        assert!(window.find("add-preset").visible());
        window.click("settings-general", cx);
        window.click("close-settings", cx);
        window.click("quick-save-bar", cx);
        assert_eq!(
            app.read(cx).settings_section,
            SettingsSection::CompressionOutput
        );
        assert!(window.find("add-preset").visible());
        assert_eq!(
            load_config_from(&app.read(cx).config_path).active().name,
            "日常压图"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn general_preferences_survive_preset_operations_and_reload(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        window.click("settings-general", cx);
        window.click("theme-dark", cx);
        window.click("lang-en", cx);
        assert!(cx.theme().mode.is_dark());
        assert_eq!(app.read(cx).locale, Locale::En);
        window.click("settings-compression", cx);
        window.click("preset-tab-web", cx);
        let source = app.read(cx).options();
        window.click("add-preset", cx);
        assert_eq!(app.read(cx).options(), source);
        assert!(app.read(cx).renaming_id.is_some());
        window.input(" for testing", cx);
        // Category changes must also commit a newly created preset's name.
        window.click("settings-general", cx);
        let custom_id = app.read(cx).config.active_preset_id.clone();
        assert!(app.read(cx).config.active().name.ends_with(" for testing"));
        window.click("settings-compression", cx);
        app.update(cx, |app, cx| {
            app.update_options(cx, |opts| opts.compression_level = 5)
        });
        window.render_frame(cx);
        window.scroll(
            "settings-compression-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-1000.))),
            cx,
        );
        window.click("reset-preset", cx);
        window.click("delete-preset", cx);
        assert!(!app
            .read(cx)
            .config
            .presets
            .iter()
            .any(|preset| preset.id == custom_id));
        let saved = load_config_from(&app.read(cx).config_path);
        assert_eq!(saved.theme, ThemePreference::Dark);
        assert_eq!(saved.language, LanguagePreference::En);
        let config_path = app.read(cx).config_path.clone();
        let reloaded = cx.new(|cx| GhostApp::new_with_config_path(window, cx, config_path));
        assert_eq!(reloaded.read(cx).config.theme, ThemePreference::Dark);
        assert_eq!(reloaded.read(cx).locale, Locale::En);
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_layout_keeps_new_preset_separate_across_sizes_and_locales(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        for width in [580., 420.] {
            window.resize(size(px(width), px(660.)));
            window.bounds_changed(cx);
            for language in [LanguagePreference::ZhCn, LanguagePreference::En] {
                for theme in [ThemePreference::Light, ThemePreference::Dark] {
                    app.update(cx, |app, cx| {
                        app.set_language(language, window, cx);
                        app.set_theme(theme, window, cx);
                    });
                    window.render_frame(cx);
                    let tabs = window.find("preset-tabs");
                    let add = window.find("add-preset");
                    let tabs_bounds = tabs.bounds();
                    let add_bounds = add.bounds();
                    assert!(add.visible());
                    assert!(add_bounds.size.height >= px(32.));
                    assert!(add_bounds.right() <= px(width - 16.) + px(1.));
                    assert!(!add.path().starts_with(tabs.path()));
                    assert!(
                        add_bounds.left() >= tabs_bounds.right() + px(11.)
                            || add_bounds.top() >= tabs_bounds.bottom() + px(11.)
                    );
                    window.click("settings-general", cx);
                    for id in ["theme-dark", "lang-en"] {
                        let control = window.find(id);
                        assert!(control.visible());
                        assert!(control.bounds().right() <= px(width - 16.));
                    }
                    window.click("settings-compression", cx);
                }
            }
        }
        // Many presets and an unusually long name must not push New Preset out of view.
        app.update(cx, |app, cx| {
            for index in 0..8 {
                let mut preset = ghostie_core::Preset::builtin_default();
                preset.id = format!("layout-{index}");
                preset.name = "Long custom preset name ".repeat(6);
                preset.builtin = false;
                app.config.presets.push(preset);
            }
            cx.notify();
        });
        window.render_frame(cx);
        let add = window.find("add-preset");
        assert!(add.visible());
        assert!(add.bounds().right() <= px(405.));
        let tabs = window.find("preset-tabs").bounds();
        assert!(add.bounds().top() >= tabs.bottom() + px(11.));
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_categories_keep_scroll_positions_independent(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        app.update(cx, |app, cx| {
            app.advanced_expanded = true;
            cx.notify();
        });
        window.click("open-settings", cx);
        let original_y = window.find("add-preset").bounds().top();
        window.scroll(
            "settings-compression-scroll",
            gpui_kit::ScrollDelta::Pixels(gpui_kit::point(px(0.), px(-250.))),
            cx,
        );
        let scrolled_y = window.find("add-preset").bounds().top();
        assert!(scrolled_y < original_y);
        assert!(window.find("settings-general").visible());
        window.click("settings-general", cx);
        assert!(window.find("theme-dark").visible());
        assert!(
            window.find("theme-dark").bounds().top()
                > window.find("settings-general").bounds().bottom()
        );
        window.click("settings-compression", cx);
        assert_eq!(window.find("add-preset").bounds().top(), scrolled_y);
        assert!(window.try_find("theme-dark").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_dismisses_layers_in_order_and_reverts_unconfirmed_overwrite(cx: &mut TestAppContext) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        window.click("edit-default", cx);
        window.press(SELECT_ALL, cx);
        window.input("安全预设", cx);

        // Open a menu and trigger the setting-change overwrite prompt on top.
        app.update(cx, |app, cx| {
            app.menu = Some(PopMenu::Format);
            app.update_options(cx, |opts| opts.add_suffix = false);
        });
        window.render_frame(cx);
        assert_eq!(
            app.read(cx).overwrite_prompt,
            Some(OverwritePrompt::SettingChange)
        );
        assert!(!app.read(cx).options().add_suffix);

        // 1st Escape: cancels the overwrite prompt and restores `-min` suffix.
        window.press("escape", cx);
        assert_eq!(app.read(cx).overwrite_prompt, None);
        assert!(app.read(cx).options().add_suffix);
        assert_eq!(app.read(cx).menu, Some(PopMenu::Format));
        assert!(app.read(cx).renaming_id.is_some());
        assert!(app.read(cx).settings_open);

        // 2nd Escape: closes the open popover menu.
        window.press("escape", cx);
        assert_eq!(app.read(cx).menu, None);
        assert!(app.read(cx).renaming_id.is_some());
        assert!(app.read(cx).settings_open);

        // 3rd Escape: commits the active preset rename without closing Settings.
        window.press("escape", cx);
        assert!(app.read(cx).renaming_id.is_none());
        assert_eq!(app.read(cx).config.active().name, "安全预设");
        assert!(app.read(cx).settings_open);

        // 4th Escape: closes the Settings sheet.
        window.press("escape", cx);
        assert!(!app.read(cx).settings_open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn close_settings_button_commits_rename_and_collapsing_advanced_closes_threads_menu(
    cx: &mut TestAppContext,
) {
    let (handle, app, _dir) = test_app(cx);
    cx.update_window(handle, |_, window, cx| {
        window.click("open-settings", cx);
        app.update(cx, |app, cx| {
            app.advanced_expanded = true;
            app.menu = Some(PopMenu::Threads);
            cx.notify();
        });
        window.render_frame(cx);

        // Collapsing Advanced Options must close the Threads menu attached to it.
        app.update(cx, |app, cx| app.toggle_advanced(cx));
        assert!(!app.read(cx).advanced_expanded);
        assert_eq!(app.read(cx).menu, None);

        // Start renaming a preset and click the Close Settings button directly.
        window.click("edit-default", cx);
        window.press(SELECT_ALL, cx);
        window.input("直接关闭保存", cx);
        window.click("close-settings", cx);
        assert!(!app.read(cx).settings_open);
        assert!(app.read(cx).renaming_id.is_none());
        assert_eq!(app.read(cx).config.active().name, "直接关闭保存");
        assert_eq!(
            load_config_from(&app.read(cx).config_path).active().name,
            "直接关闭保存"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn stopping_batch_transitions_phase_and_clears_stopping_banner_when_worker_exits(
    cx: &mut TestAppContext,
) {
    with_app(cx, |app, _, cx| {
        app.files = vec![row(1, RowStatus::Running { shown: 0.3 })];
        let (tx, rx) = std::sync::mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        app.batch = BatchState::Running {
            cancel: cancel.clone(),
            events: rx,
            started_at: std::time::Instant::now() - std::time::Duration::from_secs(2),
        };
        assert_eq!(app.batch_phase(), BatchPhase::Running);

        // Clicking primary while running (after debounce window) transitions to Stopping.
        app.on_primary(cx);
        assert_eq!(app.batch_phase(), BatchPhase::Stopping);
        assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
        assert_eq!(app.banner, Some(Banner::StoppingBatch));

        // Worker sends Cancelled and drops the sender.
        tx.send(JobEvent::Cancelled { id: 1 }).unwrap();
        drop(tx);
        assert!(app.poll_jobs(cx));
        assert_eq!(app.batch_phase(), BatchPhase::Idle);
        assert_eq!(app.banner, None);
        assert!(matches!(app.files[0].status, RowStatus::Cancelled));
    });
}

#[gpui_kit::test]
fn all_failed_batch_keeps_controls_visible_and_retries_on_primary_action(cx: &mut TestAppContext) {
    with_app(cx, |app, _, _| {
        app.files = vec![row(
            1,
            RowStatus::Failed {
                message: "冲突".into(),
            },
        )];
        assert_eq!(
            app.queue_phase(),
            QueuePhase::Ready {
                actionable: 1,
                has_done: false
            }
        );
        assert!(!app.all_finished());
        assert!(app.show_controls());
        assert_eq!(app.primary_action(), PrimaryAction::Compress { count: 1 });
        assert_eq!(app.primary_button_text(), "开始压缩 1 张");
    });
}

#[gpui_kit::test]
fn banner_relocalizes_when_language_switches(cx: &mut TestAppContext) {
    with_app(cx, |app, window, cx| {
        app.banner = Some(Banner::SelectOutputDirFirst);
        assert_eq!(
            app.banner.as_ref().map(|b| b.text(app.locale)).as_deref(),
            Some("请先指定输出文件夹")
        );
        app.set_language(LanguagePreference::En, window, cx);
        assert_eq!(
            app.banner.as_ref().map(|b| b.text(app.locale)).as_deref(),
            Some("Please choose an output folder first")
        );
    });
}

#[gpui_kit::test]
fn explicit_same_format_and_same_custom_dir_require_overwrite_confirmation(
    cx: &mut TestAppContext,
) {
    with_app(cx, |app, _, cx| {
        let dir = tempfile::tempdir().unwrap();
        let png_path = dir.path().join("photo.png");
        fs::write(&png_path, encode_png_rgba(1, 1, &[255; 4]).unwrap()).unwrap();
        app.add_paths(vec![png_path], cx);

        // Case 1: Explicit OutputFormat::Png in source folder without suffix or subfolder.
        app.update_options(cx, |opts| {
            opts.save_mode = SaveMode::Original;
            opts.output_format = ghostie_core::OutputFormat::Png;
            opts.add_subfolder = false;
            opts.add_suffix = false;
        });
        assert!(app.options().overwrites_originals());
        assert_eq!(app.overwrite_prompt, Some(OverwritePrompt::SettingChange));
        // User accepts the setting change; starting the batch must still ask for batch consent.
        app.confirm_overwrite(cx);
        assert_eq!(app.overwrite_prompt, None);

        app.start_batch(cx);
        assert!(!app.is_running());
        assert_eq!(app.overwrite_prompt, Some(OverwritePrompt::BatchStart));
        app.overwrite_prompt = None;

        // Case 2: SaveMode::Custom pointing to the input file's own parent folder without suffix.
        let parent_dir = dir.path().to_string_lossy().into_owned();
        app.update_options(cx, |opts| {
            opts.save_mode = SaveMode::Custom;
            opts.custom_directory = parent_dir;
            opts.output_format = ghostie_core::OutputFormat::Original;
            opts.add_subfolder = false;
            opts.add_suffix = false;
        });
        app.start_batch(cx);
        assert!(!app.is_running());
        assert_eq!(app.overwrite_prompt, Some(OverwritePrompt::BatchStart));
    });
}
