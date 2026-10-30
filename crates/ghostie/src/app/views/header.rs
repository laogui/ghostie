//! Top bar and Appearance / Language controls (rendered inside the Settings sheet).

use ghostie_core::{LanguagePreference, ThemePreference};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, v_flex, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, MouseButton, Window};

use crate::i18n::tr;

use crate::app::theme::Palette;
use crate::app::views::card;
use crate::app::GhostApp;

impl GhostApp {
    pub(super) fn header(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        _palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        h_flex()
            .px(px(12.))
            .h(px(32.))
            .justify_end()
            .items_center()
            .child(
                Button::new("open-settings")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .tooltip(strings.settings_tooltip)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.settings_open = !this.settings_open;
                        this.menu = None;
                        cx.notify();
                    })),
            )
    }

    pub(super) fn appearance_and_language_card(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let current = self.config.theme.clone();
        let current_lang = self.config.language;
        card(palette).child(
            v_flex()
                .gap(px(10.))
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .text_sm()
                                .child(
                                    Icon::new(IconName::Palette)
                                        .small()
                                        .text_color(rgb(palette.muted)),
                                )
                                .child(strings.appearance_section),
                        )
                        .child(
                            h_flex()
                                .bg(rgb(palette.track))
                                .rounded(px(8.))
                                .p(px(2.))
                                .gap(px(2.))
                                .child(self.theme_chip(
                                    "theme-system",
                                    strings.theme_system,
                                    ThemePreference::System,
                                    current.clone(),
                                    window,
                                    cx,
                                    palette,
                                ))
                                .child(self.theme_chip(
                                    "theme-light",
                                    strings.theme_light,
                                    ThemePreference::Light,
                                    current.clone(),
                                    window,
                                    cx,
                                    palette,
                                ))
                                .child(self.theme_chip(
                                    "theme-dark",
                                    strings.theme_dark,
                                    ThemePreference::Dark,
                                    current,
                                    window,
                                    cx,
                                    palette,
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .justify_between()
                        .items_center()
                        .child(
                            h_flex()
                                .gap(px(6.))
                                .items_center()
                                .text_sm()
                                .child(
                                    Icon::new(AssetIcon::Languages)
                                        .small()
                                        .text_color(rgb(palette.muted)),
                                )
                                .child(strings.language_section),
                        )
                        .child(
                            h_flex()
                                .bg(rgb(palette.track))
                                .rounded(px(8.))
                                .p(px(2.))
                                .gap(px(2.))
                                .child(self.language_chip(
                                    "lang-system",
                                    strings.lang_system,
                                    LanguagePreference::System,
                                    current_lang,
                                    window,
                                    cx,
                                    palette,
                                ))
                                .child(self.language_chip(
                                    "lang-zh",
                                    "简体中文",
                                    LanguagePreference::ZhCn,
                                    current_lang,
                                    window,
                                    cx,
                                    palette,
                                ))
                                .child(self.language_chip(
                                    "lang-en",
                                    "English",
                                    LanguagePreference::En,
                                    current_lang,
                                    window,
                                    cx,
                                    palette,
                                )),
                        ),
                ),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn theme_chip(
        &self,
        id: &'static str,
        label: &'static str,
        pref: ThemePreference,
        current: ThemePreference,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let on = current == pref;
        div()
            .id(id)
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .text_xs()
            .cursor_pointer()
            .bg(rgb(if on { palette.accent } else { palette.track }))
            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_theme(pref.clone(), window, cx);
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn language_chip(
        &self,
        id: &'static str,
        label: &'static str,
        pref: LanguagePreference,
        current: LanguagePreference,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let on = current == pref;
        div()
            .id(id)
            .px(px(8.))
            .py(px(3.))
            .rounded(px(6.))
            .text_xs()
            .cursor_pointer()
            .bg(rgb(if on { palette.accent } else { palette.track }))
            .text_color(rgb(if on { 0xFFFFFF } else { palette.text }))
            .child(label)
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.set_language(pref, window, cx);
                }),
            )
    }
}
