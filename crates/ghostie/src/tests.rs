use super::*;
use ghostie_core::{AppConfig, JobEvent, LanguagePreference, OptimizeOptions, ThemePreference};
use model::{Model, Status};
use nsh_core::{
    element::Root,
    platform::{Idiom, Os},
};
use nsh_engine::EngineConfig;
use nsh_testing::{DialogAnswer, Headless};
use std::{path::Path, time::Duration};

#[derive(Clone, PartialEq, Props)]
struct HarnessProps {
    load_path: Prop<String>,
    save_path: Prop<String>,
}
#[component]
fn Harness(props: HarnessProps) -> impl IntoElement {
    render(
        ghostie_core::load_config_from(Path::new(&props.load_path.get())),
        Some(PathBuf::from(props.save_path.get())),
    )
}
fn start_harness(config: AppConfig, width: f32) -> (Headless, tempfile::TempDir, PathBuf) {
    start_observed(config, width, |_, _| {})
}
fn start_observed(
    mut config: AppConfig,
    width: f32,
    observer: impl FnMut(&str, &nsh_core::MountBatch) + Send + 'static,
) -> (Headless, tempfile::TempDir, PathBuf) {
    config.normalize();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("config.json");
    ghostie_core::save_config_to(&config, &path).unwrap();
    let captured = path.to_string_lossy().to_string();
    let mut engine = EngineConfig::new(Root::new::<Harness>(move || HarnessProps {
        load_path: captured.clone().into(),
        save_path: captured.clone().into(),
    }));
    engine.viewport = size(px(width), px(660.0));
    engine.environment.os = Os::MacOs;
    engine.environment.idiom = Idiom::Desktop;
    engine.environment.window = engine.viewport;
    let mut app = Headless::start(engine).unwrap();
    app.observe(observer);
    app.first_render().unwrap();
    (app, directory, path)
}
fn english() -> AppConfig {
    AppConfig {
        language: LanguagePreference::En,
        ..AppConfig::fresh()
    }
}
fn png(path: &Path) -> Vec<u8> {
    let bytes = ghostie_core::encode_png_rgba(2, 2, &[128; 16]).unwrap();
    std::fs::write(path, &bytes).unwrap();
    bytes
}
fn choose(app: &mut Headless, selector: &str, option: &str) {
    app.press(selector).unwrap();
    app.press(option).unwrap();
}

#[test]
fn full_flow_at_both_widths_preserves_source_and_protects_existing_output() {
    for width in [420.0, 580.0] {
        let snapshot = std::sync::Arc::new(std::sync::Mutex::new(LayoutSnapshot::default()));
        let observed = snapshot.clone();
        let (mut app, dir, _) = start_observed(english(), width, move |_, batch| {
            observed.lock().unwrap().apply(batch)
        });
        let source = dir.path().join("幽灵 100%.png");
        let original = png(&source);
        app.wait_for("id:drop-zone").unwrap();
        app.on_pick_paths(vec![source.clone(), source.clone()])
            .unwrap();
        app.press("id:drop-zone").unwrap();
        app.wait_until("import finished", Duration::from_secs(5), |s| {
            s.enabled("id:primary-go") == Ok(true)
        })
        .unwrap();
        assert_eq!(app.screen().count("text:幽灵 100%.png").unwrap(), 1);
        {
            let layout = snapshot.lock().unwrap();
            let list = layout.bounds("file-list");
            let row = layout.bounds("file-row-1");
            let output = layout.bounds("quick-save-bar");
            assert_eq!(
                (list.origin.x.0, list.origin.y.0, list.size.width.0),
                (16.0, 40.0, width - 32.0)
            );
            assert!(
                row.size.height.0 >= 52.0 && row.size.height.0 <= 58.0,
                "{row:?}"
            );
            assert!(
                output.origin.y.0 + output.size.height.0 <= 588.5,
                "{output:?}"
            );
        }
        app.press("id:primary-go").unwrap();
        app.wait_for("id:recompress").unwrap();
        assert!(dir.path().join("幽灵 100%-min.png").exists());
        assert_eq!(std::fs::read(&source).unwrap(), original);
        app.press("id:recompress").unwrap();
        app.wait_for("id:recompress").unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), original);
        app.press("id:clear").unwrap();
        app.wait_for("Drop images or folders here").unwrap();
    }
}
#[test]
fn all_settings_sections_reopen_and_localize_at_desktop_sizes() {
    for width in [420.0, 580.0] {
        for language in [LanguagePreference::En, LanguagePreference::ZhCn] {
            for theme in [ThemePreference::Light, ThemePreference::Dark] {
                let zh = language == LanguagePreference::ZhCn;
                let mut config = english();
                config.language = language;
                config.theme = theme;
                let (mut app, _dir, _) = start_harness(config, width);
                app.press("id:open-settings").unwrap();
                app.wait_for("id:resize-width").unwrap();
                app.press(if zh { "通用" } else { "General" }).unwrap();
                app.wait_for("id:language").unwrap();
                app.press("id:settings-compression").unwrap();
                app.wait_for("id:preset-select").unwrap();
                app.press_key("escape").unwrap();
                app.wait_for(if zh {
                    "拖入图片或文件夹"
                } else {
                    "Drop images or folders here"
                })
                .unwrap();
                app.press("id:open-settings").unwrap();
                app.wait_for("id:resize-width").unwrap();
            }
        }
    }
}
#[test]
fn parameters_persist_after_closing_settings_and_keep_independent_qualities() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1920").unwrap();
    app.clear("id:resize-height").unwrap();
    app.type_text("id:resize-height", "abc").unwrap();
    app.wait_for("Enter a whole number from 0 to 999999")
        .unwrap();
    app.clear("id:resize-height").unwrap();
    app.type_text("id:resize-height", "1080").unwrap();
    app.press("id:close-settings").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    app.wait_until("settings saved", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path)
            .active()
            .options
            .resize_width
            == 1920
    })
    .unwrap();
    let config = ghostie_core::load_config_from(&path);
    let o = &config.active().options;
    assert_eq!((o.resize_width, o.resize_height), (1920, 1080));
    assert_eq!(
        (o.jpeg_quality, o.webp_quality, o.avif_quality),
        (92, 82, 68)
    );
}
#[test]
fn presets_create_rename_select_reset_delete_and_protect_builtin() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.on_dialog(|_| DialogAnswer::Press("Delete".into()));
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-menu", "id:add-preset");
    app.wait_for("id:preset-name").unwrap();
    app.clear("id:preset-name").unwrap();
    app.type_text("id:preset-name", "我的照片").unwrap();
    app.submit("id:preset-name").unwrap();
    app.wait_for("我的照片").unwrap();
    app.wait_until("preset saved", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path)
            .presets
            .iter()
            .any(|p| p.name == "我的照片")
    })
    .unwrap();
    choose(&mut app, "id:preset-select", "text:Balanced");
    app.press("id:preset-menu").unwrap();
    assert!(!app.screen().enabled("id:delete-preset").unwrap());
    app.press_key("escape").unwrap();
    choose(&mut app, "id:preset-select", "text:我的照片");
    choose(&mut app, "id:preset-menu", "id:delete-preset");
    app.wait_for_gone("我的照片", Duration::from_secs(2))
        .unwrap();
}
#[test]
fn cancel_overwrite_at_settings_and_batch_preserves_original() {
    let mut config = english();
    config.active_mut().options.add_suffix = false;
    let (mut app, dir, _) = start_harness(config, 580.0);
    let source = dir.path().join("protected.png");
    let original = png(&source);
    app.on_dialog(|_| DialogAnswer::Press("Cancel".into()));
    app.on_pick_paths(vec![source.clone()]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:primary-go").unwrap();
    app.wait_for("Replacement cancelled; safe suffix restored")
        .unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), original);
    app.press("id:primary-go").unwrap();
    app.wait_for("id:recompress").unwrap();
    assert!(dir.path().join("protected-min.png").exists());
}
#[test]
fn theme_language_and_output_format_follow_selected_values() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    app.press("General").unwrap();
    choose(&mut app, "id:theme", "text:Dark");
    choose(&mut app, "id:language", "text:简体中文");
    app.wait_for("幽灵压图 (Ghostie) · 本地图片压缩与优化工具")
        .unwrap();
    app.press("压缩与输出").unwrap();
    choose(&mut app, "id:output-format", "text:WebP");
    app.press("id:close-settings").unwrap();
    app.wait_until("preferences saved", Duration::from_secs(3), |_| {
        let c = ghostie_core::load_config_from(&path);
        c.theme == ThemePreference::Dark
            && c.language == LanguagePreference::ZhCn
            && c.active().options.output_format == ghostie_core::OutputFormat::Webp
    })
    .unwrap();
}
#[test]
fn retry_rules_do_not_reencode_overwritten_originals_or_expand_replacement_scope() {
    let mut m = Model::new(english());
    let ids = m.accept(vec![PathBuf::from("a.png"), PathBuf::from("b.png")]);
    let outcome = ghostie_core::OptimizeOutcome {
        output: ids[0].1.clone(),
        original_size: 100,
        new_size: 80,
        width: 1,
        height: 1,
        source_width: 1,
        source_height: 1,
        kept_original: false,
        action: ghostie_core::OutcomeAction::Optimized,
        output_fingerprint: None,
    };
    m.rows[0].status = Status::Done(outcome);
    m.rows[1].status = Status::Cancelled;
    let items = m.batch_items(true);
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].id, ids[1].0);
    assert!(items[0].replace_ok.is_none());
    m.event(JobEvent::Cancelled { id: 999 });
    m.disconnected();
    assert!(matches!(m.rows[1].status, Status::Failed(_)));
}
#[test]
fn clipboard_bitmap_uses_safe_local_destination_without_clobbering() {
    use base64::Engine as _;
    let dir = tempfile::tempdir().unwrap();
    let bytes = ghostie_core::encode_png_rgba(2, 2, &[255; 16]).unwrap();
    let uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    );
    let options = OptimizeOptions {
        save_mode: ghostie_core::SaveMode::Custom,
        custom_directory: dir.path().to_string_lossy().into_owned(),
        ..OptimizeOptions::default()
    };
    let path = jobs::save_clipboard(&uri, &options, 1, 1).unwrap();
    let saved = std::fs::read(&path).unwrap();
    assert_eq!(ghostie_core::probe_image(&path).width, Some(2));
    assert!(jobs::save_clipboard(&uri, &options, 1, 1).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), saved);
    assert!(jobs::save_clipboard("https://example.com/image.png", &options, 2, 1).is_err());
}
#[test]
fn dimension_validation_and_builtin_preset_rules_are_framework_independent() {
    assert_eq!(model::dimension(""), Some(0));
    assert_eq!(model::dimension("1920"), Some(1920));
    assert_eq!(model::dimension("9999999"), None);
    assert_eq!(model::dimension("-2"), None);
    let mut m = Model::new(english());
    m.rename("default", "bad");
    m.delete_preset("default");
    assert_eq!(m.config.active().id, "default");
    assert_ne!(m.config.active().name, "bad");
    m.config.active_mut().options.webp_quality = 33;
    m.reset("default");
    assert_eq!(m.options().webp_quality, 82);
}

