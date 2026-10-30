use super::*;
use std::fs;
use std::path::PathBuf;

use ghostie_core::{
    encode_png_rgba, load_config_from, JobEvent, LanguagePreference, Locale, Probe, SaveMode,
    ThemePreference,
};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::prelude::*;
use gpui_kit::{px, size, Bounds, Entity, SharedString, Window, WindowBounds, WindowOptions};

use crate::app::platform::path_from_clipboard_line;
use crate::app::state::valid_dimension_input;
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
