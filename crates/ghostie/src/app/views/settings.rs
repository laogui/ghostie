//! Parameter cards: compression level, save location, format, resize.

use ghostie_core::{example_names, OptimizeOptions, OutputFormat, SaveMode};
use gpui_kit::component::button::Button;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{h_flex, v_flex, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, relative, rgb, Entity, MouseButton, Window};

use crate::i18n::tr;

use crate::app::theme::Palette;
use crate::app::views::{card, parameter_help, parameter_label, MenuPick};
use crate::app::{GhostApp, PopMenu};

impl GhostApp {
    pub(super) fn settings(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(860.);
        let left = self.left_column(window, cx, palette, options);
        let right = self.right_column(window, cx, palette, options);
        if narrow {
            v_flex()
                .gap(px(12.))
                .child(left)
                .child(right)
                .into_any_element()
        } else {
            h_flex()
                .gap(px(12.))
                .items_start()
                .child(div().flex_1().min_w(px(0.)).child(left))
                .child(div().w(relative(0.5)).child(right))
                .into_any_element()
        }
    }

    pub(super) fn left_column(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let (sub_example, suffix_example) = example_names(options);
        v_flex()
            .gap(px(12.))
            .child(self.level_card(cx, palette, options))
            .child(self.save_card(window, cx, palette, options, &sub_example, &suffix_example))
    }

