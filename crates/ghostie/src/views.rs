//! The original GPUI window structure rendered with NSH controls.
use crate::{
    bindings::Ui,
    components::*,
    form::*,
    i18n,
    icons::icon,
    icons::theme_icon,
    model::{Model, Section, Status},
    palette::palette,
};
use ghostie_core::{
    InterlaceMode, LanguagePreference, OutputFormat, Preset, SaveMode, StripMode, ThemePreference,
    ThreadSetting,
};
use nsh_base::{theme, SelectItem};
use nsh_core::prelude::*;

fn finished(m: &Model) -> bool {
    m.all_finished()
}
fn processed(m: &Model) -> usize {
    m.rows
        .iter()
        .filter(|r| {
            matches!(
                r.status,
                Status::Done(_) | Status::Failed(_) | Status::Cancelled
            )
        })
        .count()
}
fn overall(m: &Model) -> f32 {
    if m.rows.is_empty() {
        return 0.0;
    }
    m.rows
        .iter()
        .map(|r| match r.status {
            Status::Running(p) => p.clamp(0.0, 0.99),
            Status::Done(_) | Status::Failed(_) | Status::Cancelled => 1.0,
            _ => 0.0,
        })
        .sum::<f32>()
        / m.rows.len() as f32
}
fn summary(m: &Model) -> (String, Option<String>) {
    if m.rows.is_empty() {
        return (i18n::tr(m.locale()).empty_summary.into(), None);
    }
    if processed(m) == 0 && !m.running {
        return (
            i18n::pending_summary_text(
                m.locale(),
                m.rows.len(),
                m.rows.iter().map(|r| r.original_size).sum(),
            ),
            None,
        );
    }
    let (before, after) = m.rows.iter().fold((0, 0), |(a, b), r| match &r.status {
        Status::Done(o) => (a + o.original_size, b + o.new_size),
        _ => (a, b),
    });
    (
        i18n::summary_text(m.locale(), processed(m), m.rows.len(), before, after),
        (before > 0).then(|| i18n::size_change_label(m.locale(), before, after)),
    )
}
pub fn root(ui: Ui) -> impl IntoElement {
    let settings = computed(move || ui.state.with(|m| m.settings));
    view()
        .test_id("ghostie-root")
        .flex_1()
        .min_h(px(0.0))
        .bg(move || rgb(palette().bg))
        .text_color(move || rgb(palette().text))
        .text_size(px(16.0))
        .child(dynamic(move || {
            if !ui.composing.get() && !ui.state.with(|m| m.menu_open) {
                on_key_with(
                    "escape",
                    KeyOptions {
                        when: nsh_core::keymap::When::Always,
                        ..Default::default()
                    },
                    move |_| {
                        if ui.state.with(|m| m.dialog) {
                            return;
                        }
                        if ui.state.with(|m| m.editing_preset.is_some()) {
                            ui.state.update(|m| m.editing_preset = None);
                        } else if ui.state.with(|m| m.settings) {
                            ui.settings(false);
                        }
                    },
                );
            }
            view()
        }))
        .child(dynamic(move || {
            if settings.get() {
                settings_sheet(ui).into_element()
            } else {
                main_window(ui).into_element()
            }
        }))
}
fn notice(ui: Ui) -> impl IntoElement {
    dynamic(move || {
        let message = ui.state.with(|m| m.message.clone());
        if message.is_empty() {
            view().hidden().into_element()
        } else {
            view()
                .px(px(18.0))
                .child(text(message).text_size(px(14.0)).text_color(move || {
                    rgb(if ui.state.with(|m| m.error) {
                        palette().danger
                    } else {
                        palette().warn
                    })
                }))
                .into_element()
        }
    })
}
fn main_window(ui: Ui) -> impl IntoElement {
    let empty = computed(move || ui.state.with(|m| m.rows.is_empty()));
    let show_controls = computed(move || {
        ui.state
            .with(|m| !m.running && (!finished(m) || m.rows.is_empty()))
    });
    view()
        .flex_1()
        .min_h(px(0.0))
        .on_file_drop(move |e: &FileDropEvent| ui.import_urls(e.uris.clone()))
        .child(
            view()
                .test_id("main-header")
                .h(px(32.0))
                .flex_shrink_0()
                .px(px(12.0))
                .flex_row()
                .justify_end()
                .items_center()
                .child(
                    icon_button(
                        ui,
                        "open-settings",
                        "settings",
                        |s| s.settings_tooltip,
                        move || ui.settings(true),
                    )
                    .element_ref(&ui.settings_button),
                ),
        )
        .child(notice(ui))
        .child(
            view().flex_1().min_h(px(0.0)).overflow_hidden().child(
                scroll()
                    .test_id("main-scroll")
                    .flex_1()
                    .min_h(px(0.0))
                    .child(
                        view()
                            .px(px(16.0))
                            .py(px(8.0))
                            .gap(px(10.0))
                            .min_h(move || {
                                px((window().height.0
                                    - 96.0
                                    - if ui.state.with(|m| m.message.is_empty()) {
                                        0.0
                                    } else {
                                        22.0
                                    })
                                .max(0.0))
                            })
                            .child(dynamic(move || {
                                if empty.get() {
                                    drop_zone(ui).into_element()
                                } else {
                                    file_list(ui).into_element()
                                }
                            }))
                            .child(dynamic(move || {
                                if show_controls.get() {
                                    view()
                                        .gap(px(10.0))
                                        .flex_shrink_0()
                                        .child(mode_selector(ui))
                                        .child(quick_save(ui))
                                        .into_element()
                                } else {
                                    view().hidden().into_element()
                                }
                            })),
                    ),
            ),
        )
        .child(footer(ui))
}
fn drop_zone(ui: Ui) -> impl IntoElement {
    view()
        .test_id("drop-zone")
        .role(AccessibilityRole::Button)
        .label(move || strings(ui).drop_title)
        .flex_1()
        .min_h(px(210.0))
        .rounded(px(16.0))
        .border_1()
        .border_dashed()
        .border_color(move || rgb(palette().drop_border))
        .bg(move || rgb(palette().drop_bg))
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .on_press(move || ui.pick(false))
        .child(
            view()
                .w(px(48.0))
                .h(px(48.0))
                .rounded_full()
                .border_1()
                .border_color(move || rgb(palette().border))
                .bg(move || rgb(palette().card))
                .items_center()
                .justify_center()
                .child(icon("image-plus", 20.0, |p| p.accent)),
        )
        .child(
            label(ui, |s| s.drop_title)
                .text_size(px(16.0))
                .font_weight(FontWeight::SEMIBOLD),
        )
        .child(
            text(move || {
                i18n::drop_subtitle(
                    ui.state.with(|m| m.locale()),
                    if cfg!(target_os = "macos") {
                        "⌘V"
                    } else {
                        "Ctrl+V"
                    },
                )
            })
            .text_size(px(14.0))
            .text_color(move || rgb(palette().muted)),
        )
        .child(
            text("PNG  ·  JPEG  ·  WebP  ·  GIF  ·  TIFF")
                .text_size(px(12.0))
                .text_color(move || rgb(palette().muted)),
        )
}
fn mode_selector(ui: Ui) -> impl IntoElement {
    let modified = computed(move || {
        ui.state.with(|m| {
            Preset::reference_options_for_id(&m.config.active().id)
                .is_some_and(|o| o != *m.options())
        })
    });
    card()
        .test_id("mode-selector")
        .p(px(12.0))
        .gap(px(8.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(hint(ui, |s| s.mode_label).font_weight(FontWeight::MEDIUM))
                .child(
                    view()
                        .flex_1()
                        .flex_row()
                        .gap(px(4.0))
                        .p(px(4.0))
                        .rounded(px(8.0))
                        .bg(move || rgb(palette().track))
                        .children(["default", "extreme", "web"].into_iter().map(move |id| {
                            segment(
                                ui,
                                &format!("mode-{id}"),
                                move || {
                                    ui.state.with(|m| {
                                        m.config
                                            .presets
                                            .iter()
                                            .find(|p| p.id == id)
                                            .map(|p| p.display_name(m.locale()).to_string())
                                            .unwrap_or_else(|| id.into())
                                    })
                                },
                                move || ui.state.with(|m| m.config.active_preset_id == id),
                                false,
                                move || ui.switch_preset(id.into()),
                            )
                            .flex_1()
                        }))
                        .child(dynamic(move || {
                            let custom = ui.state.with(|m| {
                                !["default", "extreme", "web"]
                                    .contains(&m.config.active_preset_id.as_str())
                            });
                            if custom {
                                view()
                                    .px(px(10.0))
                                    .py(px(6.0))
                                    .rounded(px(8.0))
                                    .bg(move || rgb(palette().card))
                                    .child(
                                        text(move || {
                                            ui.state.with(|m| {
                                                m.config
                                                    .active()
                                                    .display_name(m.locale())
                                                    .to_owned()
                                            })
                                        })
                                        .text_size(px(14.0))
                                        .text_color(move || rgb(palette().accent)),
                                    )
                                    .into_element()
                            } else {
                                view().hidden().into_element()
                            }
                        })),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap(px(8.0))
                .child(
                    text(move || {
                        ui.state.with(|m| match m.config.active_preset_id.as_str() {
                            "default" => strings(ui).mode_balanced_desc,
                            "extreme" => strings(ui).mode_smallest_desc,
                            "web" => strings(ui).mode_web_desc,
                            _ => strings(ui).mode_custom_desc,
                        })
                    })
                    .text_size(px(12.0))
                    .text_color(move || rgb(palette().muted))
                    .flex_1(),
                )
                .child(dynamic(move || {
                    if modified.get() {
                        view()
                            .flex_row()
                            .gap(px(4.0))
                            .items_center()
                            .child(
                                view()
                                    .flex_row()
                                    .gap(px(3.0))
                                    .px(px(6.0))
                                    .py(px(2.0))
                                    .rounded_full()
                                    .bg(move || rgb(palette().accent_soft))
                                    .child(icon("pencil", 16.0, |p| p.accent))
                                    .child(
                                        hint(ui, |s| s.mode_customized_badge)
                                            .text_color(move || rgb(palette().accent)),
                                    ),
                            )
                            .child(icon_button(
                                ui,
                                "reset-active-mode",
                                "rotate-ccw",
                                |s| s.mode_reset_tooltip,
                                move || reset_active(ui),
                            ))
                            .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                })),
        )
}
fn quick_save(ui: Ui) -> impl IntoElement {
    card()
        .test_id("quick-save-bar")
        .role(AccessibilityRole::Button)
        .label(move || strings(ui).change_save_settings)
        .on_press(move || ui.settings(true))
        .hover(|s| s.border_color(rgb(palette().accent)))
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(dynamic(move || {
                    let risk = ui
                        .state
                        .with(|m| i18n::save_summary_line(m.locale(), m.options()).1);
                    if risk {
                        icon("triangle-alert", 16.0, |p| p.warn).into_element()
                    } else {
                        icon("folder", 16.0, |p| p.muted).into_element()
                    }
                }))
                .child(
                    label(ui, |s| s.save_summary_prefix).text_color(move || rgb(palette().muted)),
                )
                .child(
                    text(move || {
                        ui.state
                            .with(|m| i18n::save_summary_line(m.locale(), m.options()).0)
                    })
                    .flex_1()
                    .min_w(px(0.0))
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .text_size(px(14.0)),
                )
                .child(
                    hint(ui, |s| s.change_save_settings).text_color(move || rgb(palette().accent)),
                )
                .child(icon("chevron-right", 16.0, |p| p.accent)),
        )
}
fn file_list(ui: Ui) -> impl IntoElement {
    let running = computed(move || ui.state.with(|m| m.running));
    view()
        .test_id("file-list")
        .flex_1()
        .min_h(px(180.0))
        .rounded(px(14.0))
        .border_1()
        .border_color(move || rgb(palette().border))
        .bg(move || rgb(palette().card))
        .overflow_hidden()
        .child(
            view()
                .h(px(36.0))
                .flex_shrink_0()
                .px(px(12.0))
                .flex_row()
                .items_center()
                .justify_between()
                .border_b_1()
                .border_color(move || rgb(palette().row_line))
                .child(
                    text(move || {
                        ui.state.with(|m| {
                            let h = i18n::file_list_header(
                                m.locale(),
                                m.running,
                                processed(m),
                                m.rows.len(),
                            );
                            if m.running {
                                format!("{h} · {}%", (overall(m) * 100.0).floor() as u32)
                            } else {
                                h
                            }
                        })
                    })
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM),
                )
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .child(
                            button(ui, "add-more", |s| s.add_files, move || ui.pick(false))
                                .h(px(24.0))
                                .border(px(0.0))
                                .child(icon("plus", 16.0, |p| p.muted)),
                        )
                        .child(
                            button(ui, "paste", |s| s.paste, move || ui.paste())
                                .h(px(24.0))
                                .border(px(0.0)),
                        ),
                ),
        )
        .child(dynamic(move || {
            if running.get() {
                view()
                    .h(px(6.0))
                    .flex_shrink_0()
                    .bg(move || rgb(palette().track))
                    .child(
                        view()
                            .h(px(6.0))
                            .w(move || percentage(ui.state.with(|m| overall(m) * 100.0)))
                            .bg(move || rgb(palette().accent)),
                    )
                    .into_element()
            } else {
                view().hidden().into_element()
            }
        }))
        .child(
            scroll()
                .test_id("file-rows")
                .flex_1()
                .min_h(px(0.0))
                .child(each(
                    move || ui.state.with(|m| m.rows.clone()),
                    |r| r.id,
                    move |r, _| file_row(ui, r),
                )),
        )
        .child(
            view()
                .test_id("drop-more-slot")
                .py(px(8.0))
                .items_center()
                .on_press(move || ui.pick(false))
                .child(hint(ui, |s| s.drop_more_hint)),
        )
}
fn file_row(ui: Ui, row: ReadSignal<crate::model::Row>) -> impl IntoElement {
    let id = row.get().id;
    let terminal = computed(move || matches!(row.get().status, Status::Done(_)));
    view()
        .test_id(&format!("file-row-{id}"))
        .px(px(12.0))
        .py(px(8.0))
        .gap(px(6.0))
        .border_b_1()
        .border_color(move || rgb(palette().row_line))
        .bg(move || {
            rgb(if matches!(row.get().status, Status::Running(_)) {
                palette().accent_soft
            } else {
                palette().card
            })
        })
        .child(
            view()
                .flex_row()
                .gap(px(10.0))
                .items_center()
                .child(dynamic(move || {
                    let r = row.get();
                    match r.thumbnail {
                        Some(uri) => image(uri)
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(px(8.0))
                            .into_element(),
                        None => view()
                            .w(px(36.0))
                            .h(px(36.0))
                            .rounded(px(8.0))
                            .bg(move || rgb(palette().track))
                            .items_center()
                            .justify_center()
                            .child(
                                text(if r.format.is_empty() {
                                    "IMG".into()
                                } else {
                                    r.format.chars().take(3).collect::<String>()
                                })
                                .text_size(px(12.0))
                                .text_color(move || rgb(palette().text)),
                            )
                            .into_element(),
                    }
                }))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(
                            text(move || {
                                row.get()
                                    .path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned()
                            })
                            .text_size(px(14.0))
                            .truncate(),
                        )
                        .child(
                            text(move || {
                                let r = row.get();
                                let dims = r
                                    .dimensions
                                    .map(|(w, h)| format!("{w}×{h}"))
                                    .unwrap_or_else(|| {
                                        if r.format.is_empty() {
                                            strings(ui).reading_dims.into()
                                        } else {
                                            r.format
                                        }
                                    });
                                let size = if r.original_size > 0 {
                                    ghostie_core::format_bytes(r.original_size)
                                } else {
                                    "…".into()
                                };
                                i18n::row_meta_line(ui.state.with(|m| m.locale()), &dims, &size)
                            })
                            .text_size(px(12.0))
                            .text_color(move || rgb(palette().muted)),
                        ),
                )
                .child(
                    view()
                        .items_end()
                        .gap(px(2.0))
                        .max_w(relative(0.5))
                        .child(
                            text(move || {
                                let r = row.get();
                                match r.status {
                                    Status::Probing => strings(ui).status_probing.into(),
                                    Status::Pending => strings(ui).status_pending.into(),
                                    Status::Running(p) => format!(
                                        "{} {}%",
                                        strings(ui).status_running,
                                        (p.clamp(0.0, 0.99) * 100.0).floor() as u32
                                    ),
                                    Status::Done(o) => format!(
                                        "{} → {}",
                                        ghostie_core::format_bytes(o.original_size),
                                        ghostie_core::format_bytes(o.new_size)
                                    ),
                                    Status::Failed(_) => strings(ui).status_failed.into(),
                                    Status::Cancelled => strings(ui).status_cancelled.into(),
                                }
                            })
                            .text_size(px(14.0))
                            .font_weight(FontWeight::MEDIUM),
                        )
                        .child(
                            text(move || match row.get().status {
                                Status::Failed(e) => e,
                                Status::Done(o) => match o.action {
                                    ghostie_core::OutcomeAction::Copied => {
                                        strings(ui).status_copied.into()
                                    }
                                    ghostie_core::OutcomeAction::NotSmallerCopied => {
                                        strings(ui).status_not_smaller_copied.into()
                                    }
                                    ghostie_core::OutcomeAction::NotSmallerUntouched => {
                                        strings(ui).status_not_smaller_untouched.into()
                                    }
                                    _ => i18n::size_change_label(
                                        ui.state.with(|m| m.locale()),
                                        o.original_size,
                                        o.new_size,
                                    ),
                                },
                                _ => String::new(),
                            })
                            .text_size(px(12.0))
                            .text_color(move || {
                                rgb(if matches!(row.get().status, Status::Failed(_)) {
                                    palette().danger
                                } else if terminal.get() {
                                    palette().accent
                                } else {
                                    palette().muted
                                })
                            }),
                        ),
                )
                .child(dynamic(move || {
                    if terminal.get() {
                        icon_button(
                            ui,
                            &format!("reveal-{id}"),
                            "folder-open",
                            move |_| i18n::reveal_label(ui.state.with(|m| m.locale())),
                            move || {
                                if let Status::Done(o) = row.get().status {
                                    ui.reveal(Some(o.output));
                                }
                            },
                        )
                        .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(dynamic(move || match row.get().status {
                    Status::Done(o) if !o.kept_original => {
                        icon("circle-check", 16.0, |p| p.accent).into_element()
                    }
                    Status::Failed(_) => icon("circle-alert", 16.0, |p| p.danger).into_element(),
                    Status::Running(_) => icon("loader-circle", 16.0, |p| p.accent)
                        .animate_spin()
                        .into_element(),
                    _ => view().w(px(16.0)).into_element(),
                }))
                .child(dynamic(move || {
                    if ui.state.with(|m| m.running) {
                        view().hidden().into_element()
                    } else {
                        icon_button(
                            ui,
                            &format!("remove-{id}"),
                            "x",
                            |s| s.remove_file_tooltip,
                            move || ui.remove(id),
                        )
                        .into_element()
                    }
                })),
        )
        .child(dynamic(move || {
            if let Status::Running(p) = row.get().status {
                view()
                    .ml(px(46.0))
                    .h(px(4.0))
                    .rounded_full()
                    .bg(move || rgb(palette().track))
                    .child(
                        view()
                            .h(px(4.0))
                            .w(percentage(p.clamp(0.0, 0.99) * 100.0))
                            .bg(move || rgb(palette().accent)),
                    )
                    .into_element()
            } else {
                view().hidden().into_element()
            }
        }))
}
fn footer(ui: Ui) -> impl IntoElement {
    let done = computed(move || ui.state.with(finished));
    let nonempty = computed(move || ui.state.with(|m| !m.rows.is_empty()));
    view()
        .test_id("main-footer")
        .h(px(64.0))
        .flex_shrink_0()
        .px(px(16.0))
        .flex_row()
        .items_center()
        .gap(px(12.0))
        .border_t_1()
        .border_color(move || rgb(palette().border))
        .bg(move || rgb(palette().card))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .child(
                    text(move || ui.state.with(|m| summary(m).0))
                        .text_size(px(14.0))
                        .truncate()
                        .text_color(move || rgb(palette().muted)),
                )
                .child(dynamic(move || {
                    let pct = ui.state.with(|m| summary(m).1);
                    if let Some(pct) = pct {
                        view()
                            .px(px(8.0))
                            .py(px(2.0))
                            .rounded_full()
                            .bg(move || rgb(palette().accent_soft))
                            .child(
                                text(pct)
                                    .text_size(px(12.0))
                                    .text_color(move || rgb(palette().accent)),
                            )
                            .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                })),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .child(dynamic(move || {
                    if !done.get()
                        && ui
                            .state
                            .with(|m| m.rows.iter().any(|r| matches!(r.status, Status::Done(_))))
                    {
                        icon_button(
                            ui,
                            "reveal-output",
                            "folder-open",
                            move |_| i18n::reveal_label(ui.state.with(|m| m.locale())),
                            move || ui.reveal(ui.state.with(|m| m.output())),
                        )
                        .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(dynamic(move || {
                    if done.get() {
                        icon_button(
                            ui,
                            "recompress",
                            "rotate-ccw",
                            |s| s.recompress,
                            move || ui.primary(true),
                        )
                        .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(dynamic(move || {
                    if nonempty.get() {
                        icon_button(ui, "clear", "trash", |s| s.clear, move || ui.clear())
                            .disabled(move || ui.state.with(|m| m.running))
                            .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(
                    nsh_base::button()
                        .identified("primary-go")
                        .hover(move |s| {
                            s.bg(rgb(ui.state.with(|m| {
                                if m.rows.is_empty() {
                                    palette().primary_disabled_bg
                                } else if m.running {
                                    palette().border
                                } else {
                                    palette().accent_hover
                                }
                            })))
                        })
                        .min_w(px(184.0))
                        .h(px(40.0))
                        .px(px(18.0))
                        .rounded(px(10.0))
                        .flex_row()
                        .items_center()
                        .justify_center()
                        .gap(px(8.0))
                        .disabled(move || {
                            ui.state.with(|m| {
                                m.rows.is_empty() || m.importing > 0 || m.dialog || m.stopping
                            })
                        })
                        .bg(move || {
                            rgb(ui.state.with(|m| {
                                if m.rows.is_empty() {
                                    palette().primary_disabled_bg
                                } else if m.running {
                                    palette().track
                                } else {
                                    palette().accent
                                }
                            }))
                        })
                        .on_press(move || ui.primary(false))
                        .child(dynamic(move || {
                            if ui.state.with(|m| m.running) {
                                icon("square", 16.0, |p| p.text).into_element()
                            } else if done.get() {
                                icon("folder-open", 16.0, |_| crate::palette::on_accent())
                                    .into_element()
                            } else if ui.state.with(|m| m.rows.is_empty()) {
                                icon("play", 16.0, |p| p.primary_disabled_text).into_element()
                            } else {
                                icon("play", 16.0, |_| crate::palette::on_accent()).into_element()
                            }
                        }))
                        .child(
                            text(move || {
                                ui.state.with(|m| {
                                    if m.running {
                                        i18n::stop_with_progress(
                                            m.locale(),
                                            processed(m),
                                            m.rows.len(),
                                        )
                                    } else if finished(m) {
                                        i18n::reveal_label(m.locale()).into()
                                    } else {
                                        i18n::start_compress_with_count(
                                            m.locale(),
                                            m.rows
                                                .iter()
                                                .filter(|r| {
                                                    matches!(
                                                        r.status,
                                                        Status::Pending
                                                            | Status::Probing
                                                            | Status::Cancelled
                                                            | Status::Failed(_)
                                                    )
                                                })
                                                .count(),
                                        )
                                    }
                                })
                            })
                            .text_size(px(14.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || {
                                rgb(ui.state.with(|m| {
                                    if m.rows.is_empty() {
                                        palette().primary_disabled_text
                                    } else if m.running {
                                        palette().text
                                    } else {
                                        crate::palette::on_accent()
                                    }
                                }))
                            }),
                        ),
                ),
        )
}
fn reset_active(ui: Ui) {
    let id = ui.state.with(|m| m.config.active_preset_id.clone());
    ui.state.update(|m| {
        m.reset(&id);
        m.widget_epoch += 1;
    });
    ui.persist(false);
}

fn settings_sheet(ui: Ui) -> impl IntoElement {
    let section = computed(move || ui.state.with(|m| m.section));
    view()
        .test_id("settings-sheet")
        .flex_1()
        .min_h_0()
        .bg(move || theme().background)
        .child(dynamic(move || {
            let current = section.get();
            let index = if current == Section::Compression {
                0
            } else {
                1
            };
            let (x, y) = ui.scrolls.with(|p| p[index]);
            // The scroll view paints past its siblings. Keep the header inside
            // the scroller and sticky so it stays above the moving groups.
            scroll()
                .test_id("settings-scroll")
                .flex_1()
                .min_h_0()
                .content_offset(point(px(x), px(y)))
                .on_scroll(move |e: &ScrollEvent| {
                    ui.scrolls.with(|p| p[index] = (e.offset.x.0, e.offset.y.0))
                })
                .child(settings_header(ui))
                .child(notice(ui))
                .child(view().p_4().child(if current == Section::Compression {
                    compression(ui).into_element()
                } else {
                    general(ui).into_element()
                }))
        }))
}
/// The sheet header: its title and close button, then the two categories as
/// tabs. The selected tab is marked by its own surface, not an underline.
fn settings_header(ui: Ui) -> impl IntoElement {
    view()
        .test_id("settings-header")
        .sticky()
        .top_0()
        .z_index(2)
        .w_full()
        .flex_shrink_0()
        .gap_2()
        .ps_4()
        .pe_3()
        .pt_2()
        .pb_2()
        .border_b_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    text(move || strings(ui).settings_title)
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || theme().card_foreground),
                )
                .child(ghost_icon_button(
                    ui,
                    "close-settings",
                    "x",
                    |s| s.close_settings,
                    move || ui.settings(false),
                )),
        )
        .child(
            nsh_base::tabs()
                .identified("settings-navigation")
                .flex_row()
                .gap_1()
                .child(settings_tab(
                    ui,
                    Section::Compression,
                    "settings-compression",
                    |s| s.settings_compression_output,
                ))
                .child(settings_tab(
                    ui,
                    Section::General,
                    "settings-general",
                    |s| s.settings_general,
                )),
        )
}
fn settings_tab(ui: Ui, value: Section, id: &'static str, pick: Pick) -> impl IntoElement {
    let selected = move || ui.state.with(|m| m.section == value);
    nsh_base::tab()
        .identified(id)
        .selected(selected)
        .on_press(move |_: &()| ui.section(value))
        .px_3()
        .py_1()
        .rounded_lg()
        .hover(|s| s.bg(move || theme().secondary))
        .selected_style(|s| s.bg(move || theme().secondary))
        .child(
            text(move || pick(strings(ui)))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    if selected() {
                        theme().card_foreground
                    } else {
                        theme().muted_foreground
                    }
                }),
        )
}
fn compression(ui: Ui) -> impl IntoElement {
    view()
        .gap_6()
        .child(preset_section(ui))
        .child(compress_section(ui))
        .child(resize_section(ui))
        .child(output_section(ui))
        .child(advanced_section(ui))
}
/// The active preset is a choice from a list, so it is a select. Creating,
/// renaming, restoring and deleting are secondary commands of that preset,
/// so they live in one visible menu beside it.
fn preset_section(ui: Ui) -> impl IntoElement {
    let editing = computed(move || ui.state.with(|m| m.editing_preset.is_some()));
    section(ui, |s| s.presets_title)
        .test_id("preset-bar")
        .child(
            group().child(
                row(false)
                    .child(described(
                        ui,
                        |s| s.active_preset_label,
                        |s| s.autosave_hint,
                        None,
                    ))
                    .child(
                        view()
                            .flex_row()
                            .flex_shrink_0()
                            .items_center()
                            .gap_1()
                            .child(dynamic(move || {
                                if editing.get() {
                                    rename_input(ui).into_element()
                                } else {
                                    preset_select(ui).into_element()
                                }
                            }))
                            .child(preset_menu(ui)),
                    ),
            ),
        )
}
fn preset_select(ui: Ui) -> impl IntoElement {
    select(
        ui,
        "preset-select",
        |s| s.active_preset_label,
        move || {
            ui.state.with(|m| {
                m.config
                    .presets
                    .iter()
                    .map(|p| SelectItem::new(p.id.clone(), p.display_name(m.locale()).to_owned()))
                    .collect()
            })
        },
        move || ui.state.with(|m| m.config.active_preset_id.clone()),
        move |id| ui.switch_preset(id),
    )
}
fn preset_menu(ui: Ui) -> impl IntoElement {
    let builtin = move || ui.state.with(|m| m.config.active().builtin);
    let pristine = move || {
        ui.state.with(|m| {
            Preset::reference_options_for_id(&m.config.active_preset_id).unwrap_or_default()
                == *m.options()
        })
    };
    nsh_base::menu()
        .align(nsh_core::overlay::Align::End)
        .offset(px(4.0))
        .on_open(move || ui.state.update(|m| m.menu_open = true))
        .on_close(move || ui.state.update(|m| m.menu_open = false))
        .popup_class(POPUP_CLASS)
        .trigger(
            view()
                .test_id("preset-menu")
                .label(move || strings(ui).preset_actions)
                .size_7()
                .rounded_lg()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(move || theme().secondary))
                .active(|s| s.bg(move || theme().muted))
                .child(theme_icon("ellipsis", |t| t.muted_foreground)),
        )
        .child(menu_item(
            ui,
            "add-preset",
            |s| s.new_preset_action,
            move || ui.locked(),
            move || ui.new_preset(),
        ))
        .child(menu_item(
            ui,
            "rename-preset",
            |s| s.edit_preset_tooltip,
            move || ui.locked() || builtin(),
            move || {
                let id = ui.state.with(|m| m.config.active_preset_id.clone());
                ui.begin_rename(id);
            },
        ))
        .child(menu_item(
            ui,
            "reset-preset",
            |s| s.reset_preset_action,
            move || ui.locked() || pristine(),
            move || reset_active(ui),
        ))
        .child(menu_separator())
        .child(menu_item(
            ui,
            "delete-preset",
            |s| s.delete_preset_action,
            move || ui.locked() || builtin(),
            move || ui.delete_active_preset(),
        ))
}
fn rename_input(ui: Ui) -> impl IntoElement {
    let reference = element_ref();
    ui.spawn(async move {
        next_frame().await;
        reference.focus();
    });
    let id = untracked(|| ui.state.with(|m| m.editing_preset.clone()));
    nsh_core::element::input()
        .test_id("preset-name")
        .element_ref(&reference)
        .label(move || strings(ui).preset_name_placeholder)
        .value(ui.rename_draft)
        .w_32()
        .min_h_7()
        .px_2()
        .py_1()
        .text_sm()
        .rounded_lg()
        .border_1()
        .border_color(move || theme().ring)
        .bg(move || theme().card)
        .text_color(move || theme().card_foreground)
        .on_change(move |v: &str| ui.rename_draft.set(v.to_owned()))
        .on_composition_change(move |e: &Composition| ui.composing.set(e.composing))
        .on_submit(move |_: &str| ui.commit_rename())
        .on_blur(move || {
            ui.composing.set(false);
            if ui.state.with(|m| m.editing_preset == id) {
                ui.commit_rename();
            }
        })
}
/// Format first, because it decides whether a quality applies at all.
fn compress_section(ui: Ui) -> impl IntoElement {
    let format = computed(move || ui.state.with(|m| m.options().output_format));
    section(ui, |s| s.section_compression).child(
        group()
            .child(format_row(ui))
            .child(dynamic(move || {
                if matches!(
                    format.get(),
                    OutputFormat::Jpeg | OutputFormat::Webp | OutputFormat::Avif
                ) {
                    quality_row(ui).into_element()
                } else {
                    view().hidden().into_element()
                }
            }))
            .child(level_row(ui)),
    )
}
fn format_row(ui: Ui) -> impl IntoElement {
    row(false)
        .test_id("format-card")
        .child(described(
            ui,
            |s| s.output_format_title,
            |s| s.output_format_desc,
            Some(|s| s.output_format_help),
        ))
        .child(select(
            ui,
            "output-format",
            |s| s.output_format_title,
            move || {
                ui.state.with(|m| {
                    OutputFormat::all()
                        .iter()
                        .enumerate()
                        .map(|(i, f)| SelectItem::new(i.to_string(), f.label_in(m.locale())))
                        .collect()
                })
            },
            move || {
                ui.state.with(|m| {
                    OutputFormat::all()
                        .iter()
                        .position(|f| *f == m.options().output_format)
                        .unwrap_or(0)
                        .to_string()
                })
            },
            move |s| {
                if let Some(format) = s
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| OutputFormat::all().get(i))
                    .copied()
                {
                    ui.edit(move |o| o.output_format = format, false);
                }
            },
        ))
}
/// The words around a slider: its title, its help, and what each end means.
struct SliderCopy {
    title: Pick,
    help: Pick,
    tag: Pick,
    low: Pick,
    high: Pick,
}
/// Title, tag and figure on one line, the rail under them, and what each end
/// of the rail means. The figure is tabular so it holds still while dragging.
fn slider_row(
    ui: Ui,
    id: &'static str,
    copy: SliderCopy,
    value: impl Fn() -> String + 'static,
    rail_control: impl IntoElement,
) -> View {
    let SliderCopy {
        title,
        help,
        tag,
        low,
        high,
    } = copy;
    stacked_row(true)
        .test_id(id)
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .child(
                    view()
                        .flex_1()
                        .min_w_0()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            view().tooltip(popup_text(ui, help)).child(
                                text(move || title(strings(ui)))
                                    .text_sm()
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(move || theme().card_foreground),
                            ),
                        )
                        .child(badge(move || tag(strings(ui)).into())),
                )
                .child(
                    text(value)
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .tabular_nums()
                        .text_color(move || theme().card_foreground),
                ),
        )
        .child(rail_control)
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(description(move || low(strings(ui)).into()))
                .child(description(move || high(strings(ui)).into())),
        )
}
fn quality(ui: &ghostie_core::OptimizeOptions) -> u8 {
    match ui.output_format {
        OutputFormat::Jpeg => ui.jpeg_quality,
        OutputFormat::Webp => ui.webp_quality,
        OutputFormat::Avif => ui.avif_quality,
        _ => 0,
    }
}
fn quality_row(ui: Ui) -> impl IntoElement {
    slider_row(
        ui,
        "quality-card",
        SliderCopy {
            title: |s| s.quality_title,
            help: |s| s.quality_help,
            tag: |s| s.quality_lossy_badge,
            low: |s| s.quality_small,
            high: |s| s.quality_sharp,
        },
        move || ui.state.with(|m| quality(m.options()).to_string()),
        rail(
            ui,
            "quality",
            |s| s.quality_title,
            100.0,
            quality,
            |o, v| match o.output_format {
                OutputFormat::Jpeg => o.jpeg_quality = v,
                OutputFormat::Webp => o.webp_quality = v,
                OutputFormat::Avif => o.avif_quality = v,
                _ => {}
            },
        ),
    )
}
fn level_row(ui: Ui) -> impl IntoElement {
    slider_row(
        ui,
        "level-card",
        SliderCopy {
            title: |s| s.compression_level_title,
            help: |s| s.compression_level_help,
            tag: |s| s.compression_level_subtitle,
            low: |s| s.level_fast,
            high: |s| s.level_smallest,
        },
        move || ui.state.with(|m| m.options().compression_level.to_string()),
        rail(
            ui,
            "png-level",
            |s| s.compression_level_title,
            6.0,
            |o| o.compression_level,
            |o, v| o.compression_level = v,
        ),
    )
}
fn resize_section(ui: Ui) -> impl IntoElement {
    section(ui, |s| s.section_size).child(
        group().child(
            row(false)
                .test_id("resize-card")
                .child(
                    label_block(ui, |s| s.resize_title, Some(|s| s.resize_help)).child(
                        description(move || {
                            ui.state.with(|m| {
                                let o = m.options();
                                if o.resize_width == 0 && o.resize_height == 0 {
                                    strings(ui).resize_hint_both_zero
                                } else if o.resize_width == 0 || o.resize_height == 0 {
                                    strings(ui).resize_hint_one_side
                                } else {
                                    strings(ui).resize_hint_exact
                                }
                                .into()
                            })
                        }),
                    ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .child(view().w_20().child(input(ui, "resize-width", Field::Width)))
                        .child(description(|| "×".into()))
                        .child(
                            view()
                                .w_20()
                                .child(input(ui, "resize-height", Field::Height)),
                        )
                        .child(description(|| "px".into())),
                ),
        ),
    )
}
fn output_section(ui: Ui) -> impl IntoElement {
    let custom = computed(move || ui.state.with(|m| m.options().save_mode == SaveMode::Custom));
    let overwrites = computed(move || {
        ui.state
            .with(|m| crate::model::would_overwrite(m.options()))
    });
    view()
        .test_id("save-card")
        .gap_2()
        .child(
            section_header(ui, |s| s.section_output).child(
                text(move || {
                    if overwrites.get() {
                        strings(ui).overwrites_original
                    } else {
                        strings(ui).saves_new_file
                    }
                })
                .text_xs()
                .text_color(move || {
                    if overwrites.get() {
                        theme().color("warning").unwrap_or(theme().destructive)
                    } else {
                        theme().muted_foreground
                    }
                }),
            ),
        )
        .child(
            group()
                .child(
                    row(false)
                        .child(label_block(
                            ui,
                            |s| s.save_into_title,
                            Some(|s| s.save_into_help),
                        ))
                        .child(select(
                            ui,
                            "save-mode",
                            |s| s.save_into_title,
                            move || {
                                vec![
                                    SelectItem::new("original", strings(ui).save_original_mode),
                                    SelectItem::new("custom", strings(ui).save_custom_mode),
                                ]
                            },
                            move || if custom.get() { "custom" } else { "original" }.into(),
                            move |v| {
                                let mode = if v == "custom" {
                                    SaveMode::Custom
                                } else {
                                    SaveMode::Original
                                };
                                ui.edit(move |o| o.save_mode = mode, false);
                            },
                        )),
                )
                .child(dynamic(move || {
                    if custom.get() {
                        row(true)
                            .child(view().flex_1().min_w_0().child(input(
                                ui,
                                "output-directory",
                                Field::Directory,
                            )))
                            .child(default_button(
                                ui,
                                "pick-dir",
                                |s| s.browse_dir,
                                move || ui.pick_output(),
                            ))
                            .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(name_row(ui, false))
                .child(name_row(ui, true)),
        )
}
/// The subfolder and suffix rows. Each previews the name it produces, so the
/// effect reads before any image is compressed.
fn name_row(ui: Ui, suffix: bool) -> impl IntoElement {
    let (id, input_id, field) = if suffix {
        ("suffix-enabled", "suffix", Field::Suffix)
    } else {
        ("subfolder-enabled", "subfolder-name", Field::Subfolder)
    };
    let title: Pick = if suffix {
        |s| s.add_suffix
    } else {
        |s| s.add_subfolder
    };
    let help: Pick = if suffix {
        |s| s.suffix_help
    } else {
        |s| s.subfolder_help
    };
    let get: fn(&ghostie_core::OptimizeOptions) -> bool = if suffix {
        |o| o.add_suffix
    } else {
        |o| o.add_subfolder
    };
    let set: fn(&mut ghostie_core::OptimizeOptions, bool) = if suffix {
        |o, v| o.add_suffix = v
    } else {
        |o, v| o.add_subfolder = v
    };
    let enabled = computed(move || ui.state.with(|m| get(m.options())));
    row(true)
        .child(
            label_block(ui, title, Some(help)).child(
                description(move || {
                    ui.state.with(|m| {
                        let (sub, suf) = ghostie_core::example_names(m.options());
                        let result = if suffix {
                            suf
                        } else {
                            sub.trim_start_matches('/').to_owned()
                        };
                        format!("example.png → {result}")
                    })
                })
                .truncate(),
            ),
        )
        .child(
            view()
                .flex_row()
                .flex_shrink_0()
                .items_center()
                .gap_3()
                .child(dynamic(move || {
                    if enabled.get() {
                        view()
                            .w_24()
                            .child(input(ui, input_id, field))
                            .into_element()
                    } else {
                        view().hidden().into_element()
                    }
                }))
                .child(switch(ui, id, title, get, set)),
        )
}
/// Advanced options stay folded: a disclosure row opens them in place.
fn advanced_section(ui: Ui) -> impl IntoElement {
    let expanded = computed(move || ui.state.with(|m| m.advanced));
    group()
        .test_id("advanced-card")
        .child(
            nsh_base::button()
                .identified("toggle-advanced")
                .flex_row()
                .items_center()
                .justify_between()
                .gap_3()
                .px_3()
                .py_2()
                .min_h_11()
                .rounded_xl()
                .hover(|s| s.bg(move || theme().secondary))
                .on_press(move || ui.state.update(|m| m.advanced = !m.advanced))
                .child(
                    text(move || strings(ui).advanced_title)
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(move || theme().card_foreground),
                )
                .child(dynamic(move || {
                    if expanded.get() {
                        theme_icon("chevron-up", |t| t.muted_foreground).into_element()
                    } else {
                        theme_icon("chevron-down", |t| t.muted_foreground).into_element()
                    }
                })),
        )
        .child(dynamic(move || {
            if expanded.get() {
                advanced_rows(ui).into_element()
            } else {
                view().hidden().into_element()
            }
        }))
}
fn toggle_row(
    ui: Ui,
    id: &'static str,
    copy: [Pick; 3],
    get: fn(&ghostie_core::OptimizeOptions) -> bool,
    set: fn(&mut ghostie_core::OptimizeOptions, bool),
) -> View {
    let [title, desc, help] = copy;
    row(true)
        .child(described(ui, title, desc, Some(help)))
        .child(switch(ui, id, title, get, set))
}
fn advanced_rows(ui: Ui) -> impl IntoElement {
    view()
        .child(
            row(true)
                .child(described(
                    ui,
                    |s| s.strip_title,
                    |s| s.strip_desc,
                    Some(|s| s.strip_help),
                ))
                .child(select(
                    ui,
                    "strip",
                    |s| s.strip_title,
                    move || {
                        ui.state.with(|m| {
                            StripMode::all()
                                .iter()
                                .enumerate()
                                .map(|(i, mode)| {
                                    SelectItem::new(i.to_string(), mode.label_in(m.locale()))
                                })
                                .collect()
                        })
                    },
                    move || {
                        ui.state.with(|m| {
                            StripMode::all()
                                .iter()
                                .position(|mode| *mode == m.options().strip)
                                .unwrap_or(0)
                                .to_string()
                        })
                    },
                    move |s| {
                        if let Some(mode) = s
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| StripMode::all().get(i))
                            .copied()
                        {
                            ui.edit(move |o| o.strip = mode, false);
                        }
                    },
                )),
        )
        .child(toggle_row(
            ui,
            "interlace",
            [
                |s| s.interlace_title,
                |s| s.interlace_desc,
                |s| s.interlace_help,
            ],
            |o| o.interlace == InterlaceMode::Adam7,
            |o, v| {
                o.interlace = if v {
                    InterlaceMode::Adam7
                } else {
                    InterlaceMode::Off
                }
            },
        ))
        .child(toggle_row(
            ui,
            "zopfli",
            [|s| s.zopfli_title, |s| s.zopfli_desc, |s| s.zopfli_help],
            |o| o.zopfli,
            |o, v| o.zopfli = v,
        ))
        .child(toggle_row(
            ui,
            "optimize-alpha",
            [|s| s.alpha_title, |s| s.alpha_desc, |s| s.alpha_help],
            |o| o.optimize_alpha,
            |o, v| o.optimize_alpha = v,
        ))
        .child(toggle_row(
            ui,
            "preserve-time",
            [|s| s.mtime_title, |s| s.mtime_desc, |s| s.mtime_help],
            |o| o.preserve_timestamps,
            |o, v| o.preserve_timestamps = v,
        ))
        .child(toggle_row(
            ui,
            "keep-original",
            [
                |s| s.keep_bigger_title,
                |s| s.keep_bigger_desc,
                |s| s.keep_bigger_help,
            ],
            |o| o.keep_original_if_bigger,
            |o, v| o.keep_original_if_bigger = v,
        ))
        .child(toggle_row(
            ui,
            "shrink-only",
            [
                |s| s.shrink_only_title,
                |s| s.shrink_only_desc,
                |s| s.shrink_only_help,
            ],
            |o| o.shrink_only,
            |o, v| o.shrink_only = v,
        ))
        .child(toggle_row(
            ui,
            "replace-existing",
            [
                |s| s.replace_existing_title,
                |s| s.replace_existing_desc,
                |s| s.replace_existing_help,
            ],
            |o| o.replace_existing,
            |o, v| o.replace_existing = v,
        ))
        .child(
            row(true)
                .child(described(
                    ui,
                    |s| s.threads_title,
                    |s| s.threads_desc,
                    Some(|s| s.threads_help),
                ))
                .child(select(
                    ui,
                    "threads",
                    |s| s.threads_title,
                    move || {
                        std::iter::once(ThreadSetting::Auto)
                            .chain([1, 2, 4, 8, 12, 16].into_iter().map(ThreadSetting::Fixed))
                            .map(|t| {
                                SelectItem::new(
                                    match t {
                                        ThreadSetting::Auto => "0".into(),
                                        ThreadSetting::Fixed(n) => n.to_string(),
                                    },
                                    t.label_in(ui.state.with(|m| m.locale())),
                                )
                            })
                            .collect()
                    },
                    move || {
                        ui.state.with(|m| match m.options().threads {
                            ThreadSetting::Auto => "0".into(),
                            ThreadSetting::Fixed(n) => n.to_string(),
                        })
                    },
                    move |s| {
                        if let Ok(n) = s.parse() {
                            ui.edit(
                                move |o| {
                                    o.threads = if n == 0 {
                                        ThreadSetting::Auto
                                    } else {
                                        ThreadSetting::Fixed(n)
                                    }
                                },
                                false,
                            );
                        }
                    },
                )),
        )
}
fn general(ui: Ui) -> impl IntoElement {
    view()
        .gap_2()
        .child(
            group()
                .test_id("appearance-language-card")
                .child(
                    row(false)
                        .child(label_block(ui, |s| s.appearance_section, None))
                        .child(select(
                            ui,
                            "theme",
                            |s| s.appearance_section,
                            move || {
                                let s = strings(ui);
                                vec![
                                    SelectItem::new("system", s.theme_system),
                                    SelectItem::new("light", s.theme_light),
                                    SelectItem::new("dark", s.theme_dark),
                                ]
                            },
                            move || {
                                ui.state
                                    .with(|m| match m.config.theme {
                                        ThemePreference::System => "system",
                                        ThemePreference::Light => "light",
                                        ThemePreference::Dark => "dark",
                                    })
                                    .into()
                            },
                            move |v| {
                                let theme = match v.as_str() {
                                    "light" => ThemePreference::Light,
                                    "dark" => ThemePreference::Dark,
                                    _ => ThemePreference::System,
                                };
                                ui.state.update(|m| {
                                    m.config.theme = theme;
                                    m.changed();
                                });
                                ui.persist(false);
                            },
                        )),
                )
                .child(
                    row(true)
                        .child(label_block(ui, |s| s.language_section, None))
                        .child(select(
                            ui,
                            "language",
                            |s| s.language_section,
                            move || {
                                vec![
                                    SelectItem::new("system", strings(ui).lang_system),
                                    SelectItem::new("zh", "简体中文"),
                                    SelectItem::new("en", "English"),
                                ]
                            },
                            move || {
                                ui.state
                                    .with(|m| match m.config.language {
                                        LanguagePreference::System => "system",
                                        LanguagePreference::ZhCn => "zh",
                                        LanguagePreference::En => "en",
                                    })
                                    .into()
                            },
                            move |v| {
                                let language = match v.as_str() {
                                    "zh" => LanguagePreference::ZhCn,
                                    "en" => LanguagePreference::En,
                                    _ => LanguagePreference::System,
                                };
                                ui.state.update(|m| {
                                    m.config.language = language;
                                    m.changed();
                                });
                                ui.persist(false);
                            },
                        )),
                ),
        )
        .child(
            view()
                .px_3()
                .child(description(move || strings(ui).about_footer.into())),
        )
}
