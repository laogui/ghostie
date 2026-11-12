//! Thin NSH controls styled to match the original GPUI UI.
use crate::{
    bindings::Ui,
    i18n::{tr, UiStrings},
    icons::icon,
    palette::palette,
};
use nsh_base::ButtonElement;
use nsh_core::prelude::*;

pub fn strings(ui: Ui) -> &'static UiStrings {
    tr(ui.state.with(|m| m.locale()))
}
pub fn card() -> View {
    view()
        .px(px(16.0))
        .py(px(12.0))
        .gap(px(8.0))
        .rounded(px(12.0))
        .border_1()
        .border_color(move || rgb(palette().border))
        .bg(move || rgb(palette().card))
}
pub fn label(ui: Ui, pick: fn(&UiStrings) -> &'static str) -> Text {
    text(move || pick(strings(ui))).text_size(px(14.0))
}
pub fn hint(ui: Ui, pick: fn(&UiStrings) -> &'static str) -> Text {
    label(ui, pick)
        .text_size(px(12.0))
        .text_color(move || rgb(palette().muted))
}

// NSH 0.4's generated builders do not forward ComponentElement::test_id.
// Preserve their public component state while assigning stable UI identities.
pub trait Identified: ComponentBuilder {
    fn identified(mut self, id: &str) -> Self {
        let empty = ComponentElement::<Self::Component>::__new(
            <<Self::Component as Component>::Props as Props>::initial(),
        );
        let element = std::mem::replace(self.__element(), empty);
        *self.__element() = element.test_id(id);
        self
    }
}
impl<T: ComponentBuilder> Identified for T {}

pub fn button(
    ui: Ui,
    id: &str,
    pick: fn(&UiStrings) -> &'static str,
    f: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .identified(id)
        .disabled(move || ui.locked())
        .flex_row_reverse()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .h(px(32.0))
        .px(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || rgb(palette().border))
        .bg(move || rgb(palette().card))
        .hover(|s| s.bg(rgb(palette().track)))
        .active(|s| s.opacity(0.7))
        .focus(|s| s.border_color(rgb(palette().accent)))
        .disabled_style(|s| s.opacity(0.45))
        .on_press(f)
        .child(label(ui, pick))
}
pub fn icon_button(
    ui: Ui,
    id: &str,
    name: &'static str,
    pick: impl Fn(&UiStrings) -> &'static str + Copy + 'static,
    f: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .identified(id)
        .accessibility_label(move || Some(pick(strings(ui)).into()))
        .w(px(24.0))
        .h(px(24.0))
        .rounded(px(6.0))
        .items_center()
        .justify_center()
        .disabled(move || ui.state.with(|m| m.dialog))
        .hover(|s| s.bg(rgb(palette().track)))
        .focus(|s| s.bg(rgb(palette().accent_soft)))
        .disabled_style(|s| s.opacity(0.4))
        .on_press(f)
        .child(
            view()
                .tooltip(text(move || pick(strings(ui))).text_size(px(12.0)))
                .child(icon(name, 16.0, |p| p.muted)),
        )
}
pub fn segment(
    ui: Ui,
    id: &str,
    text_value: impl Fn() -> String + 'static,
    selected: impl Fn() -> bool + 'static,
    solid: bool,
    f: impl Fn() + 'static,
) -> ButtonElement {
    let selected = std::rc::Rc::new(selected);
    let bg = selected.clone();
    let border = selected.clone();
    let fg = selected.clone();
    nsh_base::button()
        .identified(id)
        .disabled(move || ui.locked())
        .selected(move || selected())
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .justify_center()
        .items_center()
        .border_1()
        .border_color(move || {
            rgb(if border() && !solid {
                palette().border
            } else if border() && solid {
                palette().accent
            } else {
                palette().track
            })
        })
        .bg(move || {
            rgb(if bg() {
                if solid {
                    palette().accent
                } else {
                    palette().card
                }
            } else {
                palette().track
            })
        })
        .focus(|s| s.border_color(rgb(palette().accent)))
        .on_press(f)
        .child(
            text(text_value)
                .text_size(px(14.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || {
                    rgb(if fg() {
                        if solid {
                            0xffffff
                        } else {
                            palette().accent
                        }
                    } else {
                        palette().text
                    })
                }),
        )
}
