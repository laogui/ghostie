//! The settings form: groups of rows and their controls, drawn from the
//! theme's tokens and Tailwind's spacing scale (NSH Design Guides). Rows keep
//! one spine: titles start at the row inset and controls end at it.
use crate::{
    bindings::Ui,
    components::{strings, Identified},
    i18n::UiStrings,
    icons::theme_icon,
    model::dimension,
};
use ghostie_core::OptimizeOptions;
use nsh_base::{theme, ButtonElement, SelectItem, SliderValue};
use nsh_core::prelude::*;

pub type Pick = fn(&UiStrings) -> &'static str;

/// A section: its title, then its group. The title sits on the rows' inset.
pub fn section(ui: Ui, title: Pick) -> View {
    view().gap_2().child(section_header(ui, title))
}
pub fn section_header(ui: Ui, title: Pick) -> View {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .child(
            text(move || title(strings(ui)))
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().muted_foreground),
        )
}
/// One surface holding rows; the rows draw the hairlines between them.
pub fn group() -> View {
    view()
        .rounded_xl()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().card)
}
/// A label on the leading edge and its control on the trailing edge. The
/// height comes from padding and a minimum, so it grows with the text size.
pub fn row(divided: bool) -> View {
    let row = view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .px_3()
        .py_2()
        .min_h_11();
    if divided {
        row.border_t_1().border_color(move || theme().border)
    } else {
        row
    }
}
/// A row whose control spans the width under its label, like a slider.
pub fn stacked_row(divided: bool) -> View {
    let row = view().gap_2().px_3().py_3();
    if divided {
        row.border_t_1().border_color(move || theme().border)
    } else {
        row
    }
}
/// The title of a row, with its description under it. `help` adds detail on
/// hover; what a touch user needs is in the description.
pub fn label_block(ui: Ui, title: Pick, help: Option<Pick>) -> View {
    let block = view().flex_1().min_w_0().gap_1().child(
        text(move || title(strings(ui)))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .text_color(move || theme().card_foreground),
    );
    match help {
        Some(help) => block.tooltip(popup_text(ui, help)),
        None => block,
    }
}
pub fn description(value: impl Fn() -> String + 'static) -> Text {
    text(value)
        .text_xs()
        .text_color(move || theme().muted_foreground)
}
pub fn described(ui: Ui, title: Pick, desc: Pick, help: Option<Pick>) -> View {
    label_block(ui, title, help).child(description(move || desc(strings(ui)).into()))
}
pub fn described_with_badge(
    ui: Ui,
    title: Pick,
    desc: Pick,
    help: Option<Pick>,
    tag: impl Fn() -> Option<String> + 'static,
) -> View {
    let tag = std::rc::Rc::new(tag);
    let shown_tag = tag.clone();
    let header = view()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            text(move || title(strings(ui)))
                .text_sm()
                .font_weight(FontWeight::MEDIUM)
                .text_color(move || theme().card_foreground),
        )
        .child(dynamic(move || match shown_tag() {
            Some(label) => badge(move || label.clone()).into_element(),
            None => view().hidden().into_element(),
        }));
    let block = view()
        .flex_1()
        .min_w_0()
        .gap_1()
        .child(header)
        .child(description(move || desc(strings(ui)).into()));
    match help {
        Some(help) => block.tooltip(popup_text(ui, help)),
        None => block,
    }
}
pub fn popup_text(ui: Ui, pick: Pick) -> View {
    view()
        .max_w_72()
        .px_3()
        .py_2()
        .rounded_lg()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || theme().popover)
        .shadow_md()
        .child(
            text(move || pick(strings(ui)))
                .text_xs()
                .text_color(move || theme().popover_foreground),
        )
}
/// A short neutral tag beside a title, like Lossless.
pub fn badge(value: impl Fn() -> String + 'static) -> View {
    view()
        .px_2()
        .rounded_sm()
        .bg(move || theme().secondary)
        .child(
            text(value)
                .text_xs()
                .text_color(move || theme().secondary_foreground),
        )
}
/// A quiet square button with a well known symbol and a tooltip naming it.
pub fn ghost_icon_button(
    ui: Ui,
    id: &str,
    name: &'static str,
    pick: Pick,
    f: impl Fn() + 'static,
) -> ButtonElement {
    nsh_base::button()
        .identified(id)
        .accessibility_label(move || Some(pick(strings(ui)).into()))
        .size_7()
        .flex_shrink_0()
        .rounded_lg()
        .items_center()
        .justify_center()
        .hover(|s| s.bg(move || theme().secondary))
        .active(|s| s.bg(move || theme().muted))
        .focus(|s| s.bg(move || theme().secondary))
        .disabled_style(|s| s.opacity(0.4))
        .on_press(f)
        .child(
            view()
                .tooltip(popup_text(ui, pick))
                .child(theme_icon(name, |t| t.muted_foreground)),
        )
}
/// The default button: a bordered surface with a label.
pub fn default_button(ui: Ui, id: &str, pick: Pick, f: impl Fn() + 'static) -> ButtonElement {
    nsh_base::button()
        .identified(id)
        .disabled(move || ui.locked())
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .px_3()
        .py_1()
        .min_h_7()
        .rounded_lg()
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().card)
        .hover(|s| s.bg(move || theme().secondary))
        .active(|s| s.bg(move || theme().muted))
        .focus(|s| s.border_color(move || theme().ring))
        .disabled_style(|s| s.opacity(0.5))
        .on_press(f)
        .child(
            text(move || pick(strings(ui)))
                .text_sm()
                .text_color(move || theme().card_foreground),
        )
}
/// The trigger look a select and a menu share: a bordered field with a
/// chevron.
fn field_trigger(id: &'static str, value: impl Fn() -> String + 'static) -> View {
    view()
        .test_id(id)
        .min_w_32()
        .min_h_7()
        .px_2()
        .py_1()
        .flex_row()
        .gap_2()
        .items_center()
        .justify_between()
        .rounded_lg()
        .border_1()
        .border_color(move || theme().input)
        .bg(move || theme().card)
        .child(
            text(value)
                .text_sm()
                .text_color(move || theme().card_foreground)
                .truncate(),
        )
        .child(theme_icon("chevron-down", |t| t.muted_foreground))
}
pub const POPUP_CLASS: &str = "bg-popover border border-border rounded-lg shadow-md p-1";
pub const ITEM_CLASS: &str =
    "px-3 py-2 whitespace-nowrap rounded-sm text-sm text-popover-foreground hover:bg-accent focus:bg-accent";
