//! Three-mode selector on the main window and full preset bar inside Settings.

use ghostie_core::{Preset, DEFAULT_PRESET_ID};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, SharedString, Window};

use gpui_kit::TestSupportExt as _;

use crate::i18n::tr;

use crate::app::theme::Palette;
use crate::app::views::card;
use crate::app::GhostApp;

const BUILTIN_MODE_IDS: [&str; 3] = [DEFAULT_PRESET_ID, "extreme", "web"];

impl GhostApp {
    /// Main-window 3-mode selector: Balanced / Smallest / For Web, plus subtitle & Modified badge.
    pub(super) fn mode_selector(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let active_preset = self.config.active();
        let active_id = active_preset.id.clone();
        let modified = self.active_mode_is_modified();
        let is_custom_preset = !BUILTIN_MODE_IDS.contains(&active_id.as_str());

        let subtitle = match active_id.as_str() {
            DEFAULT_PRESET_ID => strings.mode_balanced_desc,
            "extreme" => strings.mode_smallest_desc,
            "web" => strings.mode_web_desc,
            _ => strings.mode_custom_desc,
        };

        card(palette).p(px(12.)).child(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .text_color(rgb(palette.muted))
                                .child(strings.mode_label),
                        )
                        .child(
                            h_flex()
                                .flex_1()
                                .bg(rgb(palette.track))
                                .rounded(px(10.))
                                .p(px(3.))
                                .gap(px(4.))
                                .children(BUILTIN_MODE_IDS.into_iter().filter_map(|mode_id| {
                                    let preset =
                                        self.config.presets.iter().find(|p| p.id == mode_id)?;
                                    let on = active_id == mode_id;
                                    let label = preset.display_name(locale).to_string();
                                    let id_string = mode_id.to_string();
                                    Some(
                                        h_flex()
                                            .id(SharedString::from(format!("mode-{mode_id}")))
                                            .flex_1()
                                            .px(px(10.))
                                            .py(px(6.))
                                            .rounded(px(8.))
                                            .justify_center()
                                            .items_center()
                                            .cursor_pointer()
                                            .bg(rgb(if on { palette.card } else { palette.track }))
                                            .border_1()
                                            .border_color(rgb(if on {
                                                palette.border
                                            } else {
                                                palette.track
                                            }))
                                            .text_sm()
                                            .font_weight(if on {
                                                gpui_kit::FontWeight::MEDIUM
                                            } else {
                                                gpui_kit::FontWeight::NORMAL
                                            })
                                            .text_color(rgb(if on {
                                                palette.accent
                                            } else {
                                                palette.text
                                            }))
                                            .child(label)
                                            .on_click(cx.listener(move |this, _, window, cx| {
                                                this.select_preset_by_id(&id_string, window, cx);
                                            })),
                                    )
                                }))
                                .when(is_custom_preset, |el| {
                                    let custom_name =
                                        active_preset.display_name(locale).to_string();
                                    el.child(
                                        h_flex()
                                            .px(px(10.))
                                            .py(px(6.))
                                            .rounded(px(8.))
                                            .items_center()
                                            .bg(rgb(palette.card))
                                            .border_1()
                                            .border_color(rgb(palette.border))
                                            .text_sm()
                                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                                            .text_color(rgb(palette.accent))
                                            .child(custom_name),
                                    )
                                }),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(subtitle),
                        )
                        .when(modified, |el| {
                            el.child(
                                h_flex()
                                    .gap(px(4.))
                                    .items_center()
                                    .child(
                                        h_flex()
                                            .gap(px(3.))
                                            .items_center()
                                            .px(px(6.))
                                            .py(px(2.))
                                            .rounded_full()
                                            .bg(rgb(palette.accent_soft))
                                            .text_xs()
                                            .text_color(rgb(palette.accent))
                                            .child(Icon::new(AssetIcon::Pencil).xsmall())
                                            .child(strings.mode_customized_badge),
                                    )
                                    .child(
                                        Button::new("reset-active-mode")
                                            .ghost()
                                            .xsmall()
                                            .icon(AssetIcon::RotateCcw)
                                            .tooltip(strings.mode_reset_tooltip)
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.reset_active_mode(window, cx);
                                            })),
                                    ),
                            )
                        }),
                ),
        )
    }

    /// Full preset tab bar shown inside the Settings sheet, with `Pencil` title-edit button on active tab.
    pub(super) fn preset_bar(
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
        v_flex()
            .flex_shrink_0()
            .gap(px(6.))
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                    .child(strings.presets_title),
            )
            .child(
                h_flex()
                    .items_center()
                    .flex_wrap()
                    .gap(px(12.))
                    .child(
                        h_flex()
                            .id("preset-tabs")
                            .test_support()
                            .max_w_full()
                            .bg(rgb(palette.track))
                            .rounded(px(10.))
                            .p(px(3.))
                            .gap(px(2.))
                            .flex_wrap()
                            .children(self.config.presets.iter().enumerate().map(
                                |(index, preset)| {
                                    let on = index == active;
                                    let id = preset.id.clone();
                                    let name = preset.display_name(locale).to_string();
                                    let editing = renaming.as_deref() == Some(preset.id.as_str());
                                    let show_edit_btn = on && !editing;
                                    h_flex()
                                        .max_w_full()
                                        .min_w(px(0.))
                                        .gap(px(2.))
                                        .px(px(6.))
                                        .py(px(2.))
                                        .rounded(px(8.))
                                        .items_center()
                                        .bg(rgb(if on { palette.card } else { palette.track }))
                                        .border_1()
                                        .border_color(rgb(if on {
                                            palette.border
                                        } else {
                                            palette.track
                                        }))
                                        .child(
                                            h_flex()
                                                .id(SharedString::from(format!("preset-tab-{id}")))
                                                .test_support()
                                                .items_center()
                                                .px(px(4.))
                                                .py(px(2.))
                                                .cursor_pointer()
                                                .text_sm()
                                                .text_color(rgb(if on {
                                                    palette.accent
                                                } else {
                                                    palette.text
                                                }))
                                                .font_weight(if on {
                                                    gpui_kit::FontWeight::MEDIUM
                                                } else {
                                                    gpui_kit::FontWeight::NORMAL
                                                })
                                                .min_w(px(0.))
                                                .when(!editing, |el| {
                                                    el.child(div().truncate().child(name.clone()))
                                                })
                                                .when(editing, |el| {
                                                    el.w(px(96.)).child(self.input_field(
                                                        &self.rename_input,
                                                        Input::new(&self.rename_input),
                                                        cx,
                                                    ))
                                                })
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        if this.renaming_id.is_none() {
                                                            this.select_preset(index, window, cx);
                                                        }
                                                    },
                                                )),
                                        )
                                        .when(show_edit_btn, |el| {
                                            let id_btn = id.clone();
                                            el.child(
                                                Button::new(SharedString::from(format!(
                                                    "edit-{id}"
                                                )))
                                                .ghost()
                                                .xsmall()
                                                .icon(AssetIcon::Pencil)
                                                .tooltip(strings.edit_preset_tooltip)
                                                .on_click(cx.listener(
                                                    move |this, _, window, cx| {
                                                        this.begin_rename(
                                                            id_btn.clone(),
                                                            window,
                                                            cx,
                                                        );
                                                    },
                                                )),
                                            )
                                        })
                                },
                            )),
                    )
                    .child(
                        Button::new("add-preset")
                            .small()
                            .h(px(32.))
                            .flex_shrink_0()
                            .label(strings.new_preset_action)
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

    /// Standalone Reset & Delete mode buttons placed at the bottom of the Settings sheet.
    pub(super) fn preset_actions_row(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        _palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let active = self.config.active();
        let id_reset = active.id.clone();
        let id_del = active.id.clone();
        let builtin = active.builtin;
        let can_reset =
            Preset::reference_options_for_id(&active.id).unwrap_or_default() != active.options;

        h_flex()
            .justify_end()
            .items_center()
            .gap(px(8.))
            .child(
                Button::new("reset-preset")
                    .small()
                    .icon(AssetIcon::RotateCcw)
                    .label(strings.reset_preset_action)
                    .disabled(!can_reset)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.reset_preset_by_id(&id_reset, window, cx);
                    })),
            )
            .child(
                Button::new("delete-preset")
                    .small()
                    .danger()
                    .icon(AssetIcon::Trash)
                    .label(strings.delete_preset_action)
                    .disabled(builtin)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.delete_preset(&id_del, window, cx);
                    })),
            )
    }
}
