//! Rendering. Each submodule adds `impl GhostApp` blocks for one area of the window.

mod advanced;
mod file_list;
mod footer;
mod header;
mod presets;
mod quick_bar;
mod settings;

use ghostie_core::{OutputFormat, ThreadSetting};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{h_flex, ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{deferred, div, px, relative, rgb, ExternalPaths, SharedString, Window};

use crate::app::theme::Palette;
use crate::app::{CloseSheet, GhostApp, PasteClipboard, PopMenu, StartOrPrimary};

impl Render for GhostApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_system_theme(window, cx);
        let palette = Palette::new(cx.theme().mode.is_dark());
        let options = self.options();
        let banner = self.banner.clone();
        let header = self.header(window, cx, &palette);
        let files = if self.files.is_empty() {
            self.drop_zone(window, cx, &palette).into_any_element()
        } else {
            self.file_list(window, cx, &palette).into_any_element()
        };
        let show_controls = !self.running && (!self.all_finished() || self.files.is_empty());
        let mode_bar = show_controls.then(|| self.mode_selector(window, cx, &palette));
        let quick_bar = show_controls.then(|| self.quick_save_bar(window, cx, &palette, &options));
        let footer = self.footer(window, cx, &palette);
        let settings_sheet = self
            .settings_open
            .then(|| self.settings_sheet(window, cx, &palette, &options));
        let overwrite_modal = self
            .confirm_overwrite_open
            .then(|| self.overwrite_confirm_modal(window, cx, &palette));

        div()
            .id("ghostie-root")
            .key_context("ghostie")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &PasteClipboard, window, cx| {
                this.paste_clipboard(window, cx);
            }))
            .on_action(cx.listener(|this, _: &StartOrPrimary, _, cx| {
                this.on_primary(cx);
            }))
            .on_action(cx.listener(|this, _: &CloseSheet, _, cx| {
                if this.confirm_overwrite_open {
                    this.confirm_overwrite_open = false;
                } else if this.menu.is_some() {
                    this.menu = None;
                } else if this.settings_open {
                    this.settings_open = false;
                }
                cx.notify();
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.add_dropped(paths, cx);
            }))
            .relative()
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
                    .id("main-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .px(px(16.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(files)
                    .when_some(mode_bar, |el, bar| el.child(bar))
                    .when_some(quick_bar, |el, bar| el.child(bar)),
            )
            .child(footer)
            .when_some(settings_sheet, |el, sheet| {
                el.child(deferred(sheet).with_priority(20))
            })
            .when_some(overwrite_modal, |el, modal| {
                el.child(deferred(modal).with_priority(30))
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
                        .children(items.into_iter().enumerate().map(
                            |(index, (label, on, pick))| {
                                div()
                                    .id(SharedString::from(format!("menu-item-{index}")))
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
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.menu = None;
                                        match pick {
                                            MenuPick::Format(format) => {
                                                this.update_options(cx, |opts| {
                                                    opts.output_format = format
                                                });
                                                // The quality slider edits the new format's value.
                                                this.sync_widgets(window, cx);
                                            }
                                            MenuPick::Threads(threads) => {
                                                this.update_options(cx, |opts| {
                                                    opts.threads = threads
                                                });
                                            }
                                        }
                                    }))
                            },
                        )),
                )
                .with_priority(35),
            )
    }

    pub(super) fn labeled_row(
        &self,
        palette: &Palette,
        icon: AssetIcon,
        label: &'static str,
        help_id: &'static str,
        help: &'static str,
        control: impl IntoElement,
    ) -> impl IntoElement {
        h_flex()
            .justify_between()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .text_sm()
                    .child(icon_parameter_label(palette, icon, help_id, label, help)),
            )
            .child(control)
    }
}

pub(super) enum MenuPick {
    Format(OutputFormat),
    Threads(ThreadSetting),
}

pub(super) fn parameter_help(id: &'static str, help: &'static str) -> impl IntoElement {
    let mut btn = Button::new(id)
        .ghost()
        .xsmall()
        .icon(AssetIcon::CircleQuestionMark);
    btn.interactivity().tooltip(move |window, cx| {
        Tooltip::element(move |_, _| {
            div()
                .w(px(272.))
                .whitespace_normal()
                .line_height(relative(1.45))
                .child(help)
        })
        .w(px(292.))
        .py(px(6.))
        .px(px(10.))
        .build(window, cx)
    });
    btn
}

pub(super) fn icon_parameter_label(
    palette: &Palette,
    icon: AssetIcon,
    id: &'static str,
    label: &'static str,
    help: &'static str,
) -> impl IntoElement {
    h_flex()
        .gap(px(6.))
        .items_center()
        .child(Icon::new(icon).small().text_color(rgb(palette.muted)))
        .child(label)
        .child(parameter_help(id, help))
}

pub(super) fn card(palette: &Palette) -> gpui_kit::Div {
    div()
        .px(px(12.))
        .py(px(10.))
        .bg(rgb(palette.card))
        .border_1()
        .border_color(rgb(palette.border))
        .rounded(px(12.))
}
