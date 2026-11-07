//! The original GPUI window structure rendered with NSH controls.
use crate::{
    bindings::Ui,
    components::*,
    i18n::{self, UiStrings},
    icons::icon,
    model::{Model, Section, Status},
    palette::palette,
};
use ghostie_core::{
    InterlaceMode, LanguagePreference, OutputFormat, Preset, SaveMode, StripMode, ThemePreference,
    ThreadSetting,
};
use nsh_base::SelectItem;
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
        .min_h(px(0.0))
        .bg(move || rgb(palette().bg))
        .child(dynamic(move || {
            let current = section.get();
            let index = if current == Section::Compression {
                0
            } else {
                1
            };
            let (x, y) = ui.scrolls.with(|p| p[index]);
            // The scroll view paints past its siblings. Keep the chrome inside
            // the scroller and sticky so it stays above the moving cards.
            scroll()
                .test_id("settings-scroll")
                .flex_1()
                .min_h(px(0.0))
                .content_offset(point(px(x), px(y)))
                .on_scroll(move |e: &ScrollEvent| {
                    ui.scrolls.with(|p| p[index] = (e.offset.x.0, e.offset.y.0))
                })
                .child(
                    view()
                        .test_id("settings-header")
                        .sticky()
                        .top(px(0.0))
                        .z_index(2)
                        .w_full()
                        .h(px(44.0))
                        .flex_shrink_0()
                        .px(px(16.0))
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .border_b_1()
                        .border_color(move || rgb(palette().border))
                        .bg(move || rgb(palette().card))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .items_center()
                                .child(icon("settings", 16.0, |p| p.text))
                                .child(
                                    label(ui, |s| s.settings_title)
                                        .font_weight(FontWeight::SEMIBOLD),
                                ),
                        )
                        .child(
                            button(
                                ui,
                                "close-settings",
                                |s| s.close_settings,
                                move || ui.settings(false),
                            )
                            .disabled(false)
                            .child(icon("x", 16.0, |p| p.muted)),
                        ),
                )
                .child(
                    view()
                        .test_id("settings-navigation")
                        .sticky()
                        .top(px(44.0))
                        .z_index(2)
                        .w_full()
                        .flex_row()
                        .flex_shrink_0()
                        .px(px(16.0))
                        .gap(px(16.0))
                        .bg(move || rgb(palette().card))
                        .border_b_1()
                        .border_color(move || rgb(palette().border))
                        .children(
                            [
                                (
                                    Section::Compression,
                                    "settings-compression",
                                    (|s: &UiStrings| s.settings_compression_output)
                                        as fn(&UiStrings) -> &'static str,
                                ),
                                (
                                    Section::General,
                                    "settings-general",
                                    (|s: &UiStrings| s.settings_general)
                                        as fn(&UiStrings) -> &'static str,
                                ),
                            ]
                            .into_iter()
                            .map(move |(value, id, pick)| {
                                nsh_base::button()
                                    .identified(id)
                                    .py(px(8.0))
                                    .border_b(px(2.0))
                                    .border_color(move || {
                                        rgb(if ui.state.with(|m| m.section == value) {
                                            palette().accent
                                        } else {
                                            palette().card
                                        })
                                    })
                                    .on_press(move || ui.section(value))
                                    .child(
                                        label(ui, pick).font_weight(FontWeight::MEDIUM).text_color(
                                            move || {
                                                rgb(if ui.state.with(|m| m.section == value) {
                                                    palette().accent
                                                } else {
                                                    palette().muted
                                                })
                                            },
                                        ),
                                    )
                            }),
                        ),
                )
                .child(notice(ui))
                .child(
                    view()
                        .px(px(16.0))
                        .pt(px(8.0))
                        .pb(px(16.0))
                        .gap(px(8.0))
                        .child(if current == Section::Compression {
                            compression(ui).into_element()
                        } else {
                            general(ui).into_element()
                        }),
                )
        }))
}
fn preset_bar(ui: Ui) -> impl IntoElement {
    view()
        .test_id("preset-bar")
        .gap(px(8.0))
        .flex_shrink_0()
        .child(label(ui, |s| s.presets_title).font_weight(FontWeight::MEDIUM))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(px(8.0))
                .items_center()
                .child(
                    view()
                        .test_id("preset-tabs")
                        .flex_row()
                        .flex_wrap()
                        .gap(px(4.0))
                        .p(px(4.0))
                        .rounded(px(8.0))
                        .bg(move || rgb(palette().track))
                        .child(each(
                            move || ui.state.with(|m| m.config.presets.clone()),
                            |p| p.id.clone(),
                            move |preset, _| {
                                let id = preset.get().id;
                                let select_id = id.clone();
                                let rename_id = id.clone();
                                let editing_id = id.clone();
                                let active_id = id.clone();
                                let editing = computed(move || {
                                    ui.state.with(|m| {
                                        m.editing_preset.as_deref() == Some(editing_id.as_str())
                                    })
                                });
                                let active = computed(move || {
                                    ui.state.with(|m| m.config.active_preset_id == active_id)
                                });
                                view()
                                    .h(px(32.0))
                                    .flex_row()
                                    .items_center()
                                    .gap(px(4.0))
                                    .px(px(8.0))
                                    .rounded(px(8.0))
                                    .border_1()
                                    .border_color(move || {
                                        rgb(if active.get() {
                                            palette().border
                                        } else {
                                            palette().track
                                        })
                                    })
                                    .bg(move || {
                                        rgb(if active.get() {
                                            palette().card
                                        } else {
                                            palette().track
                                        })
                                    })
                                    .child(dynamic(move || {
                                        if editing.get() {
                                            rename_input(ui).into_element()
                                        } else {
                                            let pick = select_id.clone();
                                            nsh_base::button()
                                                .identified(&format!("preset-tab-{pick}"))
                                                .px(px(4.0))
                                                .py(px(2.0))
                                                .disabled(move || ui.locked())
                                                .on_press(move || ui.switch_preset(pick.clone()))
                                                .child(
                                                    text(move || {
                                                        let p = preset.get();
                                                        ui.state.with(|m| {
                                                            p.display_name(m.locale()).to_owned()
                                                        })
                                                    })
                                                    .text_size(px(14.0))
                                                    .text_color(move || {
                                                        rgb(if active.get() {
                                                            palette().accent
                                                        } else {
                                                            palette().text
                                                        })
                                                    }),
                                                )
                                                .into_element()
                                        }
                                    }))
                                    .child(dynamic(move || {
                                        if active.get() && !editing.get() {
                                            let id = rename_id.clone();
                                            icon_button(
                                                ui,
                                                &format!("edit-{id}"),
                                                "pencil",
                                                |s| s.edit_preset_tooltip,
                                                move || ui.begin_rename(id.clone()),
                                            )
                                            .disabled(move || preset.get().builtin)
                                            .into_element()
                                        } else {
                                            view().hidden().into_element()
                                        }
                                    }))
                            },
                        )),
                )
                .child(
                    button(
                        ui,
                        "add-preset",
                        |s| s.new_preset_action,
                        move || ui.new_preset(),
                    )
                    .h(px(32.0))
                    .child(icon("plus", 16.0, |p| p.text)),
                ),
        )
        .child(hint(ui, |s| s.autosave_hint))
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
        .w(px(96.0))
        .h(px(28.0))
        .px(px(6.0))
        .rounded(px(6.0))
        .border_1()
        .border_color(move || rgb(palette().border))
        .bg(move || rgb(palette().card))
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
fn compression(ui: Ui) -> impl IntoElement {
    let format = computed(move || ui.state.with(|m| m.options().output_format));
    view()
        .gap(px(8.0))
        .child(preset_bar(ui))
        .child(level_card(ui))
        .child(save_card(ui))
        .child(format_card(ui))
        .child(dynamic(move || {
            if matches!(
                format.get(),
                OutputFormat::Jpeg | OutputFormat::Webp | OutputFormat::Avif
            ) {
                quality_card(ui).into_element()
            } else {
                view().hidden().into_element()
            }
        }))
        .child(resize_card(ui))
        .child(advanced(ui))
        .child(preset_actions(ui))
        // The header and tabs stick inside this scroller. A short tail lets
        // the preset track scroll fully under the tab underline; more than
        // this starts clipping the next card.
        .child(view().h(px(8.0)).flex_shrink_0())
}
fn level_card(ui: Ui) -> impl IntoElement {
    card()
        .test_id("level-card")
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap(px(6.0))
                        .child(parameter(
                            ui,
                            "gauge",
                            |s| s.compression_level_title,
                            |s| s.compression_level_help,
                        ))
                        .child(
                            text(move || format!("· {}", strings(ui).compression_level_subtitle))
                                .text_size(px(12.0))
                                .text_color(move || rgb(palette().muted)),
                        ),
                )
                .child(
                    text(move || ui.state.with(|m| m.options().compression_level.to_string()))
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || rgb(palette().accent)),
                ),
        )
        .child(rail(
            ui,
            "png-level",
            6.0,
            |o| o.compression_level,
            |o, v| o.compression_level = v,
        ))
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(hint(ui, |s| s.level_fast))
                .child(hint(ui, |s| s.level_smallest)),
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
fn quality_card(ui: Ui) -> impl IntoElement {
    card()
        .test_id("quality-card")
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .items_center()
                        .child(parameter(
                            ui,
                            "gauge",
                            |s| s.quality_title,
                            |s| s.quality_help,
                        ))
                        .child(
                            text(move || {
                                ui.state.with(|m| {
                                    format!(
                                        "· {} · {}",
                                        m.options().output_format.label_in(m.locale()),
                                        strings(ui).quality_lossy_badge
                                    )
                                })
                            })
                            .text_size(px(12.0))
                            .text_color(move || rgb(palette().warn)),
                        ),
                )
                .child(
                    text(move || ui.state.with(|m| quality(m.options()).to_string()))
                        .text_size(px(16.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(move || rgb(palette().accent)),
                ),
        )
        .child(rail(ui, "quality", 100.0, quality, |o, v| {
            match o.output_format {
                OutputFormat::Jpeg => o.jpeg_quality = v,
                OutputFormat::Webp => o.webp_quality = v,
                OutputFormat::Avif => o.avif_quality = v,
                _ => {}
            }
        }))
        .child(
            view()
                .flex_row()
                .justify_between()
                .child(hint(ui, |s| s.quality_small))
                .child(hint(ui, |s| s.quality_sharp)),
        )
}
fn save_card(ui: Ui) -> impl IntoElement {
    let custom = computed(move || ui.state.with(|m| m.options().save_mode == SaveMode::Custom));
    card()
        .test_id("save-card")
        .gap(px(6.0))
        .child(
            view()
                .flex_row()
                .justify_between()
                .items_center()
                .child(parameter(
                    ui,
                    "folder-output",
                    |s| s.save_into_title,
                    |s| s.save_into_help,
                ))
                .child(
                    text(move || {
                        ui.state.with(|m| {
                            if crate::model::would_overwrite(m.options()) {
                                strings(ui).overwrites_original
                            } else {
                                strings(ui).saves_new_file
                            }
                        })
                    })
                    .text_size(px(12.0))
                    .text_color(move || rgb(palette().muted)),
                ),
        )
        .child(
            view()
                .flex_row()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(px(8.0))
                .bg(move || rgb(palette().track))
                .child(
                    segment(
                        ui,
                        "save-original",
                        move || strings(ui).save_original_mode.into(),
                        move || !custom.get(),
                        false,
                        move || ui.edit(|o| o.save_mode = SaveMode::Original, false),
                    )
                    .flex_1(),
                )
                .child(
                    segment(
                        ui,
                        "save-custom",
                        move || strings(ui).save_custom_mode.into(),
                        move || custom.get(),
                        false,
                        move || ui.edit(|o| o.save_mode = SaveMode::Custom, false),
                    )
                    .flex_1(),
                ),
        )
        .child(dynamic(move || {
            if custom.get() {
                view()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(view().flex_1().child(input(
                        ui,
                        "output-directory",
                        Field::Directory,
                        |_| true,
                    )))
                    .child(
                        button(ui, "pick-dir", |s| s.browse_dir, move || ui.pick_output())
                            .child(icon("folder-open", 16.0, |p| p.text)),
                    )
                    .into_element()
            } else {
                view().hidden().into_element()
            }
        }))
        .child(check_row(ui, false))
        .child(check_row(ui, true))
}
fn check_row(ui: Ui, suffix: bool) -> impl IntoElement {
    let id = if suffix {
        "suffix-enabled"
    } else {
        "subfolder-enabled"
    };
    let title: fn(&UiStrings) -> &'static str = if suffix {
        |s| s.add_suffix
    } else {
        |s| s.add_subfolder
    };
    let help: fn(&UiStrings) -> &'static str = if suffix {
        |s| s.suffix_help
    } else {
        |s| s.subfolder_help
    };
    let field = if suffix {
        Field::Suffix
    } else {
        Field::Subfolder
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
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(checkbox(ui, id, title, get, set))
        .child(
            view()
                .tooltip(label(ui, help))
                .child(icon("circle-question-mark", 16.0, |p| p.muted)),
        )
        .child(
            text(move || {
                ui.state.with(|m| {
                    let (sub, suf) = ghostie_core::example_names(m.options());
                    if suffix {
                        suf
                    } else {
                        sub
                    }
                })
            })
            .flex_1()
            .min_w(px(0.0))
            .truncate()
            .text_size(px(12.0))
            .text_color(move || rgb(palette().muted)),
        )
        .child(view().w(px(120.0)).child(input(
            ui,
            if suffix { "suffix" } else { "subfolder-name" },
            field,
            if suffix {
                |o| o.add_suffix
            } else {
                |o| o.add_subfolder
            },
        )))
}
fn format_card(ui: Ui) -> impl IntoElement {
    card().test_id("format-card").child(
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .child(parameter(
                ui,
                "file-image",
                |s| s.output_format_title,
                |s| s.output_format_help,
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
            )),
    )
}
fn resize_card(ui: Ui) -> impl IntoElement {
    card()
        .test_id("resize-card")
        .gap(px(4.0))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(parameter(
                    ui,
                    "scaling",
                    |s| s.resize_title,
                    |s| s.resize_help,
                ))
                .child(hint(ui, |s| s.keep_original_size_hint)),
        )
        .child(
            view()
                .flex_row()
                .gap(px(8.0))
                .items_center()
                .child(label(ui, |s| s.width_label).text_color(move || rgb(palette().muted)))
                .child(
                    view()
                        .w(px(88.0))
                        .child(input(ui, "resize-width", Field::Width, |_| true)),
                )
                .child(text("×").text_color(move || rgb(palette().muted)))
                .child(label(ui, |s| s.height_label).text_color(move || rgb(palette().muted)))
                .child(
                    view()
                        .w(px(88.0))
                        .child(input(ui, "resize-height", Field::Height, |_| true)),
                ),
        )
        .child(
            text(move || {
                ui.state.with(|m| {
                    if m.options().resize_width == 0 && m.options().resize_height == 0 {
                        strings(ui).resize_hint_both_zero
                    } else if m.options().resize_width == 0 || m.options().resize_height == 0 {
                        strings(ui).resize_hint_one_side
                    } else {
                        strings(ui).resize_hint_exact
                    }
                })
            })
            .text_size(px(12.0))
            .text_color(move || rgb(palette().muted)),
        )
}
fn advanced(ui: Ui) -> impl IntoElement {
    let expanded = computed(move || ui.state.with(|m| m.advanced));
    card()
        .test_id("advanced-card")
        .gap(px(12.0))
        .child(
            nsh_base::button()
                .identified("toggle-advanced")
                .flex_row()
                .justify_between()
                .items_center()
                .on_press(move || ui.state.update(|m| m.advanced = !m.advanced))
                .child(
                    view()
                        .flex_row()
                        .gap(px(6.0))
                        .items_center()
                        .child(icon("settings", 16.0, |p| p.muted))
                        .child(label(ui, |s| s.advanced_title).font_weight(FontWeight::MEDIUM)),
                )
                .child(dynamic(move || {
                    if expanded.get() {
                        icon("chevron-up", 16.0, |p| p.muted).into_element()
                    } else {
                        icon("chevron-down", 16.0, |p| p.muted).into_element()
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
    name: &'static str,
    title: fn(&UiStrings) -> &'static str,
    help: fn(&UiStrings) -> &'static str,
    get: fn(&ghostie_core::OptimizeOptions) -> bool,
    set: fn(&mut ghostie_core::OptimizeOptions, bool),
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .child(parameter(ui, name, title, help))
        .child(switch(ui, id, title, get, set))
}
fn advanced_rows(ui: Ui) -> impl IntoElement {
    view()
        .gap(px(12.0))
        .child(view().h(px(1.0)).bg(move || rgb(palette().row_line)))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(parameter(
                    ui,
                    "shield-check",
                    |s| s.strip_title,
                    |s| s.strip_help,
                ))
                .child(
                    view()
                        .flex_row()
                        .p(px(4.0))
                        .rounded(px(8.0))
                        .bg(move || rgb(palette().track))
                        .children(StripMode::all().iter().copied().enumerate().map(
                            move |(i, mode)| {
                                small_segment(
                                    ui,
                                    &format!("strip-{i}"),
                                    move || mode.label_in(ui.state.with(|m| m.locale())).into(),
                                    move || ui.state.with(|m| m.options().strip == mode),
                                    move || ui.edit(move |o| o.strip = mode, false),
                                )
                            },
                        )),
                ),
        )
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(parameter(
                    ui,
                    "loader-circle",
                    |s| s.interlace_title,
                    |s| s.interlace_help,
                ))
                .child(
                    view()
                        .flex_row()
                        .p(px(4.0))
                        .rounded(px(8.0))
                        .bg(move || rgb(palette().track))
                        .children(
                            [(false, InterlaceMode::Off), (true, InterlaceMode::Adam7)]
                                .into_iter()
                                .map(move |(on, value)| {
                                    small_segment(
                                        ui,
                                        if on { "interlace-on" } else { "interlace-off" },
                                        move || {
                                            value.label_in(ui.state.with(|m| m.locale())).into()
                                        },
                                        move || ui.state.with(|m| m.options().interlace == value),
                                        move || ui.edit(move |o| o.interlace = value, false),
                                    )
                                }),
                        ),
                ),
        )
        .child(toggle_row(
            ui,
            "zopfli",
            "zap",
            |s| s.zopfli_title,
            |s| s.zopfli_help,
            |o| o.zopfli,
            |o, v| o.zopfli = v,
        ))
        .child(toggle_row(
            ui,
            "optimize-alpha",
            "layers",
            |s| s.alpha_title,
            |s| s.alpha_help,
            |o| o.optimize_alpha,
            |o, v| o.optimize_alpha = v,
        ))
        .child(toggle_row(
            ui,
            "preserve-time",
            "clock",
            |s| s.mtime_title,
            |s| s.mtime_help,
            |o| o.preserve_timestamps,
            |o, v| o.preserve_timestamps = v,
        ))
        .child(toggle_row(
            ui,
            "keep-original",
            "undo-2",
            |s| s.keep_bigger_title,
            |s| s.keep_bigger_help,
            |o| o.keep_original_if_bigger,
            |o, v| o.keep_original_if_bigger = v,
        ))
        .child(toggle_row(
            ui,
            "shrink-only",
            "scaling",
            |s| s.shrink_only_title,
            |s| s.shrink_only_help,
            |o| o.shrink_only,
            |o, v| o.shrink_only = v,
        ))
        .child(toggle_row(
            ui,
            "replace-existing",
            "folder-output",
            |s| s.replace_existing_title,
            |s| s.replace_existing_help,
            |o| o.replace_existing,
            |o, v| o.replace_existing = v,
        ))
        .child(
            view()
                .flex_row()
                .items_center()
                .justify_between()
                .child(parameter(
                    ui,
                    "cpu",
                    |s| s.threads_title,
                    |s| s.threads_help,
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
fn preset_actions(ui: Ui) -> impl IntoElement {
    view()
        .flex_row()
        .justify_end()
        .items_center()
        .gap(px(8.0))
        .child(
            button(
                ui,
                "reset-preset",
                |s| s.reset_preset_action,
                move || reset_active(ui),
            )
            .disabled(move || {
                ui.locked()
                    || ui.state.with(|m| {
                        Preset::reference_options_for_id(&m.config.active_preset_id)
                            .unwrap_or_default()
                            == *m.options()
                    })
            })
            .child(icon("rotate-ccw", 16.0, |p| p.text)),
        )
        .child(
            button(
                ui,
                "delete-preset",
                |s| s.delete_preset_action,
                move || {
                    let id = ui.state.with(|m| m.config.active_preset_id.clone());
                    ui.state.update(|m| {
                        m.delete_preset(&id);
                        m.widget_epoch += 1;
                    });
                    ui.persist(false);
                },
            )
            .disabled(move || ui.locked() || ui.state.with(|m| m.config.active().builtin))
            .child(icon("trash", 16.0, |p| p.danger)),
        )
}
fn general(ui: Ui) -> impl IntoElement {
    view()
        .min_h(move || px((window().height.0 - 44.0 - 36.0 - 24.0).max(280.0)))
        .justify_between()
        .child(
            card()
                .test_id("appearance-language-card")
                .gap(px(12.0))
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .items_center()
                                .child(icon("palette", 16.0, |p| p.muted))
                                .child(label(ui, |s| s.appearance_section)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .p(px(4.0))
                                .gap(px(4.0))
                                .rounded(px(8.0))
                                .bg(move || rgb(palette().track))
                                .children(
                                    [
                                        (
                                            ThemePreference::System,
                                            "theme-system",
                                            (|s: &UiStrings| s.theme_system)
                                                as fn(&UiStrings) -> &'static str,
                                        ),
                                        (
                                            ThemePreference::Light,
                                            "theme-light",
                                            (|s: &UiStrings| s.theme_light)
                                                as fn(&UiStrings) -> &'static str,
                                        ),
                                        (
                                            ThemePreference::Dark,
                                            "theme-dark",
                                            (|s: &UiStrings| s.theme_dark)
                                                as fn(&UiStrings) -> &'static str,
                                        ),
                                    ]
                                    .into_iter()
                                    .map(
                                        move |(value, id, title)| {
                                            let current = value.clone();
                                            small_segment(
                                                ui,
                                                id,
                                                move || title(strings(ui)).into(),
                                                move || {
                                                    ui.state.with(|m| m.config.theme == current)
                                                },
                                                move || {
                                                    ui.state.update(|m| {
                                                        m.config.theme = value.clone();
                                                        m.changed();
                                                    });
                                                    ui.persist(false);
                                                },
                                            )
                                        },
                                    ),
                                ),
                        ),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .justify_between()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            view()
                                .flex_row()
                                .gap(px(8.0))
                                .items_center()
                                .child(icon("languages", 16.0, |p| p.muted))
                                .child(label(ui, |s| s.language_section)),
                        )
                        .child(
                            view()
                                .flex_row()
                                .p(px(4.0))
                                .gap(px(4.0))
                                .rounded(px(8.0))
                                .bg(move || rgb(palette().track))
                                .children(
                                    [
                                        (LanguagePreference::System, "lang-system"),
                                        (LanguagePreference::ZhCn, "lang-zh"),
                                        (LanguagePreference::En, "lang-en"),
                                    ]
                                    .into_iter()
                                    .map(move |(value, id)| {
                                        small_segment(
                                            ui,
                                            id,
                                            move || {
                                                match value {
                                                    LanguagePreference::System => {
                                                        strings(ui).lang_system
                                                    }
                                                    LanguagePreference::ZhCn => "简体中文",
                                                    LanguagePreference::En => "English",
                                                }
                                                .into()
                                            },
                                            move || ui.state.with(|m| m.config.language == value),
                                            move || {
                                                ui.state.update(|m| {
                                                    m.config.language = value;
                                                    m.changed();
                                                });
                                                ui.persist(false);
                                            },
                                        )
                                    }),
                                ),
                        ),
                ),
        )
        .child(view().py(px(8.0)).child(hint(ui, |s| s.about_footer)))
}
