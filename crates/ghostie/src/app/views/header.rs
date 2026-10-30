//! Top bar and the appearance / language popover.

use ghostie_core::{LanguagePreference, ThemePreference};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{h_flex, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, px, rgb, MouseButton, Window};

use crate::i18n::tr;

use crate::app::theme::Palette;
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
            .px(px(8.))
            .h(px(28.))
            .justify_end()
            .items_center()
            .child(
                Button::new("theme")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .tooltip(strings.settings_tooltip)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.theme_open = !this.theme_open;
                        cx.notify();
                    })),
            )
    }

    pub(super) fn theme_popover(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        let current = self.config.theme.clone();
        let current_lang = self.config.language;
        div()
            .occlude()
            .absolute()
            .top(px(40.))
            .right(px(12.))
            .w(px(220.))
            .p(px(8.))
            .bg(rgb(palette.card))
            .border_1()
            .border_color(rgb(palette.border))
            .rounded(px(12.))
            .shadow_md()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(2.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.appearance_section),
            )
            .child(self.theme_choice(
                strings.theme_system,
                ThemePreference::System,
                current.clone(),
                window,
                cx,
                palette,
            ))
            .child(self.theme_choice(
                strings.theme_light,
                ThemePreference::Light,
                current.clone(),
                window,
                cx,
                palette,
            ))
            .child(self.theme_choice(
                strings.theme_dark,
                ThemePreference::Dark,
                current,
                window,
                cx,
                palette,
            ))
            .child(div().my(px(2.)).h(px(1.)).w_full().bg(rgb(palette.border)))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(2.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.language_section),
            )
            .child(self.language_choice(
                "lang-system",
                strings.lang_system,
                LanguagePreference::System,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(self.language_choice(
                "lang-zh",
                "简体中文",
                LanguagePreference::ZhCn,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(self.language_choice(
                "lang-en",
                "English",
                LanguagePreference::En,
                current_lang,
                window,
                cx,
                palette,
            ))
            .child(
                div()
                    .px(px(8.))
                    .pt(px(6.))
                    .text_xs()
                    .text_color(rgb(palette.muted))
                    .child(strings.about_footer),
            )
    }

    pub(super) fn theme_choice(
        &self,
        label: &'static str,
        pref: ThemePreference,
        current: ThemePreference,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let on = current == pref;
        div()
            .px(px(8.))
            .py(px(6.))
            .rounded(px(8.))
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
                cx.listener(move |this, _, window, cx| {
                    this.set_theme(pref.clone(), window, cx);
                }),
            )
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn language_choice(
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
            .py(px(6.))
            .rounded(px(8.))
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
                cx.listener(move |this, _, window, cx| {
                    this.set_language(pref, window, cx);
                }),
            )
    }
}
