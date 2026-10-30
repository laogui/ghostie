//! Preset tab bar.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{h_flex, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, MouseButton, SharedString, Window};

use crate::i18n::tr;

use crate::app::theme::Palette;
use crate::app::GhostApp;

impl GhostApp {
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
}
