//! Single-line save location summary on the main window.

use ghostie_core::OptimizeOptions;
use gpui_kit::component::{h_flex, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, MouseButton, Window};

use crate::i18n::{save_summary_line, tr};

use crate::app::theme::Palette;
use crate::app::views::card;
use crate::app::GhostApp;

impl GhostApp {
    pub(super) fn quick_save_bar(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let (summary, overwrites) = save_summary_line(locale, options);
        card(palette)
            .id("quick-save-bar")
            .px(px(12.))
            .py(px(10.))
            .cursor_pointer()
            .hover(|style| style.border_color(rgb(palette.accent)))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.settings_open = true;
                    this.menu = None;
                    cx.notify();
                }),
            )
            .child(
                h_flex()
                    .justify_between()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .gap(px(6.))
                            .items_center()
                            .text_sm()
                            .child(
                                Icon::new(if overwrites {
                                    IconName::TriangleAlert
                                } else {
                                    IconName::Folder
                                })
                                .small()
                                .text_color(rgb(if overwrites {
                                    palette.warn
                                } else {
                                    palette.muted
                                })),
                            )
                            .child(
                                div()
                                    .text_color(rgb(palette.muted))
                                    .child(strings.save_summary_prefix),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .truncate()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .text_color(rgb(if overwrites {
                                        palette.warn
                                    } else {
                                        palette.text
                                    }))
                                    .child(summary),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap(px(2.))
                            .items_center()
                            .text_xs()
                            .text_color(rgb(palette.accent))
                            .child(strings.change_save_settings)
                            .child(Icon::new(IconName::ChevronRight).xsmall()),
                    ),
            )
    }
}