pub fn select(
    ui: Ui,
    id: &'static str,
    title: Pick,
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
        .trigger(field_trigger(id, move || {
            let value = shown();
            choices()
                .iter()
                .find(|i| i.value.as_ref() == value)
                .map(|i| i.title.to_string())
                .unwrap_or(value)
        }))
        .popup_class(POPUP_CLASS)
        .item_class(ITEM_CLASS)
        .on_change(move |v: &Option<SharedString>| {
            if let Some(v) = v {
                on_change(v.to_string());
            }
        })
}
/// An item of a menu, styled like the select's items.
pub fn menu_item(
    ui: Ui,
    id: &str,
    pick: Pick,
    disabled: impl Fn() -> bool + 'static,
    f: impl Fn() + 'static,
) -> impl IntoElement {
    nsh_base::menu_item()
        .identified(id)
        .disabled(disabled)
        .on_select(f)
        .px_3()
        .py_2()
        .rounded_sm()
        .hover(|s| s.bg(move || theme().accent))
        .focus(|s| s.bg(move || theme().accent))
        .disabled_style(|s| s.opacity(0.45))
        .child(
            text(move || pick(strings(ui)))
                .text_sm()
                .text_color(move || theme().popover_foreground),
        )
}
pub fn menu_separator() -> impl IntoElement {
    nsh_base::menu_separator()
        .h(px(1.0))
        .my_1()
        .bg(move || theme().border)
}
pub fn rail(
    ui: Ui,
    id: &'static str,
    title: Pick,
    max: f64,
    get: fn(&OptimizeOptions) -> u8,
    set: fn(&mut OptimizeOptions, u8),
) -> impl IntoElement {
    rail_with(ui, id, title, max, || false, get, set)
}
pub fn rail_with(
    ui: Ui,
    id: &'static str,
    title: Pick,
    max: f64,
    extra_disabled: impl Fn() -> bool + 'static,
    get: fn(&OptimizeOptions) -> u8,
    set: fn(&mut OptimizeOptions, u8),
) -> impl IntoElement {
    nsh_base::slider()
        .identified(id)
        .accessibility_label(move || Some(title(strings(ui)).into()))
        .disabled(move || ui.locked() || extra_disabled())
        .disabled_style(|s| s.opacity(0.45))
        .min(1.0)
        .max(max)
        .step(1.0)
        .value(move || {
            Some(SliderValue::Single(
                ui.state.with(|m| f64::from(get(m.options()))),
            ))
        })
        .h_5()
        .track_class("h-1 rounded-full bg-muted")
        .indicator_class("h-1 rounded-full bg-primary")
        .thumb_class(
            "size-4 rounded-full bg-card border-2 border-primary shadow-sm focus:ring-2 focus:ring-ring",
        )
        .on_change(move |v: &SliderValue| {
            let v = v.start().round() as u8;
            ui.edit(move |o| set(o, v), true);
        })
}
pub fn switch(
    ui: Ui,
    id: &'static str,
    title: Pick,
    get: fn(&OptimizeOptions) -> bool,
    set: fn(&mut OptimizeOptions, bool),
) -> impl IntoElement {
    switch_with(ui, id, title, || false, get, set)
}
pub fn switch_with(
    ui: Ui,
    id: &'static str,
    title: Pick,
    extra_disabled: impl Fn() -> bool + 'static,
    get: fn(&OptimizeOptions) -> bool,
    set: fn(&mut OptimizeOptions, bool),
) -> impl IntoElement {
    nsh_base::switch()
        .identified(id)
        .accessibility_label(move || Some(title(strings(ui)).into()))
        .disabled(move || ui.locked() || extra_disabled())
        .disabled_style(|s| s.opacity(0.45))
        .checked(move || ui.state.with(|m| get(m.options())))
        .flex_shrink_0()
        .track_class("w-8 p-0.5 rounded-full bg-muted transition-colors checked:bg-primary")
        .thumb_class(
            "size-4 rounded-full bg-switch-thumb checked:bg-primary-foreground shadow-sm transition-transform checked:translate-x-3",
        )
        .on_change(move |v: &bool| {
            let v = *v;
            ui.edit(move |o| set(o, v), false);
        })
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
    fn label(self, ui: Ui) -> &'static str {
        let s = strings(ui);
        match self {
            Self::Directory => s.field_directory,
            Self::Subfolder => s.field_subfolder,
            Self::Suffix => s.field_suffix,
            Self::Width => s.field_width,
            Self::Height => s.field_height,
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
pub fn input(ui: Ui, id: &'static str, field: Field) -> impl IntoElement {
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
                .on_submit(move |_: &str| {
                    if matches!(field, Field::Suffix | Field::Subfolder) {
                        ui.flush_pending_overwrite();
                    }
                })
                .on_blur(move || {
                    ui.composing.set(false);
                    if matches!(field, Field::Width | Field::Height) && valid.get_untracked() {
                        ui.state.update(|m| {
                            let o = m.options();
                            match field {
                                Field::Width => m.dim_snapshot.0 = o.resize_width,
                                Field::Height => m.dim_snapshot.1 = o.resize_height,
                                _ => {}
                            }
                        });
                    }
                })
                .disabled(move || ui.locked())
                .min_h_7()
                .px_2()
                .py_1()
                .text_sm()
                .rounded_lg()
                .border_1()
                .border_color(move || {
                    if valid.get() {
                        theme().input
                    } else {
                        theme().destructive
                    }
                })
                .text_color(move || theme().card_foreground)
                .bg(move || theme().card)
                .on_change(move |text: &str| {
                    buffer.set(text.to_owned());
                    let value = text.to_owned();
                    if matches!(field, Field::Width | Field::Height) {
                        let Some(number) = dimension(text) else {
                            valid.set(false);
                            ui.state.update(|m| {
                                let (snap_w, snap_h) = m.dim_snapshot;
                                match field {
                                    Field::Width => {
                                        m.invalid_width = true;
                                        m.config.active_mut().options.resize_width = snap_w;
                                    }
                                    Field::Height => {
                                        m.invalid_height = true;
                                        m.config.active_mut().options.resize_height = snap_h;
                                    }
                                    _ => {}
                                }
                            });
                            return;
                        };
                        valid.set(true);
                        ui.state.update(|m| match field {
                            Field::Width => m.invalid_width = false,
                            Field::Height => m.invalid_height = false,
                            _ => {}
                        });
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
                text(move || strings(ui).invalid_dimension)
                    .text_xs()
                    .text_color(move || theme().destructive)
                    .into_element()
            }
        }))
}