    pub(super) fn level_card(
        &self,
        _cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(
                                    div()
                                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                                        .child(strings.compression_level_title),
                                )
                                .child(parameter_help(
                                    "info-level",
                                    strings.compression_level_help,
                                )),
                        )
                        .child(
                            div()
                                .text_lg()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.accent))
                                .child(options.compression_level.to_string()),
                        ),
                )
                .child(Slider::new(&self.slider))
                .child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(palette.muted))
                        .child(strings.level_fast)
                        .child(strings.level_smallest),
                ),
        )
    }

    pub(super) fn save_card(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
        sub_example: &str,
        suffix_example: &str,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let custom = options.save_mode == SaveMode::Custom;
        let has_subfolder = options.add_subfolder
            && ghostie_core::safe_subfolder(&options.subfolder_name).is_some();
        let has_suffix =
            options.add_suffix && !ghostie_core::safe_suffix(&options.suffix).is_empty();
        let saves_new = custom || has_subfolder || has_suffix;
        card(palette).child(
            v_flex()
                .gap(px(10.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                            parameter_label(
                                "info-save",
                                strings.save_into_title,
                                strings.save_into_help,
                            ),
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if saves_new {
                                    palette.muted
                                } else {
                                    palette.warn
                                }))
                                .child(if saves_new {
                                    strings.saves_new_file
                                } else {
                                    strings.overwrites_original
                                }),
                        ),
                )
                .child(self.save_mode_switch(cx, palette, options))
                .when(custom, |el| {
                    el.child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .child(div().flex_1().child(Input::new(&self.directory_input)))
                            .child(
                                Button::new("pick-dir")
                                    .small()
                                    .label(strings.browse_dir)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| {
                                            this.pick_dir(window, cx)
                                        }),
                                    ),
                            ),
                    )
                })
                .child(self.check_row(
                    "subfolder",
                    strings.add_subfolder,
                    sub_example,
                    options.add_subfolder,
                    &self.subfolder_input,
                    cx,
                    palette,
                    |opts, on| opts.add_subfolder = on,
                ))
                .child(self.check_row(
                    "suffix",
                    strings.add_suffix,
                    suffix_example,
                    options.add_suffix,
                    &self.suffix_input,
                    cx,
                    palette,
                    |opts, on| opts.add_suffix = on,
                )),
        )
    }

    pub(super) fn save_mode_switch(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let custom = options.save_mode == SaveMode::Custom;
        h_flex()
            .bg(rgb(palette.track))
            .rounded(px(10.))
            .p(px(3.))
            .gap(px(4.))
            .child(self.mode_chip(
                "save-original",
                strings.save_original_mode,
                !custom,
                palette,
                cx,
                false,
            ))
            .child(self.mode_chip(
                "save-custom",
                strings.save_custom_mode,
                custom,
                palette,
                cx,
                true,
            ))
    }

    pub(super) fn mode_chip(
        &self,
        id: &'static str,
        label: &'static str,
        on: bool,
        palette: &Palette,
        cx: &mut Context<Self>,
        custom: bool,
    ) -> impl IntoElement {
        div()
            .id(id)
            .flex_1()
            .px(px(10.))
            .py(px(6.))
            .rounded(px(8.))
            .text_center()
            .text_sm()
            .cursor_pointer()
            .bg(rgb(if on { palette.accent } else { palette.track }))
            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.update_options(cx, |opts| {
                        opts.save_mode = if custom {
                            SaveMode::Custom
                        } else {
                            SaveMode::Original
                        };
                    });
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn check_row(
        &self,
        id: &'static str,
        label: &'static str,
        example: &str,
        checked: bool,
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
        palette: &Palette,
        set: impl Fn(&mut OptimizeOptions, bool) + 'static,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let example = example.to_string();
        let (help_id, help) = if id == "subfolder" {
            ("info-subfolder", strings.subfolder_help)
        } else {
            ("info-suffix", strings.suffix_help)
        };
        h_flex()
            .items_center()
            .gap(px(8.))
            .child(
                Checkbox::new(id)
                    .label(label)
                    .checked(checked)
                    .on_change(cx.listener(move |this, value: &bool, _, cx| {
                        let on = *value;
                        this.update_options(cx, |opts| set(opts, on));
                    })),
            )
            .child(parameter_help(help_id, help))
            .child(
                div()
                    .flex_1()
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(example),
            )
            .child(div().w(px(120.)).child(Input::new(input)))
    }

    pub(super) fn right_column(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        v_flex()
            .gap(px(12.))
            .child(self.format_card(cx, palette, options))
            .child(self.resize_card(palette, options))
            .child(self.advanced_card(cx, palette, options))
    }

    pub(super) fn format_card(
        &self,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let open = matches!(self.menu, Some(PopMenu::Format));
        card(palette).child(
            h_flex()
                .justify_between()
                .items_center()
                .child(
                    h_flex()
                        .gap(px(6.))
                        .child(
                            div()
                                .font_weight(gpui_kit::FontWeight::MEDIUM)
                                .child(strings.output_format_title),
                        )
                        .child(parameter_help("info-format", strings.output_format_help)),
                )
                .child(
                    div()
                        .relative()
                        .child(
                            Button::new("format-menu")
                                .small()
                                .label(options.output_format.label_in(locale).to_string())
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.menu = match this.menu {
                                        Some(PopMenu::Format) => None,
                                        _ => Some(PopMenu::Format),
                                    };
                                    cx.notify();
                                })),
                        )
                        .when(open, |el| {
                            el.child(
                                self.option_menu(
                                    cx,
                                    palette,
                                    OutputFormat::all()
                                        .iter()
                                        .copied()
                                        .map(|format| {
                                            (
                                                format.label_in(locale).to_string(),
                                                format == options.output_format,
                                                MenuPick::Format(format),
                                            )
                                        })
                                        .collect(),
                                ),
                            )
                        }),
                ),
        )
    }

    pub(super) fn resize_card(
        &self,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(8.))
                .child(
                    h_flex()
                        .justify_between()
                        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                            parameter_label(
                                "info-resize",
                                strings.resize_title,
                                strings.resize_help,
                            ),
                        ))
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(strings.keep_original_size_hint),
                        ),
                )
                .child(
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(palette.muted))
                                .child(strings.width_label),
                        )
                        .child(
                            div()
                                .w(px(88.))
                                .child(Input::new(&self.width_input).id("resize-width")),
                        )
                        .child(div().text_color(rgb(palette.muted)).child("×"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(palette.muted))
                                .child(strings.height_label),
                        )
                        .child(div().w(px(88.)).child(Input::new(&self.height_input))),
                )
                .child(div().text_xs().text_color(rgb(palette.muted)).child(
                    if options.resize_width == 0 && options.resize_height == 0 {
                        strings.resize_hint_both_zero.to_string()
                    } else if options.resize_width == 0 || options.resize_height == 0 {
                        strings.resize_hint_one_side.to_string()
                    } else {
                        strings.resize_hint_exact.to_string()
                    },
                )),
        )
    }
}
