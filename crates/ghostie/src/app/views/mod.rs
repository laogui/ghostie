//! Rendering. Each submodule adds `impl GhostApp` blocks for one area of the window.

mod advanced;
mod file_list;
mod footer;
mod header;
mod presets;
mod settings;

use ghostie_core::{OutputFormat, ThreadSetting};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{deferred, div, px, rgb, ExternalPaths, MouseButton, Window};

use crate::app::theme::Palette;
use crate::app::{GhostApp, PasteClipboard, PopMenu};

impl Render for GhostApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_system_theme(window, cx);
        self.kick_autostart(cx);
        let palette = Palette::new(cx.theme().mode.is_dark());
        let options = self.options();
        let banner = self.banner.clone();
        let header = self.header(window, cx, &palette);
        let files = if self.files.is_empty() {
            self.drop_zone(window, cx, &palette).into_any_element()
        } else {
            self.file_list(window, cx, &palette).into_any_element()
        };
        let presets = self.preset_bar(window, cx, &palette);
        let settings = self.settings(window, cx, &palette, &options);
        let footer = self.footer(window, cx, &palette);
        let theme = self
            .theme_open
            .then(|| self.theme_popover(window, cx, &palette));

        div()
            .id("ghostie-root")
            .key_context("ghostie")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PasteClipboard, window, cx| {
                this.paste_clipboard(window, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_dropped(paths, cx);
            }))
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.bg))
            .text_color(rgb(palette.text))
            .child(header)
            .when_some(banner, |el, text| {
                el.child(
                    div()
                        .px(px(18.))
                        .text_sm()
                        .text_color(rgb(palette.warn))
                        .child(text),
                )
            })
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(16.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(files)
                    .child(presets)
                    .child(settings),
            )
            .child(footer)
            .when_some(theme, |el, theme| {
                el.child(deferred(theme).with_priority(20))
            })
    }
}

// Shared building blocks used by several views.
impl GhostApp {
    pub(super) fn option_menu(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        items: Vec<(String, bool, MenuPick)>,
    ) -> impl IntoElement {
        div()
            .absolute()
            .when(matches!(self.menu, Some(PopMenu::Threads)), |el| {
                el.bottom(px(30.))
            })
            .when(!matches!(self.menu, Some(PopMenu::Threads)), |el| {
                el.top(px(34.))
            })
            .right(px(0.))
            .child(
                deferred(
                    div()
                        .occlude()
                        .min_w(px(140.))
                        .p(px(4.))
                        .bg(rgb(palette.card))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .rounded(px(10.))
                        .shadow_md()
                        .flex()
                        .flex_col()
                        .children(items.into_iter().map(|(label, on, pick)| {
                            div()
                                .px(px(8.))
                                .py(px(5.))
                                .rounded(px(6.))
                                .text_sm()
                                .cursor_pointer()
                                .bg(rgb(if on {
                                    palette.accent_soft
                                } else {
                                    palette.card
                                }))
                                .hover(|style| style.bg(rgb(palette.accent_soft)))
                                .child(label)
                                .on_mouse_up(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.menu = None;
                                        match pick {
                                            MenuPick::Format(format) => {
                                                this.update_options(cx, |opts| {
                                                    opts.output_format = format
                                                });
                                            }
                                            MenuPick::Threads(threads) => {
                                                this.update_options(cx, |opts| {
                                                    opts.threads = threads
                                                });
                                            }
                                        }
                                    }),
                                )
                        })),
                )
                .with_priority(10),
            )
    }

    pub(super) fn labeled_row(
        &self,
        palette: &Palette,
        label: &'static str,
        help_id: &'static str,
        help: &'static str,
        control: impl IntoElement,
    ) -> impl IntoElement {
        let _ = palette;
        h_flex()
            .justify_between()
            .items_center()
            .child(div().text_sm().child(parameter_label(help_id, label, help)))
            .child(control)
    }
}

pub(super) enum MenuPick {
    Format(OutputFormat),
    Threads(ThreadSetting),
}

pub(super) fn parameter_help(id: &'static str, help: &'static str) -> impl IntoElement {
    Button::new(id).ghost().xsmall().label("?").tooltip(help)
}

pub(super) fn parameter_label(
    id: &'static str,
    label: &'static str,
    help: &'static str,
) -> impl IntoElement {
    h_flex()
        .gap(px(4.))
        .items_center()
        .child(label)
        .child(parameter_help(id, help))
}

pub(super) fn card(palette: &Palette) -> gpui_kit::Div {
    div()
        .p(px(14.))
        .bg(rgb(palette.card))
        .border_1()
        .border_color(rgb(palette.border))
        .rounded(px(14.))
}
