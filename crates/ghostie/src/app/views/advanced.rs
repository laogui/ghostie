//! Collapsible "Advanced Options" group inside the Settings sheet.

use ghostie_core::{InterlaceMode, OptimizeOptions, StripMode, ThreadSetting};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::Button;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{h_flex, v_flex, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, SharedString, Window};

use crate::i18n::tr;

use crate::app::theme::Palette;
use crate::app::views::{card, icon_parameter_label, MenuPick};
use crate::app::{GhostApp, PopMenu};

impl GhostApp {
    pub(super) fn advanced_card(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let expanded = self.advanced_expanded;
        let chevron = if expanded {
            IconName::ChevronUp
        } else {
            IconName::ChevronDown
        };
        v_flex()
            .gap(px(12.))
            .child(
                card(palette).child(
                    v_flex()
                        .gap(px(12.))
                        .child(
                            h_flex()
                                .id("toggle-advanced")
                                .justify_between()
                                .items_center()
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.advanced_expanded = !this.advanced_expanded;
                                    cx.notify();
                                }))
                                .child(
                                    h_flex()
                                        .gap(px(6.))
                                        .items_center()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child(
                                            Icon::new(IconName::Settings2)
                                                .small()
                                                .text_color(rgb(palette.muted)),
                                        )
                                        .child(strings.advanced_title),
                                )
                                .child(Icon::new(chevron).small().text_color(rgb(palette.muted))),
                        )
                        .when(expanded, |el| {
                            el.child(div().h(px(1.)).w_full().bg(rgb(palette.row_line)))
                                .child(self.labeled_row(
                                    palette,
                                    AssetIcon::ShieldCheck,
                                    strings.strip_title,
                                    "info-strip",
                                    strings.strip_help,
                                    self.strip_switch(cx, palette, options),
                                ))
                                .child(self.labeled_row(
                                    palette,
                                    AssetIcon::Loader,
                                    strings.interlace_title,
                                    "info-interlace",
                                    strings.interlace_help,
                                    self.interlace_switch(cx, palette, options),
                                ))
                                .child(self.toggle_row(
                                    "zopfli",
                                    AssetIcon::Zap,
                                    true,
                                    options.zopfli,
                                    palette,
                                    cx,
                                    |opts, on| opts.zopfli = on,
                                ))
                                .child(self.toggle_row(
                                    "alpha",
                                    AssetIcon::Layers,
                                    false,
                                    options.optimize_alpha,
                                    palette,
                                    cx,
                                    |opts, on| opts.optimize_alpha = on,
                                ))
                                .child(self.toggle_row(
                                    "mtime",
                                    AssetIcon::Clock,
                                    false,
                                    options.preserve_timestamps,
                                    palette,
                                    cx,
                                    |opts, on| opts.preserve_timestamps = on,
                                ))
                                .child(self.toggle_row(
                                    "keep",
                                    AssetIcon::Undo2,
                                    false,
                                    options.keep_original_if_bigger,
                                    palette,
                                    cx,
                                    |opts, on| opts.keep_original_if_bigger = on,
                                ))
                                .child(self.toggle_row(
                                    "shrink",
                                    AssetIcon::Scaling,
                                    false,
                                    options.shrink_only,
                                    palette,
                                    cx,
                                    |opts, on| opts.shrink_only = on,
                                ))
                                .child(self.toggle_row(
                                    "replace",
                                    AssetIcon::FolderOutput,
                                    false,
                                    options.replace_existing,
                                    palette,
                                    cx,
                                    |opts, on| opts.replace_existing = on,
                                ))
                                .child(self.threads_row(cx, palette, options))
                        }),
                ),
            )
            .when(expanded, |el| {
                el.child(self.appearance_and_language_card(window, cx, palette))
            })
    }

    pub(super) fn strip_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(8.))
            .p(px(2.))
            .children(
                StripMode::all()
                    .iter()
                    .copied()
                    .enumerate()
                    .map(|(index, mode)| {
                        let on = options.strip == mode;
                        div()
                            .id(SharedString::from(format!("strip-{index}")))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(rgb(if on { palette.accent } else { palette.track }))
                            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
                            .child(mode.label_in(locale))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_options(cx, |opts| opts.strip = mode);
                            }))
                    }),
            )
    }

    pub(super) fn interlace_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(8.))
            .p(px(2.))
            .children(
                [InterlaceMode::Off, InterlaceMode::Adam7]
                    .into_iter()
                    .enumerate()
                    .map(|(index, mode)| {
                        let on = options.interlace == mode;
                        div()
                            .id(SharedString::from(format!("interlace-{index}")))
                            .px(px(8.))
                            .py(px(3.))
                            .rounded(px(6.))
                            .text_xs()
                            .cursor_pointer()
                            .bg(rgb(if on { palette.accent } else { palette.track }))
                            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
                            .child(mode.label_in(locale))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.update_options(cx, |opts| opts.interlace = mode);
                            }))
                    }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn toggle_row(
        &self,
        id: &'static str,
        icon: AssetIcon,
        zopfli: bool,
        checked: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
        set: impl Fn(&mut OptimizeOptions, bool) + 'static,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let (title, hint) = if zopfli {
            (strings.zopfli_title, Some(strings.zopfli_slow_badge))
        } else if id == "alpha" {
            (strings.alpha_title, None)
        } else if id == "mtime" {
            (strings.mtime_title, None)
        } else if id == "shrink" {
            (strings.shrink_only_title, None)
        } else if id == "replace" {
            (strings.replace_existing_title, None)
        } else {
            (strings.keep_bigger_title, None)
        };
        let (help_id, help) = match id {
            "zopfli" => ("info-zopfli", strings.zopfli_help),
            "alpha" => ("info-alpha", strings.alpha_help),
            "mtime" => ("info-mtime", strings.mtime_help),
            "shrink" => ("info-shrink", strings.shrink_only_help),
            "replace" => ("info-replace", strings.replace_existing_help),
            _ => ("info-keep", strings.keep_bigger_help),
        };
        h_flex()
            .justify_between()
            .items_center()
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_center()
                    .child(
                        div()
                            .text_sm()
                            .child(icon_parameter_label(palette, icon, help_id, title, help)),
                    )
                    .when_some(hint, |el, hint| {
                        el.child(
                            div()
                                .px(px(6.))
                                .py(px(1.))
                                .rounded_full()
                                .text_xs()
                                .bg(rgb(0xFDE8D8))
                                .text_color(rgb(palette.warn))
                                .child(hint),
                        )
                    }),
            )
            .child(
                Switch::new(id)
                    .checked(checked)
                    .small()
                    .color(rgb(palette.accent))
                    .accessibility_label(title)
                    .on_change(cx.listener(move |this, value: &bool, _, cx| {
                        let on = *value;
                        this.update_options(cx, |opts| set(opts, on));
                    })),
            )
    }

    pub(super) fn threads_row(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let open = matches!(self.menu, Some(PopMenu::Threads));
        let choices = thread_choices();
        h_flex()
            .justify_between()
            .items_center()
            .child(div().text_sm().child(icon_parameter_label(
                palette,
                AssetIcon::Cpu,
                "info-threads",
                strings.threads_title,
                strings.threads_help,
            )))
            .child(
                div()
                    .relative()
                    .child(
                        Button::new("threads-menu")
                            .small()
                            .label(options.threads.label_in(locale))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.menu = match this.menu {
                                    Some(PopMenu::Threads) => None,
                                    _ => Some(PopMenu::Threads),
                                };
                                cx.notify();
                            })),
                    )
                    .when(open, |el| {
                        let current = options.threads;
                        el.child(
                            self.option_menu(
                                cx,
                                palette,
                                choices
                                    .into_iter()
                                    .map(|choice| {
                                        let on = choice == current;
                                        (choice.label_in(locale), on, MenuPick::Threads(choice))
                                    })
                                    .collect(),
                            ),
                        )
                    }),
            )
    }
}

pub(super) fn thread_choices() -> Vec<ThreadSetting> {
    let mut choices = vec![ThreadSetting::Auto];
    for n in [1usize, 2, 4, 8, 12, 16] {
        choices.push(ThreadSetting::Fixed(n));
    }
    choices
}