#[test]
fn setting_that_would_overwrite_asks_and_cancel_restores_safe_options() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.on_dialog(|_| DialogAnswer::Press("Cancel".into()));
    app.press("id:open-settings").unwrap();
    app.press("id:suffix-enabled").unwrap();
    app.wait_until("safe suffix restored", Duration::from_secs(3), |s| {
        s.accessibility_state("id:suffix-enabled")
            .ok()
            .is_some_and(|a| a.checked == Some(nsh_core::Checked::True))
    })
    .unwrap();
    app.press("id:close-settings").unwrap();
    app.wait_until("safe settings persisted", Duration::from_secs(3), |_| {
        let c = ghostie_core::load_config_from(&path);
        c.active().options.add_suffix && !model::would_overwrite(&c.active().options)
    })
    .unwrap();
}
#[test]
fn save_failures_remain_visible_after_settings_close() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    app.press("id:open-settings").unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1280").unwrap();
    app.press("id:close-settings").unwrap();
    app.wait_for("text:/^Could not save settings:/").unwrap();
}
#[test]
fn switching_presets_refreshes_editors_without_modifying_other_presets() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1234").unwrap();
    choose(&mut app, "id:preset-select", "text:Web");
    assert_eq!(
        app.screen().input_text("id:resize-width").unwrap(),
        Some("1920")
    );
    choose(&mut app, "id:preset-select", "text:Balanced");
    assert_eq!(
        app.screen().input_text("id:resize-width").unwrap(),
        Some("1234")
    );
    app.press("id:close-settings").unwrap();
    app.wait_until("both presets intact", Duration::from_secs(3), |_| {
        let c = ghostie_core::load_config_from(&path);
        c.presets
            .iter()
            .any(|p| p.id == "default" && p.options.resize_width == 1234)
            && c.presets
                .iter()
                .any(|p| p.id == "web" && p.options.resize_width == 1920)
    })
    .unwrap();
}

#[test]
fn a_menu_blocks_background_shortcuts_and_escape_closes_it_first() {
    let (mut app, dir, _) = start_harness(english(), 580.0);
    let source = dir.path().join("menu.png");
    let original = png(&source);
    app.on_pick_paths(vec![source.clone()]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:open-settings").unwrap();
    app.press("id:output-format").unwrap();
    app.press_key("mod+enter").unwrap();
    assert!(!dir.path().join("menu-min.png").exists());
    app.press_key("escape").unwrap();
    assert!(app.screen().matches("id:settings-sheet").unwrap());
    app.press_key("escape").unwrap();
    assert!(app.screen().shows("Queued"));
    app.press("id:primary-go").unwrap();
    app.wait_for("id:recompress").unwrap();
    assert_eq!(std::fs::read(source).unwrap(), original);
}
#[test]
fn escape_cancels_preset_rename_before_closing_settings() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-menu", "id:add-preset");
    app.clear("id:preset-name").unwrap();
    app.type_text("id:preset-name", "discard this name")
        .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for_gone("id:preset-name", Duration::from_secs(2))
        .unwrap();
    assert_eq!(app.screen().count("id:preset-select").unwrap(), 1);
    app.wait_until("name unchanged", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path)
            .presets
            .last()
            .is_some_and(|p| p.name == "New preset")
    })
    .unwrap();
    app.press_key("escape").unwrap();
    app.wait_for("Drop images or folders here").unwrap();
}

#[test]
fn switching_settings_category_commits_a_preset_name() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-menu", "id:add-preset");
    app.clear("id:preset-name").unwrap();
    app.type_text("id:preset-name", "Save on blur").unwrap();
    app.press("General").unwrap();
    app.wait_until("name saved on navigation", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path)
            .presets
            .last()
            .is_some_and(|p| p.name == "Save on blur")
    })
    .unwrap();
}

