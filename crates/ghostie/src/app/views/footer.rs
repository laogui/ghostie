//! Bottom action bar with a prominent primary CTA button and compact icon-only secondary tools.

use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, Disableable as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, MouseButton, Window};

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
        let running = self.running;
        let finished = self.all_finished();
        let has_done = self
            .files
            .iter()
            .any(|f| matches!(f.status, crate::app::RowStatus::Done { .. }));
        let primary_text = self.primary_button_text();
        let primary_disabled = empty && !running;
        let primary_icon = if running {
            AssetIcon::Square
        } else if finished {
            AssetIcon::FolderOpen
        } else {
            AssetIcon::Play
        };
        let (btn_bg, btn_hover, btn_fg) = if primary_disabled {
            (
                palette.primary_disabled_bg,
                palette.primary_disabled_bg,
                palette.primary_disabled_text,
            )
        } else if running {
            (palette.track, palette.border, palette.text)
        } else {
            (palette.accent, palette.accent_hover, 0xFFFFFF)
        };

        h_flex()
            .px(px(16.))
            .h(px(64.))
            .justify_between()
            .items_center()
            .gap(px(12.))
            .border_t_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.card))
            .child(
                h_flex()
                    .flex_1()
                    .min_w(px(0.))
                    .gap(px(8.))
                    .items_center()
                    .child(
                        div()
                            .truncate()
                            .text_sm()
                            .text_color(rgb(palette.muted))
                            .child(text),
                    )
                    .when_some(pct, |el, pct| {
                        el.child(
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .text_xs()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .bg(rgb(palette.accent_soft))
                                .text_color(rgb(palette.accent))
                                .child(pct),
                        )
                    }),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .when(has_done && !finished, |el| {
                        el.child(
                            Button::new("reveal")
                                .ghost()
                                .small()
                                .icon(AssetIcon::FolderOpen)
                                .tooltip(reveal_label(self.locale))
                                .on_click(cx.listener(|this, _, _, _| this.reveal())),
                        )
                    })
                    .when(finished, |el| {
                        el.child(
                            Button::new("recompress")
                                .ghost()
                                .small()
                                .icon(IconName::RotateCw)
                                .tooltip(strings.recompress)
                                .on_click(cx.listener(|this, _, _, cx| this.rerun_all(cx))),
                        )
                    })
                    .when(!empty, |el| {
                        el.child(
                            Button::new("clear")
                                .ghost()
                                .small()
                                .icon(AssetIcon::Trash)
                                .tooltip(strings.clear)
                                .disabled(running)
                                .on_click(cx.listener(|this, _, _, cx| this.clear_files(cx))),
                        )
                    })
                    .child(
                        h_flex()
                            .id("primary-go")
                            .min_w(px(184.))
                            .h(px(40.))
                            .px(px(18.))
                            .rounded(px(10.))
                            .justify_center()
                            .items_center()
                            .gap(px(8.))
                            .bg(rgb(btn_bg))
                            .text_color(rgb(btn_fg))
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .when(!primary_disabled, |el| {
                                el.cursor_pointer()
                                    .hover(move |style| style.bg(rgb(btn_hover)))
                                    .on_mouse_up(
                                        MouseButton::Left,
                                        cx.listener(|this, _, _, cx| this.on_primary(cx)),
                                    )
                            })
                            .child(
                                Icon::new(primary_icon)
                                    .small()
                                    .text_color(rgb(btn_fg)),
                            )
                            .child(primary_text),
                    ),
            )
    }
}
