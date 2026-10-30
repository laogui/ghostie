//! Bottom bar with overall progress and actions.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, Disableable as _, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, Window};

use crate::i18n::{reveal_label, tr};

use crate::app::theme::Palette;
use crate::app::GhostApp;

impl GhostApp {
    pub(super) fn footer(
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