// Inspect native mount output, so layout regressions fail even when every
// control remains discoverable to the accessibility-driven headless driver.
#[derive(Default)]
struct LayoutSnapshot {
    ids: std::collections::HashMap<String, nsh_core::NodeId>,
    frames: std::collections::HashMap<nsh_core::NodeId, nsh_core::Bounds<nsh_core::Points>>,
    parents: std::collections::HashMap<nsh_core::NodeId, nsh_core::NodeId>,
    styles: std::collections::HashMap<nsh_core::NodeId, nsh_core::ViewStyle>,
}
impl LayoutSnapshot {
    fn apply(&mut self, batch: &nsh_core::MountBatch) {
        use nsh_core::MountItem;
        for item in &batch.items {
            match item {
                MountItem::ViewProps { id, props } => {
                    if let Some(name) = &props.test_id {
                        self.ids.insert(name.to_string(), *id);
                    }
                }
                MountItem::Frame { id, frame } => {
                    self.frames.insert(*id, *frame);
                }
                MountItem::Insert { parent, child, .. } => {
                    self.parents.insert(*child, *parent);
                }
                MountItem::ViewStyle { id, style } => {
                    self.styles.insert(*id, *style.clone());
                }
                _ => {}
            }
        }
    }
    fn bounds(&self, name: &str) -> nsh_core::Bounds<nsh_core::Points> {
        let id = self.ids[name];
        let mut frame = self.frames[&id];
        let mut parent = self.parents.get(&id);
        while let Some(id) = parent {
            if let Some(ancestor) = self.frames.get(id) {
                frame.origin.x.0 += ancestor.origin.x.0;
                frame.origin.y.0 += ancestor.origin.y.0;
            }
            parent = self.parents.get(id);
        }
        frame
    }
    fn style(&self, name: &str) -> &nsh_core::ViewStyle {
        &self.styles[&self.ids[name]]
    }
}
#[test]
fn original_main_layout_has_compact_header_fixed_footer_and_original_palette() {
    for width in [420.0, 580.0] {
        for dark in [false, true] {
            let snapshot = std::sync::Arc::new(std::sync::Mutex::new(LayoutSnapshot::default()));
            let observed = snapshot.clone();
            let mut config = english();
            config.theme = if dark {
                ThemePreference::Dark
            } else {
                ThemePreference::Light
            };
            let (app, _dir, _) = start_observed(config, width, move |_, batch| {
                observed.lock().unwrap().apply(batch)
            });
            let snapshot = snapshot.lock().unwrap();
            let root = snapshot.bounds("ghostie-root");
            let header = snapshot.bounds("main-header");
            let footer = snapshot.bounds("main-footer");
            let drop = snapshot.bounds("drop-zone");
            let modes = snapshot.bounds("mode-selector");
            let output = snapshot.bounds("quick-save-bar");
            assert_eq!((root.size.width.0, root.size.height.0), (width, 660.0));
            assert_eq!((header.origin.y.0, header.size.height.0), (0.0, 32.0));
            assert_eq!((footer.origin.y.0, footer.size.height.0), (596.0, 64.0));
            assert_eq!(
                (drop.origin.x.0, drop.origin.y.0, drop.size.width.0),
                (16.0, 40.0, width - 32.0)
            );
            assert!(drop.size.height.0 >= 210.0, "{drop:?}");
            assert!((modes.origin.y.0 - drop.origin.y.0 - drop.size.height.0 - 10.0).abs() < 1.0);
            assert!(
                (output.origin.y.0 - modes.origin.y.0 - modes.size.height.0 - 10.0).abs() < 1.0
            );
            assert!(
                output.origin.y.0 + output.size.height.0 <= 588.5,
                "{output:?}"
            );
            let (background, card, drop_background) = if dark {
                (0x161918, 0x222624, 0x1C2420)
            } else {
                (0xF4F5F2, 0xFFFFFF, 0xF3F8F5)
            };
            assert_eq!(
                snapshot.style("ghostie-root").background_color.0,
                (background << 8) | 255
            );
            assert_eq!(
                snapshot.style("main-footer").background_color.0,
                (card << 8) | 255
            );
            let drop_style = snapshot.style("drop-zone");
            assert_eq!(drop_style.background_color.0, (drop_background << 8) | 255);
            assert_eq!(drop_style.border_radius.0, 16.0);
            assert_eq!(drop_style.borders.style, nsh_core::BorderStyle::Dashed);
            assert_eq!(app.screen().count("id:output-format").unwrap(), 0);
            assert_eq!(app.screen().count("id:mode-default").unwrap(), 1);
            assert_eq!(app.screen().count("id:mode-extreme").unwrap(), 1);
            assert_eq!(app.screen().count("id:mode-web").unwrap(), 1);
            assert!(!app.screen().shows("Ghostie"));
        }
    }
}
#[test]
fn original_settings_keep_presets_inline_and_show_only_current_lossy_quality() {
    let (mut app, _dir, _) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    assert_eq!(app.screen().count("id:main-header").unwrap(), 0);
    assert_eq!(
        app.screen()
            .count("id:settings-navigation >> role:tab")
            .unwrap(),
        2
    );
    assert_eq!(app.screen().count("id:preset-bar").unwrap(), 1);
    assert_eq!(app.screen().count("id:quality").unwrap(), 0);
    for format in ["JPEG", "WebP", "AVIF"] {
        choose(&mut app, "id:output-format", &format!("text:{format}"));
        assert_eq!(app.screen().count("id:quality").unwrap(), 1);
    }
    choose(&mut app, "id:output-format", "text:PNG");
    assert_eq!(app.screen().count("id:quality").unwrap(), 0);
    app.press("id:settings-general").unwrap();
    assert_eq!(
        app.screen().count("id:appearance-language-card").unwrap(),
        1
    );
    assert_eq!(app.screen().count("id:preset-bar").unwrap(), 0);
}

#[test]
fn dropping_nested_folder_uri_imports_all_supported_images() {
    let (mut app, dir, _) = start_harness(english(), 580.0);
    let root = dir.path().join("photos");
    let level2 = root.join("sub1").join("sub2");
    std::fs::create_dir_all(&level2).unwrap();
    let img1 = root.join("top.png");
    let img2 = level2.join("nested.png");
    png(&img1);
    png(&img2);

    let uri = url::Url::from_directory_path(&root).unwrap().to_string();
    assert!(uri.ends_with('/'));

    app.wait_for("id:drop-zone").unwrap();
    app.drop_files("id:drop-zone", vec![uri]).unwrap();
    app.wait_until("nested folder imported", Duration::from_secs(5), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    assert_eq!(app.screen().count("text:top.png").unwrap(), 1);
    assert_eq!(app.screen().count("text:nested.png").unwrap(), 1);
}

fn jpeg(path: &Path) -> Vec<u8> {
    use image::{codecs::jpeg::JpegEncoder, ExtendedColorType, ImageEncoder};
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 90)
        .write_image(&[200u8; 12], 2, 2, ExtendedColorType::Rgb8)
        .unwrap();
    std::fs::write(path, &bytes).unwrap();
    bytes
}

