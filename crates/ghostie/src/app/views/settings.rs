//! Settings sheet and parameter cards: save location, format, resize, and overwrite confirmation.

use ghostie_core::{example_names, OptimizeOptions, OutputFormat, SaveMode};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::{h_flex, v_flex, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, Entity, Focusable as _, Window};

use gpui_kit::TestSupportExt as _;

use crate::i18n::tr;

use crate::app::state::current_quality;
use crate::app::theme::Palette;
use crate::app::views::{card, icon_parameter_label, parameter_help, MenuPick};
use crate::app::{GhostApp, PopMenu, SettingsSection};

impl GhostApp {
    /// Full-window slide-over Settings sheet.
    pub(super) fn settings_sheet(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let (sub_example, suffix_example) = example_names(options);
        div()
            .id("settings-sheet")
            .occlude()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .bg(rgb(palette.bg))
            .text_color(rgb(palette.text))
            .flex()
            .flex_col()
            .child(
                h_flex()
                    .px(px(16.))
                    .h(px(42.))
                    .flex_shrink_0()
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                            .child(Icon::new(IconName::Settings).small())
                            .child(strings.settings_title),
                    )
                    .child(
                        Button::new("close-settings")
                            .small()
                            .icon(AssetIcon::X)
                            .label(strings.close_settings)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.settings_open = false;
                                this.menu = None;
                                cx.notify();
                            })),
                    ),
            )
            .child(
                h_flex()
                    .id("settings-navigation")
                    .flex_shrink_0()
                    .px(px(16.))
                    .gap(px(20.))
                    .border_b_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .children(
                        [
                            (
                                SettingsSection::CompressionOutput,
                                "settings-compression",
                                strings.settings_compression_output,
                            ),
                            (
                                SettingsSection::General,
                                "settings-general",
                                strings.settings_general,
                            ),
                        ]
                        .into_iter()
                        .map(|(section, id, label)| {
                            let selected = self.settings_section == section;
                            div()
                                .id(id)
                                .test_support()
                                .py(px(10.))
                                .border_b_2()
                                .border_color(rgb(if selected {
                                    palette.accent
                                } else {
                                    palette.card
                                }))
                                .text_sm()
                                .font_weight(if selected {
                                    gpui_kit::FontWeight::SEMIBOLD
                                } else {
                                    gpui_kit::FontWeight::NORMAL
                                })
                                .text_color(rgb(if selected {
                                    palette.accent
                                } else {
                                    palette.muted
                                }))
                                .cursor_pointer()
                                .hover(|style| style.text_color(rgb(palette.accent)))
                                .child(label)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.select_settings_section(section, window, cx);
                                }))
                        }),
                    ),
            )
            .child(
                div()
                    .id(match self.settings_section {
                        SettingsSection::CompressionOutput => "settings-compression-scroll",
                        SettingsSection::General => "settings-general-scroll",
                    })
                    .test_support()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .track_scroll(match self.settings_section {
                        SettingsSection::CompressionOutput => &self.settings_compression_scroll,
                        SettingsSection::General => &self.settings_general_scroll,
                    })
                    .px(px(16.))
                    .py(px(8.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .when(
                        self.settings_section == SettingsSection::CompressionOutput,
                        |el| {
                            el.child(self.preset_bar(window, cx, palette))
                                .child(self.level_card(cx, palette, options))
                                .child(self.save_card(
                                    window,
                                    cx,
                                    palette,
                                    options,
                                    &sub_example,
                                    &suffix_example,
                                ))
                                .child(self.format_card(cx, palette, options))
                                .when(current_quality(options).is_some(), |el| {
                                    el.child(self.quality_card(palette, options))
                                })
                                .child(self.resize_card(cx, palette, options))
                                .child(self.advanced_card(window, cx, palette, options))
                                .child(self.preset_actions_row(window, cx, palette))
                        },
                    )
                    .when(self.settings_section == SettingsSection::General, |el| {
                        el.child(self.appearance_and_language_card(window, cx, palette))
                    })
                    .child(
                        div()
                            .py(px(2.))
                            .text_xs()
                            .text_center()
                            .text_color(rgb(palette.muted))
                            .child(strings.about_footer),
                    ),
            )
    }

    pub(super) fn overwrite_confirm_modal(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        div()
            .id("overwrite-confirm-backdrop")
            .occlude()
            .absolute()
            .top(px(0.))
            .left(px(0.))
            .size_full()
            .bg(gpui_kit::rgba(0x00000080))
            .flex()
            .items_center()
            .justify_center()
            .p(px(24.))
            .child(
                card(palette).w(px(380.)).p(px(18.)).shadow_lg().child(
                    v_flex()
                        .gap(px(12.))
                        .child(
                            h_flex()
                                .gap(px(8.))
                                .items_center()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.warn))
                                .child(Icon::new(IconName::TriangleAlert).with_size(px(18.)))
                                .child(strings.overwrite_confirm_title),
                        )
                        .child(div().text_sm().text_color(rgb(palette.text)).child(
                            if self.confirm_overwrite_for_start {
                                strings.overwrite_start_body
                            } else {
                                strings.overwrite_confirm_body
                            },
                        ))
                        .child(
                            h_flex()
                                .justify_end()
                                .gap(px(8.))
                                .pt(px(4.))
                                .child(
                                    Button::new("cancel-overwrite")
                                        .small()
                                        .label(if self.confirm_overwrite_for_start {
                                            strings.overwrite_start_cancel
                                        } else {
                                            strings.overwrite_confirm_cancel
                                        })
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.cancel_overwrite(window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("confirm-overwrite")
                                        .small()
                                        .danger()
                                        .label(if self.confirm_overwrite_for_start {
                                            strings.overwrite_start_accept
                                        } else {
                                            strings.overwrite_confirm_accept
                                        })
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.confirm_overwrite(cx);
                                        })),
                                ),
                        ),
                ),
            )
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
                .gap(px(4.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                                    icon_parameter_label(
                                        palette,
                                        AssetIcon::Gauge,
                                        "info-level",
                                        strings.compression_level_title,
                                        strings.compression_level_help,
                                    ),
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(palette.muted))
                                        .child(format!("· {}", strings.compression_level_subtitle)),
                                ),
                        )
                        .child(
                            div()
                                .text_base()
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

    /// Lossy quality for the chosen output format (JPEG / WebP / AVIF).
    pub(super) fn quality_card(
        &self,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let value = current_quality(options).unwrap_or_default();
        card(palette).child(
            v_flex()
                .gap(px(4.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                                    icon_parameter_label(
                                        palette,
                                        AssetIcon::Gauge,
                                        "info-quality",
                                        strings.quality_title,
                                        strings.quality_help,
                                    ),
                                ))
                                .child(div().text_xs().text_color(rgb(palette.warn)).child(
                                    format!(
                                        "· {} · {}",
                                        options.output_format.label_in(self.locale),
                                        strings.quality_lossy_badge
                                    ),
                                )),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.accent))
                                .child(value.to_string()),
                        ),
                )
                .child(Slider::new(&self.quality_slider))
                .child(
                    h_flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(palette.muted))
                        .child(strings.quality_small)
                        .child(strings.quality_sharp),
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
                .gap(px(6.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                            icon_parameter_label(
                                palette,
                                AssetIcon::FolderOutput,
                                "info-save",
                                strings.save_into_title,
                                strings.save_into_help,
                            ),
                        ))
                        .child(
                            h_flex()
                                .gap(px(4.))
                                .items_center()
                                .text_xs()
                                .text_color(rgb(if saves_new {
                                    palette.muted
                                } else {
                                    palette.warn
                                }))
                                .when(!saves_new, |el| {
                                    el.child(Icon::new(IconName::TriangleAlert).xsmall())
                                })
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
                            .child(div().flex_1().child(self.input_field(
                                &self.directory_input,
                                Input::new(&self.directory_input),
                                cx,
                            )))
                            .child(
                                Button::new("pick-dir")
                                    .small()
                                    .icon(AssetIcon::FolderOpen)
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
            .on_click(cx.listener(move |this, _, _, cx| {
                this.update_options(cx, |opts| {
                    opts.save_mode = if custom {
                        SaveMode::Custom
                    } else {
                        SaveMode::Original
                    };
                });
            }))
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
            .child(
                div()
                    .w(px(120.))
                    .child(self.input_field(input, Input::new(input), cx)),
            )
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
                    div()
                        .font_weight(gpui_kit::FontWeight::MEDIUM)
                        .child(icon_parameter_label(
                            palette,
                            AssetIcon::FileImage,
                            "info-format",
                            strings.output_format_title,
                            strings.output_format_help,
                        )),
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
        cx: &mut Context<Self>,
        palette: &Palette,
        options: &OptimizeOptions,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        card(palette).child(
            v_flex()
                .gap(px(4.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(div().font_weight(gpui_kit::FontWeight::MEDIUM).child(
                            icon_parameter_label(
                                palette,
                                AssetIcon::Scaling,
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
                        .child(div().w(px(88.)).child(self.input_field(
                            &self.width_input,
                            Input::new(&self.width_input).id("resize-width"),
                            cx,
                        )))
                        .child(div().text_color(rgb(palette.muted)).child("×"))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(palette.muted))
                                .child(strings.height_label),
                        )
                        .child(div().w(px(88.)).child(self.input_field(
                            &self.height_input,
                            Input::new(&self.height_input).id("resize-height"),
                            cx,
                        ))),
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

    /// Release this field's focus on outside presses without intercepting
    /// presses inside it, which the input uses to place its caret and select text.
    pub(super) fn input_field(
        &self,
        state: &Entity<InputState>,
        input: Input,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let state = state.clone();
        div()
            .id(("input-field", state.entity_id()))
            .on_mouse_down_out(cx.listener(move |this, _, window, cx| {
                if state.read(cx).focus_handle(cx).is_focused(window) {
                    this.focus.focus(window, cx);
                    if state.entity_id() == this.rename_input.entity_id() {
                        this.commit_rename(cx);
                    }
                }
            }))
            .child(input)
    }
}
