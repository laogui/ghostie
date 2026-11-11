//! Thin NSH controls styled to match the original GPUI UI.
use crate::{
    bindings::Ui,
    i18n::{tr, UiStrings},
    icons::icon,
    model::dimension,
    palette::palette,
};
use ghostie_core::OptimizeOptions;
use nsh_base::{ButtonElement, SelectItem, SliderValue};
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
pub fn parameter(
    ui: Ui,
    name: &'static str,
    title: fn(&UiStrings) -> &'static str,
    help: fn(&UiStrings) -> &'static str,
) -> View {
    view()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(icon(name, 16.0, |p| p.muted))
        .child(label(ui, title).font_weight(FontWeight::MEDIUM))
        .child(
            view()
                .w(px(16.0))
                .h(px(16.0))
                .items_center()
                .justify_center()
                .tooltip(
                    view()
                        .w(px(272.0))
                        .p(px(10.0))
                        .bg(move || rgb(palette().card))
                        .border_1()
                        .border_color(move || rgb(palette().border))
                        .rounded(px(6.0))
                        .child(label(ui, help)),
                )
                .child(icon("circle-question-mark", 16.0, |p| p.muted)),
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
pub fn small_segment(
    ui: Ui,
    id: &str,
    text_value: impl Fn() -> String + 'static,
    selected: impl Fn() -> bool + 'static,
    f: impl Fn() + 'static,
) -> ButtonElement {
    segment(ui, id, text_value, selected, false, f)
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(8.0))
}
pub fn select(
    ui: Ui,
    id: &'static str,
    title: fn(&UiStrings) -> &'static str,
    items: impl Fn() -> Vec<SelectItem> + 'static,
    value: impl Fn() -> String + 'static,
    on_change: impl Fn(String) + 'static,
) -> impl IntoElement {
    let value = std::rc::Rc::new(value);
    let shown = value.clone();
    let choices = std::rc::Rc::new(items);
    let list = choices.clone();
    nsh_base::select()
        .on_open(move || ui.state.update(|m| m.menu_open = true))
        .on_close(move || ui.state.update(|m| m.menu_open = false))
        .on_cancel(move || ui.state.update(|m| m.menu_open = false))
        .accessibility_label(move || Some(title(strings(ui)).into()))
        .disabled(move || ui.locked())
        .items(move || list())
        .value(move || nsh_base::SelectValue::Controlled(Some(value().into())))
        .trigger(
            view()
                .test_id(id)
                .min_w(px(172.0))
                .h(px(32.0))
                .px(px(12.0))
                .flex_row()
                .gap(px(8.0))
                .items_center()
                .justify_between()
                .rounded(px(8.0))
                .border_1()
                .border_color(move || rgb(palette().border))
                .bg(move || rgb(palette().card))
                .child(
                    text(move || {
                        let value = shown();
                        choices()
                            .iter()
                            .find(|i| i.value.as_ref() == value)
                            .map(|i| i.title.to_string())
                            .unwrap_or(value)
                    })
                    .text_size(px(14.0))
                    .truncate(),
                )
                .child(icon("chevron-down", 16.0, |p| p.muted)),
        )
        .popup_class("bg-popover border border-border rounded-lg shadow-md py-1")
        .item_class(
            "px-3 py-2 whitespace-nowrap rounded-md text-sm text-popover-foreground hover:bg-accent focus:bg-accent",
        )
        .on_change(move |v: &Option<SharedString>| {
            if let Some(v) = v {
                on_change(v.to_string());
            }
        })
}
pub fn rail(
    ui: Ui,
    id: &'static str,
    max: f64,
    get: fn(&OptimizeOptions) -> u8,
    set: fn(&mut OptimizeOptions, u8),
) -> impl IntoElement {
    nsh_base::slider()
        .identified(id)
        .accessibility_label(move || {
            Some(
                if id == "png-level" {
                    strings(ui).compression_level_title
                } else {
                    strings(ui).quality_title
                }
                .into(),
            )
        })
        .disabled(move || ui.locked())
        .min(1.0)
        .max(max)
        .step(1.0)
        .value(move || {
            Some(SliderValue::Single(
                ui.state.with(|m| f64::from(get(m.options()))),
            ))
        })
        .h(px(20.0))
        .track_class("h-1 rounded-full bg-muted")
        .indicator_class("h-1 rounded-full bg-primary")
        .thumb_class(
            "w-4 h-4 rounded-full bg-card border-2 border-primary focus:ring-2 focus:ring-ring",
        )
        .on_change(move |v: &SliderValue| {
            let v = v.start().round() as u8;
            ui.edit(move |o| set(o, v), true);
        })
}
pub fn switch(
    ui: Ui,
    id: &'static str,
    title: fn(&UiStrings) -> &'static str,
    get: fn(&OptimizeOptions) -> bool,
    set: fn(&mut OptimizeOptions, bool),
) -> impl IntoElement {
    nsh_base::switch()
        .identified(id)
        .accessibility_label(move || Some(title(strings(ui)).into()))
        .disabled(move || ui.locked())
        .checked(move || ui.state.with(|m| get(m.options())))
        .track_class("w-8 h-4 p-0.5 rounded-full bg-muted checked:bg-primary")
        .thumb_class("w-3 h-3 rounded-full bg-white checked:translate-x-4")
        .on_change(move |v: &bool| {
            let v = *v;
            ui.edit(move |o| set(o, v), true);
        })
}
pub fn checkbox(
    ui: Ui,
    id: &str,
    title: fn(&UiStrings) -> &'static str,
    get: fn(&OptimizeOptions) -> bool,
    set: fn(&mut OptimizeOptions, bool),
) -> impl IntoElement {
    nsh_base::checkbox()
        .identified(id)
        .accessibility_label(move || Some(title(strings(ui)).into()))
        .disabled(move || ui.locked())
        .checked(move || ui.state.with(|m| get(m.options())))
        .flex_row()
        .gap(px(6.0))
        .items_center()
        .indicator_class(
            "w-4 h-4 items-center justify-center rounded border border-border checked:bg-primary",
        )
        .indicator(dynamic(move || {
            if ui.state.with(|m| get(m.options())) {
                view()
                    .w(px(16.0))
                    .h(px(16.0))
                    .items_center()
                    .justify_center()
                    .child(icon("check", 12.0, |_| 0xffffff))
                    .into_element()
            } else {
                view().hidden().into_element()
            }
        }))
        .on_change(move |v: &bool| {
            let v = *v;
            ui.edit(move |o| set(o, v), false);
        })
        .child(label(ui, title))
}
#[derive(Clone, Copy)]
pub enum Field {
    Directory,
    Subfolder,
    Suffix,
    Width,
    Height,
}
impl Field {
    fn label(self, ui: Ui) -> String {
        match self {
            Self::Directory => ui.label("输出目录", "Output folder"),
            Self::Subfolder => ui.label("子文件夹名称", "Subfolder name"),
            Self::Suffix => ui.label("文件名后缀", "Filename suffix"),
            Self::Width => ui.label("宽度（像素）", "Width in pixels"),
            Self::Height => ui.label("高度（像素）", "Height in pixels"),
        }
    }
    fn value(self, o: &OptimizeOptions) -> String {
        match self {
            Self::Directory => o.custom_directory.clone(),
            Self::Subfolder => o.subfolder_name.clone(),
            Self::Suffix => o.suffix.clone(),
            Self::Width => o.resize_width.to_string(),
            Self::Height => o.resize_height.to_string(),
        }
    }
}
pub fn input(
    ui: Ui,
    id: &'static str,
    field: Field,
    active: fn(&OptimizeOptions) -> bool,
) -> impl IntoElement {
    let buffer = signal(untracked(|| ui.state.with(|m| field.value(m.options()))));
    let valid = signal(true);
    let epoch = computed(move || {
        ui.state
            .with(|m| (m.widget_epoch, m.config.active_preset_id.clone()))
    });
    effect(move || {
        epoch.get();
        let value = untracked(|| ui.state.with(|m| field.value(m.options())));
        buffer.set(value);
        valid.set(true);
    });
    view()
        .gap_1()
        .child(
            nsh_core::element::input()
                .test_id(id)
                .label(move || field.label(ui))
                .value(buffer)
                .on_composition_change(move |event: &Composition| ui.composing.set(event.composing))
                .on_blur(move || ui.composing.set(false))
                .disabled(move || ui.locked() || !ui.state.with(|m| active(m.options())))
                .h(px(32.0))
                .text_size(px(14.0))
                .px(px(8.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(move || {
                    if !valid.get() {
                        rgb(palette().danger)
                    } else {
                        rgb(palette().border)
                    }
                })
                .text_color(move || {
                    rgb(if ui.state.with(|m| active(m.options())) {
                        palette().text
                    } else {
                        palette().muted
                    })
                })
                .bg(move || {
                    rgb(if ui.state.with(|m| active(m.options())) {
                        palette().card
                    } else {
                        palette().track
                    })
                })
                .on_change(move |text: &str| {
                    buffer.set(text.to_owned());
                    let value = text.to_owned();
                    if matches!(field, Field::Width | Field::Height) {
                        let Some(number) = dimension(text) else {
                            valid.set(false);
                            return;
                        };
                        valid.set(true);
                        ui.edit(
                            move |o| match field {
                                Field::Width => o.resize_width = number,
                                _ => o.resize_height = number,
                            },
                            true,
                        );
                    } else {
                        ui.edit(
                            move |o| match field {
                                Field::Directory => {
                                    o.custom_directory = value;
                                    o.save_mode = ghostie_core::SaveMode::Custom;
                                }
                                Field::Subfolder => o.subfolder_name = value,
                                Field::Suffix => o.suffix = value,
                                _ => {}
                            },
                            true,
                        );
                    }
                }),
        )
        .child(dynamic(move || {
            if valid.get() {
                view().hidden().into_element()
            } else {
                text(move || {
                    ui.label(
                        "请输入 0–999999 的整数",
                        "Enter a whole number from 0 to 999999",
                    )
                })
                .text_size(px(12.0))
                .text_color(move || rgb(palette().danger))
                .into_element()
            }
        }))
}