#[test]
fn explicit_same_format_without_suffix_triggers_overwrite_confirmation_and_restores_min_on_cancel()
{
    for (format, filename, expected_min, make_file) in [
        (
            ghostie_core::OutputFormat::Png,
            "same.png",
            "same-min.png",
            png as fn(&Path) -> Vec<u8>,
        ),
        (
            ghostie_core::OutputFormat::Jpeg,
            "same.jpg",
            "same-min.jpg",
            jpeg as fn(&Path) -> Vec<u8>,
        ),
    ] {
        let mut config = english();
        config.active_mut().options.output_format = format;
        config.active_mut().options.add_suffix = false;
        let (summary_line, risk) =
            i18n::save_summary_line(ghostie_core::Locale::En, &config.active().options);
        assert!(risk, "{summary_line}");
        assert!(
            summary_line.contains("Overwrites same-format originals"),
            "{summary_line}"
        );

        let (mut app, dir, cfg_path) = start_harness(config, 580.0);
        assert!(app
            .screen()
            .matches("text:/Overwrites same-format originals/")
            .unwrap());
        app.press("id:open-settings").unwrap();
        assert!(app.screen().shows("Overwrites same-format originals"));
        assert!(!app.screen().shows("Saves a new file, keeps originals"));
        app.press("id:close-settings").unwrap();

        let source = dir.path().join(filename);
        let original = make_file(&source);
        app.on_dialog(|_| DialogAnswer::Press("Cancel".into()));
        app.on_pick_paths(vec![source.clone()]).unwrap();
        app.press("id:drop-zone").unwrap();
        app.wait_until("ready", Duration::from_secs(3), |s| {
            s.enabled("id:primary-go") == Ok(true)
        })
        .unwrap();

        app.press("id:primary-go").unwrap();
        app.wait_for("Replacement cancelled; safe suffix restored")
            .unwrap();
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert!(app.screen().shows("Queued"));
        app.wait_until("safe suffix persisted", Duration::from_secs(3), |_| {
            let saved = ghostie_core::load_config_from(&cfg_path);
            saved.active().options.add_suffix && saved.active().options.suffix == "-min"
        })
        .unwrap();

        app.press("id:primary-go").unwrap();
        app.wait_for("id:recompress").unwrap();
        assert!(dir.path().join(expected_min).exists());
        assert_eq!(std::fs::read(&source).unwrap(), original);
    }
}

#[test]
fn custom_save_mode_pointing_to_source_folder_without_suffix_triggers_overwrite_confirmation() {
    let source_dir = tempfile::tempdir().unwrap();
    let source = source_dir.path().join("custom_dir_source.png");
    let original = png(&source);

    let mut config = english();
    config.active_mut().options.save_mode = ghostie_core::SaveMode::Custom;
    config.active_mut().options.custom_directory = source_dir.path().to_string_lossy().into_owned();
    config.active_mut().options.add_subfolder = false;
    config.active_mut().options.add_suffix = false;

    let (mut app, _cfg_dir, cfg_path) = start_harness(config, 580.0);
    app.on_dialog(|_| DialogAnswer::Press("Cancel".into()));
    app.on_pick_paths(vec![source.clone()]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();

    app.press("id:primary-go").unwrap();
    app.wait_for("Replacement cancelled; safe suffix restored")
        .unwrap();
    assert_eq!(std::fs::read(&source).unwrap(), original);
    assert!(app.screen().shows("Queued"));
    app.wait_until("safe suffix persisted", Duration::from_secs(3), |_| {
        let saved = ghostie_core::load_config_from(&cfg_path);
        saved.active().options.add_suffix && saved.active().options.suffix == "-min"
    })
    .unwrap();

    app.press("id:primary-go").unwrap();
    app.wait_for("id:recompress").unwrap();
    assert!(source_dir.path().join("custom_dir_source-min.png").exists());
    assert_eq!(std::fs::read(&source).unwrap(), original);
}

#[test]
fn png_only_settings_disabled_when_webp_output_is_chosen() {
    let (mut app, _dir, _) = start_harness(english(), 580.0);
    app.press("id:open-settings").unwrap();
    app.press("id:toggle-advanced").unwrap();
    app.wait_for("id:optimize-alpha").unwrap();

    for id in [
        "id:png-level",
        "id:interlace",
        "id:zopfli",
        "id:optimize-alpha",
    ] {
        assert_eq!(
            app.screen().enabled(id),
            Ok(true),
            "{id} should start enabled"
        );
    }
    assert!(!app.screen().shows("PNG only"));

    for lossy in ["WebP", "JPEG", "AVIF"] {
        choose(&mut app, "id:output-format", &format!("text:{lossy}"));
        for id in [
            "id:png-level",
            "id:interlace",
            "id:zopfli",
            "id:optimize-alpha",
        ] {
            assert_eq!(
                app.screen().enabled(id),
                Ok(false),
                "{id} should be disabled for {lossy}"
            );
        }
        assert!(app.screen().shows("PNG only"));
    }

    for png_capable in ["PNG", "Keep Original"] {
        choose(&mut app, "id:output-format", &format!("text:{png_capable}"));
        for id in [
            "id:png-level",
            "id:interlace",
            "id:zopfli",
            "id:optimize-alpha",
        ] {
            assert_eq!(
                app.screen().enabled(id),
                Ok(true),
                "{id} should re-enable for {png_capable}"
            );
        }
        assert!(!app.screen().shows("PNG only"));
    }
}

#[test]
fn batch_items_keeps_queued_rows_pending_until_worker_progress_arrives() {
    let mut m = Model::new(english());
    let ids = m.accept(vec![
        PathBuf::from("one.png"),
        PathBuf::from("two.png"),
        PathBuf::from("three.png"),
    ]);
    for row in &mut m.rows {
        row.status = Status::Pending;
        row.original_size = 1000;
    }
    m.rows[2].status = Status::Cancelled;
    // When Pending rows exist, Cancelled is ineligible; candidate_items must not mutate statuses.
    let candidates = m.candidate_items(false);
    assert_eq!(candidates.len(), 2);
    assert_eq!(m.rows[0].status, Status::Pending);
    assert_eq!(m.rows[1].status, Status::Pending);
    assert_eq!(m.rows[2].status, Status::Cancelled);

    m.rows[2].status = Status::Pending;
    let items = m.batch_items(false);
    assert_eq!(items.len(), 3);
    assert!(m.rows.iter().all(|r| r.status == Status::Pending));

    m.running = true;
    assert_eq!(m.overall_progress(), 0.0);

    // Worker picks up first item: only row 0 transitions to Running.
    m.event(JobEvent::Progress {
        id: ids[0].0,
        progress: 0.5,
    });
    assert_eq!(m.rows[0].status, Status::Running(0.5));
    assert_eq!(m.rows[1].status, Status::Pending);
    assert_eq!(m.rows[2].status, Status::Pending);

    // First item finishes, second item starts, third item still queued in Pending.
    let outcome = ghostie_core::OptimizeOutcome {
        output: PathBuf::from("one-min.png"),
        original_size: 1000,
        new_size: 600,
        width: 2,
        height: 2,
        source_width: 2,
        source_height: 2,
        kept_original: false,
        action: ghostie_core::OutcomeAction::Optimized,
        output_fingerprint: None,
    };
    m.event(JobEvent::Finished {
        id: ids[0].0,
        outcome,
    });
    m.event(JobEvent::Progress {
        id: ids[1].0,
        progress: 0.4,
    });
    assert_eq!(m.processed_count(), 1);
    assert_eq!(m.rows[1].status, Status::Running(0.4));
    assert_eq!(m.rows[2].status, Status::Pending);

    // Mid-batch disconnect while stopping: Running -> Failed, queued Pending -> Cancelled,
    // while a newly added post-batch Pending row stays Pending.
    let extra = m.accept(vec![PathBuf::from("later.png")]);
    m.row_mut(extra[0].0).unwrap().status = Status::Pending;
    m.stopping = true;
    m.disconnected();
    assert!(matches!(m.rows[0].status, Status::Done(_)));
    assert!(matches!(m.rows[1].status, Status::Failed(_)));
    assert_eq!(m.rows[2].status, Status::Cancelled);
    assert_eq!(m.rows[3].status, Status::Pending);
    assert!(!m.running && !m.stopping);
}

#[test]
fn folder_picker_entry_imports_folders_and_preserves_layout_bounds() {
    let snapshot = std::sync::Arc::new(std::sync::Mutex::new(LayoutSnapshot::default()));
    let observed = snapshot.clone();
    let (mut app, dir, _) = start_observed(english(), 420.0, move |_, batch| {
        observed.lock().unwrap().apply(batch)
    });
    let folder1 = dir.path().join("batch1");
    let folder2 = dir.path().join("batch2");
    std::fs::create_dir_all(&folder1).unwrap();
    std::fs::create_dir_all(&folder2).unwrap();
    png(&folder1.join("first.png"));
    png(&folder2.join("second.png"));

    app.on_pick_paths(vec![folder1]).unwrap();
    app.press("id:open-folder").unwrap();
    app.wait_until("first folder imported", Duration::from_secs(5), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    assert_eq!(app.screen().count("text:first.png").unwrap(), 1);

    app.on_pick_paths(vec![folder2]).unwrap();
    app.press("id:add-folder").unwrap();
    app.wait_until("second folder imported", Duration::from_secs(5), |s| {
        s.count("text:second.png") == Ok(1) && s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();

    let layout = snapshot.lock().unwrap();
    let list = layout.bounds("file-list");
    let output = layout.bounds("quick-save-bar");
    assert_eq!(
        (list.origin.x.0, list.origin.y.0, list.size.width.0),
        (16.0, 40.0, 420.0 - 32.0)
    );
    assert!(
        output.origin.y.0 + output.size.height.0 <= 588.5,
        "{output:?}"
    );
}

#[test]
fn palette_and_theme_tokens_align_and_dark_primary_foreground_has_ink_contrast() {
    let parsed = nsh_base::Theme::from_json(include_str!("theme.json")).unwrap();
    let dark_p = palette::Palette::new(true);
    let light_p = palette::Palette::new(false);
    assert_eq!(
        parsed.primary_foreground.dark.to_hex().to_ascii_lowercase(),
        format!("#{:06x}", dark_p.on_accent)
    );
    assert_eq!(
        parsed
            .primary_foreground
            .light
            .to_hex()
            .to_ascii_lowercase(),
        format!("#{:06x}", light_p.on_accent)
    );
    assert_eq!(
        parsed.background.dark.to_hex().to_ascii_lowercase(),
        format!("#{:06x}", dark_p.bg)
    );
    assert_eq!(
        parsed.background.light.to_hex().to_ascii_lowercase(),
        format!("#{:06x}", light_p.bg)
    );
    assert_eq!(
        parsed.primary.dark.to_hex().to_ascii_lowercase(),
        format!("#{:06x}", dark_p.accent)
    );
    assert_eq!(
        parsed.primary.light.to_hex().to_ascii_lowercase(),
        format!("#{:06x}", light_p.accent)
    );
}

#[test]
fn deleting_shipped_preset_removes_its_mode_selector_button() {
    let (mut app, _dir, _) = start_harness(english(), 580.0);
    app.on_dialog(|_| DialogAnswer::Press("Delete".into()));
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-select", "text:Web");
    choose(&mut app, "id:preset-menu", "id:delete-preset");
    app.wait_for_gone("text:Web", Duration::from_secs(2))
        .unwrap();
    app.press("id:close-settings").unwrap();
    app.wait_for("id:mode-selector").unwrap();
    assert_eq!(app.screen().count("id:mode-web").unwrap(), 0);
    assert_eq!(app.screen().count("id:mode-default").unwrap(), 1);
    assert_eq!(app.screen().count("id:mode-extreme").unwrap(), 1);
}

#[test]
fn all_failed_batch_keeps_controls_retries_via_primary_and_reports_failure_summary() {
    let (mut app, dir, _) = start_harness(english(), 580.0);
    let broken = dir.path().join("broken.png");
    std::fs::write(&broken, b"not-a-valid-png").unwrap();
    app.on_pick_paths(vec![broken]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:primary-go").unwrap();
    app.wait_for("text:Failed").unwrap();
    app.wait_until("batch idle", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();

    assert_eq!(app.screen().count("id:mode-selector").unwrap(), 1);
    assert_eq!(app.screen().count("id:quick-save-bar").unwrap(), 1);
    assert!(!app
        .screen()
        .shows(i18n::reveal_label(ghostie_core::Locale::En)));
    assert!(app.screen().shows("Compress 1 Image"));
    assert!(!app.screen().shows("1 / 1 done"));
    assert!(!app.screen().shows("Saved 0 B"));
    assert!(app.screen().shows("1 failed"));
}

#[test]
fn mixed_and_cancelled_summaries_distinguish_outcomes_while_keeping_prd_progress() {
    let make_done = |name: &str, orig: u64, new: u64| {
        Status::Done(ghostie_core::OptimizeOutcome {
            output: PathBuf::from(name),
            original_size: orig,
            new_size: new,
            width: 2,
            height: 2,
            source_width: 2,
            source_height: 2,
            kept_original: false,
            action: ghostie_core::OutcomeAction::Optimized,
            output_fingerprint: None,
        })
    };

    // Mixed [Done, Failed]
    let mut m = Model::new(english());
    m.accept(vec![PathBuf::from("a.png"), PathBuf::from("b.png")]);
    m.rows[0].status = make_done("a-min.png", 1000, 600);
    m.rows[1].status = Status::Failed("corrupt".into());
    assert!(!m.all_finished());
    assert_eq!(m.processed_count(), 2);
    assert_eq!(m.overall_progress(), 1.0);
    let (mixed_en, mixed_pct) = m.summary();
    assert!(mixed_en.contains("1 succeeded"), "{mixed_en}");
    assert!(mixed_en.contains("1 failed"), "{mixed_en}");
    assert!(!mixed_en.contains("2 / 2 done"), "{mixed_en}");
    assert!(mixed_pct.is_some());
    assert_eq!(m.candidate_items(false).len(), 1);
    assert_eq!(m.candidate_items(false)[0].path, PathBuf::from("b.png"));

    // All cancelled (EN + ZH)
    let mut c = Model::new(english());
    c.accept(vec![PathBuf::from("a.png"), PathBuf::from("b.png")]);
    c.rows[0].status = Status::Cancelled;
    c.rows[1].status = Status::Cancelled;
    assert_eq!(c.processed_count(), 2);
    assert_eq!(c.overall_progress(), 1.0);
    let (cancel_en, cancel_pct) = c.summary();
    assert!(cancel_en.contains("Stopped"), "{cancel_en}");
    assert!(cancel_en.contains("2 cancelled"), "{cancel_en}");
    assert!(!cancel_en.contains("2 / 2 done"), "{cancel_en}");
    assert!(cancel_pct.is_none());

    c.config.language = LanguagePreference::ZhCn;
    let (cancel_zh, _) = c.summary();
    assert!(cancel_zh.contains("已停止"), "{cancel_zh}");
    assert!(cancel_zh.contains("取消"), "{cancel_zh}");
    assert!(!cancel_zh.contains("已完成 2 / 2"), "{cancel_zh}");
}

#[test]
fn mid_batch_import_does_not_disable_stop_button_or_block_primary_stop() {
    #[component]
    fn MidBatchHarness() -> impl IntoElement {
        set_tokens(
            nsh_base::tokens_of(Some(include_str!("theme.json"))).expect("valid bundled theme"),
        );
        let ui = Ui::new(english(), None);
        ui.state.update(|m| {
            m.accept(vec![PathBuf::from("slow.png")]);
            m.rows[0].status = Status::Running(0.5);
            m.running = true;
            m.importing = 1;
            m.started = Some(std::time::Instant::now() - Duration::from_secs(2));
        });
        ui.row_ids.set(vec![1]);
        on_key_with(
            "mod+enter",
            KeyOptions {
                when: When::NotEditing,
                ..Default::default()
            },
            move |_| ui.primary(false),
        );
        views::root(ui)
    }

    let start_mid_batch = || {
        let mut engine = EngineConfig::new(Root::of::<MidBatchHarness>());
        engine.viewport = size(px(580.0), px(660.0));
        engine.environment.os = Os::MacOs;
        engine.environment.idiom = Idiom::Desktop;
        engine.environment.window = engine.viewport;
        let mut app = Headless::start(engine).unwrap();
        app.first_render().unwrap();
        app
    };

    // Stop button stays enabled and stops the batch while an import scan is active.
    let mut app = start_mid_batch();
    assert_eq!(app.screen().enabled("id:primary-go"), Ok(true));
    app.press("id:primary-go").unwrap();
    assert!(app
        .screen()
        .shows("Stopping… Waiting for in-progress images to finish"));
    assert_eq!(app.screen().enabled("id:primary-go"), Ok(false));

    // Cmd+Enter also stops the batch while an import scan is active.
    let mut app_key = start_mid_batch();
    app_key.press_key("mod+enter").unwrap();
    assert!(app_key
        .screen()
        .shows("Stopping… Waiting for in-progress images to finish"));
    assert_eq!(app_key.screen().enabled("id:primary-go"), Ok(false));
}

#[test]
fn in_place_overwrite_hides_recompress_button() {
    let mut config = english();
    config.active_mut().options.add_suffix = false;
    let (mut app, dir, _) = start_harness(config, 580.0);
    let source = dir.path().join("inplace.png");
    png(&source);
    app.on_dialog(|_| DialogAnswer::Press("Replace".into()));
    app.on_pick_paths(vec![source]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:primary-go").unwrap();
    let reveal = format!("text:{}", i18n::reveal_label(ghostie_core::Locale::En));
    app.wait_for(&reveal).unwrap();
    assert_eq!(app.screen().count("id:recompress").unwrap(), 0);
}

#[test]
fn clearing_suffix_or_subfolder_mid_typing_does_not_pop_overwrite_modal() {
    let (mut app, _dir, _) = start_harness(english(), 580.0);
    app.answer_dialogs_myself();
    app.press("id:open-settings").unwrap();
    app.wait_for("id:suffix").unwrap();

    // Balanced preset: clearing suffix and typing a new one must not interrupt mid-edit.
    app.clear("id:suffix").unwrap();
    assert!(
        app.pending_dialog().is_none(),
        "clearing suffix must not pop overwrite modal synchronously"
    );
    app.type_text("id:suffix", "-opt").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.pending_dialog().is_none());
    assert_eq!(app.screen().input_text("id:suffix").unwrap(), Some("-opt"));

    // Leaving suffix empty past debounce triggers the confirmation modal, and Cancel restores `-min`.
    app.clear("id:suffix").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(
        app.pending_dialog().is_some(),
        "leaving suffix empty past debounce must trigger confirmation modal"
    );
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();
    assert_eq!(app.screen().input_text("id:suffix").unwrap(), Some("-min"));

    // Maximum (`extreme`) preset: clearing subfolder name and typing a new one must not interrupt.
    choose(&mut app, "id:preset-select", "text:Maximum");
    app.wait_for("id:subfolder-name").unwrap();
    app.clear("id:subfolder-name").unwrap();
    assert!(
        app.pending_dialog().is_none(),
        "clearing subfolder name must not pop overwrite modal synchronously"
    );
    app.type_text("id:subfolder-name", "out").unwrap();
    app.wait(Duration::from_millis(500)).unwrap();
    assert!(app.pending_dialog().is_none());
    assert_eq!(
        app.screen().input_text("id:subfolder-name").unwrap(),
        Some("out")
    );
}

#[test]
fn concurrent_clipboard_pastes_do_not_collide_and_mid_paste_settings_cleans_orphan() {
    use base64::Engine as _;

    // Part A: two clipboard pastes before `Model::accept` reserve distinct serials and files.
    let dir = tempfile::tempdir().unwrap();
    let bytes = ghostie_core::encode_png_rgba(2, 2, &[255; 16]).unwrap();
    let uri = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(&bytes)
    );
    let options = OptimizeOptions {
        save_mode: ghostie_core::SaveMode::Custom,
        custom_directory: dir.path().to_string_lossy().into_owned(),
        ..OptimizeOptions::default()
    };
    let mut m = Model::new(english());
    let s1 = m.next_paste_serial();
    let s2 = m.next_paste_serial();
    assert_ne!(s1, s2, "consecutive paste serials must be distinct");
    let p1 = jobs::save_clipboard(&uri, &options, 1_793_425_507_100, s1).unwrap();
    let p2 = jobs::save_clipboard(&uri, &options, 1_793_425_507_200, s2).unwrap();
    assert_ne!(p1, p2);
    assert!(p1.exists() && p2.exists());

    // Part B: if Settings opens while `save_clipboard` was running, orphan PNG is removed.
    let orphan = dir.path().join("paste-orphan.png");
    std::fs::write(&orphan, &bytes).unwrap();
    let orphan_for_ui = orphan.to_string_lossy().into_owned();

    #[derive(Clone, PartialEq, Props)]
    struct PasteCleanupProps {
        orphan: Prop<String>,
    }
    #[component]
    fn PasteCleanupHarness(props: PasteCleanupProps) -> impl IntoElement {
        use crate::components::Identified;
        set_tokens(
            nsh_base::tokens_of(Some(include_str!("theme.json"))).expect("valid bundled theme"),
        );
        let ui = Ui::new(english(), None);
        let target = PathBuf::from(props.orphan.get());
        view().flex_1().child(views::root(ui)).child(
            nsh_base::button()
                .identified("trigger-finish-paste")
                .on_press(move || ui.finish_clipboard_paste(target.clone()))
                .child(text("trigger")),
        )
    }

    let mut engine = EngineConfig::new(Root::new::<PasteCleanupHarness>(move || {
        PasteCleanupProps {
            orphan: orphan_for_ui.clone().into(),
        }
    }));
    engine.viewport = size(px(580.0), px(660.0));
    engine.environment.os = Os::MacOs;
    engine.environment.idiom = Idiom::Desktop;
    engine.environment.window = engine.viewport;
    let mut app = Headless::start(engine).unwrap();
    app.first_render().unwrap();
    app.press("id:open-settings").unwrap();
    app.wait_for("id:settings-sheet").unwrap();
    app.press("id:trigger-finish-paste").unwrap();
    app.wait_until("orphan cleaned", Duration::from_secs(2), |_| {
        !orphan.exists()
    })
    .unwrap();
}

#[test]
fn non_canonical_custom_dir_overwrite_is_excluded_from_reprocess() {
    let dir = tempfile::tempdir().unwrap();
    let photo = dir.path().join("photo.png");
    png(&photo);
    let canonical = std::fs::canonicalize(&photo).unwrap();
    let dot_alias = dir.path().join(".").join("photo.png");
    assert_ne!(dot_alias, canonical);

    let mut m = Model::new(english());
    m.accept(vec![canonical.clone()]);
    m.rows[0].status = Status::Done(ghostie_core::OptimizeOutcome {
        output: dot_alias,
        original_size: 100,
        new_size: 80,
        width: 2,
        height: 2,
        source_width: 2,
        source_height: 2,
        kept_original: false,
        action: ghostie_core::OutcomeAction::Optimized,
        output_fingerprint: None,
    });
    assert!(
        m.candidate_items(true).is_empty(),
        "dot-segment alias of source must not be eligible for reprocess"
    );
    assert!(m.batch_items(true).is_empty());

    #[cfg(unix)]
    {
        let link_parent = tempfile::tempdir().unwrap();
        let sym_dir = link_parent.path().join("sym");
        std::os::unix::fs::symlink(dir.path(), &sym_dir).unwrap();
        let sym_alias = sym_dir.join("photo.png");
        assert_ne!(sym_alias, canonical);
        m.rows[0].status = Status::Done(ghostie_core::OptimizeOutcome {
            output: sym_alias,
            original_size: 100,
            new_size: 80,
            width: 2,
            height: 2,
            source_width: 2,
            source_height: 2,
            kept_original: false,
            action: ghostie_core::OutcomeAction::Optimized,
            output_fingerprint: None,
        });
        assert!(
            m.candidate_items(true).is_empty(),
            "symlink alias of source must not be eligible for reprocess"
        );
        assert!(m.batch_items(true).is_empty());
    }
}

#[test]
fn error_banners_clear_when_save_or_output_dir_recovers() {
    // Part A: config save error clears once a later save succeeds.
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    app.press("id:open-settings").unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1280").unwrap();
    app.wait_for("text:/^Could not save settings:/").unwrap();

    std::fs::remove_dir(&path).unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1440").unwrap();
    app.wait(Duration::from_millis(600)).unwrap();
    app.wait_until("save recovered", Duration::from_secs(3), |_| {
        path.is_file()
            && ghostie_core::load_config_from(&path)
                .active()
                .options
                .resize_width
                == 1440
    })
    .unwrap();
    app.wait_for_gone("text:/^Could not save settings:/", Duration::from_secs(2))
        .unwrap();

    // Unrelated general notices must not be wiped by a save-error or output-dir clear.
    let mut notice_model = Model::new(english());
    notice_model.notice("Unrelated error".into(), true);
    notice_model.clear_notice_if(model::NoticeKind::SaveSettingsFailed);
    notice_model.clear_missing_output_dir_notice_if_resolved();
    assert_eq!(notice_model.message, "Unrelated error");

    // Part B: MissingOutputDir error clears when output mode/directory is fixed.
    let mut custom_empty = english();
    custom_empty.active_mut().options.save_mode = ghostie_core::SaveMode::Custom;
    custom_empty.active_mut().options.custom_directory.clear();
    let (mut app2, dir2, _) = start_harness(custom_empty, 580.0);
    let source = dir2.path().join("pic.png");
    png(&source);
    app2.on_pick_paths(vec![source]).unwrap();
    app2.press("id:drop-zone").unwrap();
    app2.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app2.press("id:primary-go").unwrap();
    app2.wait_for("Choose an output folder first").unwrap();

    app2.press("id:open-settings").unwrap();
    choose(&mut app2, "id:save-mode", "text:Source folder");
    app2.wait_for_gone("Choose an output folder first", Duration::from_secs(2))
        .unwrap();
}

#[test]
fn untouched_passthrough_and_accurate_copy_and_help_copy() {
    // Part A: OutcomeAction::Untouched renders dedicated untouched copy, not Copied/Already optimal/Unchanged.
    let mut config = english();
    config.active_mut().options.add_suffix = false;
    config.active_mut().options.output_format = ghostie_core::OutputFormat::Original;
    config.active_mut().options.strip = ghostie_core::StripMode::None;
    let (mut app, dir, _) = start_harness(config, 580.0);
    let source = dir.path().join("passthrough.jpg");
    jpeg(&source);
    app.on_dialog(|_| DialogAnswer::Press("Replace".into()));
    app.on_pick_paths(vec![source]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:primary-go").unwrap();
    let reveal = format!("text:{}", i18n::reveal_label(ghostie_core::Locale::En));
    app.wait_for(&reveal).unwrap();
    assert!(app.screen().shows("Not re-encoded · Original untouched"));
    assert!(!app.screen().shows("Copied"));
    assert!(!app.screen().shows("Already optimal"));

    // Part B: accurate i18n help & copied status strings in both EN and ZH.
    let en = i18n::tr(ghostie_core::Locale::En);
    let zh = i18n::tr(ghostie_core::Locale::ZhCn);
    assert!(!en
        .output_format_help
        .contains("WebP and AVIF are copied as-is"));
    assert!(en.output_format_help.contains("JPEG and WebP"));
    assert!(!zh.output_format_help.contains("WebP 与 AVIF 原样复制"));
    assert!(zh.output_format_help.contains("JPEG 与 WebP"));
    assert!(!en.status_copied.contains("Kept original format"));
    assert!(!zh.status_copied.contains("保持原格式时"));
}

#[test]
fn debounced_edit_flushes_when_delete_preset_dialog_is_cancelled() {
    let (mut app, _dir, path) = start_harness(english(), 580.0);
    app.answer_dialogs_myself();
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-select", "text:Web");
    app.wait_until("web active saved", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path).active_preset_id == "web"
    })
    .unwrap();

    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1234").unwrap();
    choose(&mut app, "id:preset-menu", "id:delete-preset");
    assert!(app.pending_dialog().is_some());
    // Hold the dialog open past the 400ms debounce window so the debounced timer aborts.
    app.wait(Duration::from_millis(500)).unwrap();
    app.answer_dialog(DialogAnswer::Press("Cancel".into()))
        .unwrap();

    // Without closing settings, the pending edit must flush to disk.
    app.wait_until("edit flushed after cancel", Duration::from_secs(3), |_| {
        ghostie_core::load_config_from(&path)
            .presets
            .iter()
            .any(|p| p.id == "web" && p.options.resize_width == 1234)
    })
    .unwrap();
}

#[test]
fn audit_ui_dimensions_warnings_presets_and_language_banner() {
    // 20: Invalid dimension draft must not execute partial value `1`
    let (mut app, dir, path) = start_harness(english(), 580.0);
    let source = dir.path().join("pic.png");
    png(&source);
    app.on_pick_paths(vec![source.clone()]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:open-settings").unwrap();
    app.clear("id:resize-width").unwrap();
    app.type_text("id:resize-width", "1").unwrap();
    app.type_text("id:resize-width", "a").unwrap();
    assert!(app.screen().shows("Enter a whole number from 0 to 999999"));
    app.press("id:close-settings").unwrap();
    app.press("id:primary-go").unwrap();
    app.wait_for("id:recompress").unwrap();
    assert_eq!(
        ghostie_core::load_config_from(&path)
            .active()
            .options
            .resize_width,
        0
    );
    assert_eq!(
        image::image_dimensions(dir.path().join("pic-min.png")).unwrap(),
        (2, 2)
    );

    // Clear finished row so main-window mode_selector is visible for preset description checks.
    app.press("id:clear").unwrap();

    // 32 & 30 & 33: Rename Maximum->Smallest keeps Smallest; Balanced->JPEG updates desc; duplicate preset name blocked
    app.press("id:open-settings").unwrap();
    choose(&mut app, "id:preset-select", "text:Maximum");
    choose(&mut app, "id:preset-menu", "id:rename-preset");
    app.clear("id:preset-name").unwrap();
    app.type_text("id:preset-name", "Smallest").unwrap();
    app.submit("id:preset-name").unwrap();
    app.wait(Duration::from_millis(150)).unwrap();
    assert_eq!(
        ghostie_core::load_config_from(&path).active().name,
        "Smallest"
    );
    assert!(app.screen().shows("Smallest"));

    choose(&mut app, "id:preset-select", "text:Balanced");
    choose(&mut app, "id:output-format", "text:JPEG");
    app.press("id:close-settings").unwrap();
    app.wait(Duration::from_millis(150)).unwrap();
    assert!(!app
        .screen()
        .shows("Balanced speed & compression · Lossless PNG for everyday use"));
    assert!(app.screen().shows("JPEG output · Quality 92 (lossy)"));

    app.press("id:open-settings").unwrap();
    for _ in 0..2 {
        choose(&mut app, "id:preset-menu", "id:add-preset");
        app.clear("id:preset-name").unwrap();
        app.type_text("id:preset-name", "For mobile").unwrap();
        app.submit("id:preset-name").unwrap();
        app.wait(Duration::from_millis(150)).unwrap();
    }
    assert_eq!(
        ghostie_core::load_config_from(&path)
            .presets
            .iter()
            .filter(|x| x.name == "For mobile")
            .count(),
        1
    );
    assert!(app
        .screen()
        .shows("A preset named \"For mobile\" already exists; choose a different name"));
}

#[test]
fn audit_ui_custom_dir_warning_disabled_suffix_and_banner_locale_switch() {
    // 28, 29, 31
    let source_dir = tempfile::tempdir().unwrap();
    let source = source_dir.path().join("custom_dir_source.png");
    png(&source);
    let mut config = english();
    config.active_mut().options.save_mode = ghostie_core::SaveMode::Custom;
    config.active_mut().options.custom_directory = source_dir.path().to_string_lossy().into_owned();
    config.active_mut().options.add_subfolder = false;
    config.active_mut().options.add_suffix = false;
    let (mut app, _dir, _) = start_harness(config, 580.0);
    app.answer_dialogs_myself();
    app.on_pick_paths(vec![source]).unwrap();
    app.press("id:drop-zone").unwrap();
    app.wait_until("ready", Duration::from_secs(3), |s| {
        s.enabled("id:primary-go") == Ok(true)
    })
    .unwrap();
    app.press("id:open-settings").unwrap();
    assert!(!app.screen().shows("Saves a new file, keeps originals"));
    assert!(app.screen().shows("Overwrites original files"));
    assert!(!app.screen().shows("example.png → example-min.png"));
    assert!(app.screen().shows("example.png → example.png"));

    app.clear("id:output-directory").unwrap();
    app.press("id:close-settings").unwrap();
    app.press("id:primary-go").unwrap();
    app.wait_for("Choose an output folder first").unwrap();
    app.press("id:open-settings").unwrap();
    app.press("General").unwrap();
    choose(&mut app, "id:language", "text:简体中文");
    app.wait_for("请先选择输出目录").unwrap();
    assert!(!app.screen().shows("Choose an output folder first"));
}

#[test]
fn audit_model_symlinks_progress_scope_and_external_source_sync() {
    // 23: symlink deduplication across separate accept() calls
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.png");
    let b = dir.path().join("b.png");
    png(&a);
    png(&b);
    #[cfg(unix)]
    {
        let alias = dir.path().join("alias.png");
        std::os::unix::fs::symlink(&a, &alias).unwrap();
        let mut m = Model::new(english());
        assert_eq!(m.accept(vec![a.clone()]).len(), 1);
        assert_eq!(m.accept(vec![alias]).len(), 0);
        assert_eq!(m.rows.len(), 1);
    }

    // 26: appending new rows mid-batch must not regress running progress or stop counts
    let mut m = Model::new(english());
    m.accept(vec![a.clone()]);
    m.rows[0].status = Status::Pending;
    m.batch_items(false);
    m.running = true;
    m.event(JobEvent::Progress {
        id: m.rows[0].id,
        progress: 0.6,
    });
    assert!((m.overall_progress() - 0.6).abs() < 1e-4);
    assert_eq!(m.batch_total(), 1);
    m.accept(vec![b]);
    assert!((m.overall_progress() - 0.6).abs() < 1e-4);
    assert_eq!(m.batch_total(), 1);

    // 27: Finished event syncs row.original_size and row.dimensions to actual processed source
    m.rows[0].original_size = 86;
    m.rows[0].dimensions = Some((2, 2));
    m.event(JobEvent::Finished {
        id: m.rows[0].id,
        outcome: ghostie_core::OptimizeOutcome {
            output: dir.path().join("a-min.png"),
            original_size: 129,
            new_size: 76,
            width: 4,
            height: 4,
            source_width: 4,
            source_height: 4,
            kept_original: false,
            action: ghostie_core::OutcomeAction::Optimized,
            output_fingerprint: None,
        },
    });
    assert_eq!(m.rows[0].original_size, 129);
    assert_eq!(m.rows[0].dimensions, Some((4, 4)));
}

#[cfg(unix)]
#[test]
fn audit_ui_partial_permission_denied_warns_and_clear_cancels_paste() {
    use std::fs;
    use std::os::unix::fs::PermissionsExt;

    // 22: partially unreadable folder still imports readable images AND shows warning banner
    let dir = tempfile::tempdir().unwrap();
    let ok_file = dir.path().join("ok.png");
    let locked_dir = dir.path().join("locked");
    fs::create_dir_all(&locked_dir).unwrap();
    png(&ok_file);
    png(&locked_dir.join("hidden.png"));
    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o000)).unwrap();

    let (mut app, _cfg_dir, _) = start_harness(english(), 580.0);
    app.on_pick_paths(vec![dir.path().to_path_buf()]).unwrap();
    app.press("id:open-folder").unwrap();
    app.wait_until("ok row imported", Duration::from_secs(3), |s| {
        s.shows("ok.png")
    })
    .unwrap();
    app.wait_for("Some files or folders could not be read due to permissions and were skipped")
        .unwrap();

    fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o755)).unwrap();

    // 25: clearing list right after pasting a huge text payload cancels the paste before import,
    // while a subsequent paste after clear succeeds.
    let paste_dir = tempfile::tempdir().unwrap();
    let cfg_path = paste_dir.path().join("config.json");
    let mut cfg = english();
    cfg.normalize();
    ghostie_core::save_config_to(&cfg, &cfg_path).unwrap();
    let captured = cfg_path.to_string_lossy().to_string();
    let source = paste_dir.path().join("a.png");
    let extra = paste_dir.path().join("extra.png");
    png(&source);
    png(&extra);
    let mut lines = String::with_capacity(60_000 * 18 + 128);
    for i in 0..60_000 {
        lines.push_str("/nonexistent/path/");
        lines.push_str(&i.to_string());
        lines.push('\n');
    }
    lines.push_str(&extra.to_string_lossy());
    lines.push('\n');
    let clipboard = std::sync::Arc::new(nsh_core::clipboard::MemoryClipboard::new(Some(lines)));
    let mut engine = EngineConfig::new(Root::new::<Harness>(move || HarnessProps {
        load_path: captured.clone().into(),
        save_path: captured.clone().into(),
    }));
    engine.viewport = size(px(580.0), px(660.0));
    engine.environment.os = Os::MacOs;
    engine.environment.idiom = Idiom::Desktop;
    engine.environment.window = engine.viewport;
    engine.clipboard = Some(clipboard.clone());
    let mut paste_app = Headless::start(engine).unwrap();
    paste_app.first_render().unwrap();
    paste_app.on_pick_paths(vec![source]).unwrap();
    paste_app.press("id:drop-zone").unwrap();
    paste_app
        .wait_until("initial import", Duration::from_secs(3), |s| {
            s.enabled("id:primary-go") == Ok(true)
        })
        .unwrap();
    paste_app.press("id:paste").unwrap();
    paste_app.press("id:clear").unwrap();
    paste_app.wait(Duration::from_millis(350)).unwrap();
    assert!(
        !paste_app.screen().shows("extra.png"),
        "stale paste before clear must not re-add extra.png"
    );
    assert!(paste_app.screen().shows("Drop images or folders here"));

    // A fresh paste after clear must work normally.
    paste_app.set_clipboard(Some(extra.to_string_lossy().into_owned()));
    paste_app.press_key("mod+v").unwrap();
    paste_app
        .wait_until("post-clear paste succeeds", Duration::from_secs(3), |s| {
            s.shows("extra.png")
        })
        .unwrap();
}
