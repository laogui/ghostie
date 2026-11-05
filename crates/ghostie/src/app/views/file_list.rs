//! Drop zone and the list of queued images.

use ghostie_core::{format_bytes, Locale, OutcomeAction};
use gpui_kit::assets::IconName as AssetIcon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::{h_flex, v_flex, Disableable as _, Icon, IconName, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{div, img, px, relative, rgb, ObjectFit, SharedString, Window};

use crate::i18n::{
    drop_subtitle, file_list_header, reveal_label, row_meta_line, size_change_label, tr,
};

use crate::app::platform::reveal_in_file_manager;

use crate::app::theme::Palette;
use crate::app::{FileRow, GhostApp, RowStatus, PASTE_HINT};

impl GhostApp {
    pub(super) fn drop_zone(
        &self,
        _: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let strings = tr(self.locale);
        v_flex()
            .id("drop-zone")
            .flex_1()
            .min_h(px(210.))
            .rounded(px(16.))
            .border_1()
            .border_dashed()
            .border_color(rgb(palette.drop_border))
            .bg(rgb(palette.drop_bg))
            .items_center()
            .justify_center()
            .gap(px(8.))
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx)))
            .child(
                div()
                    .size(px(48.))
                    .rounded_full()
                    .bg(rgb(palette.card))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(rgb(palette.accent))
                    .child(Icon::new(AssetIcon::ImagePlus).with_size(px(22.))),
            )
            .child(
                div()
                    .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                    .child(strings.drop_title),
            )
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(palette.muted))
                    .child(drop_subtitle(self.locale, PASTE_HINT)),
            )
            .child(
                h_flex().gap(px(6.)).pt(px(4.)).children(
                    ["PNG", "JPEG", "WebP", "GIF", "TIFF"]
                        .into_iter()
                        .map(|label| {
                            div()
                                .px(px(8.))
                                .py(px(2.))
                                .rounded_full()
                                .bg(rgb(palette.card))
                                .border_1()
                                .border_color(rgb(palette.border))
                                .text_xs()
                                .text_color(rgb(palette.muted))
                                .child(label)
                        }),
                ),
            )
    }

    pub(super) fn file_list(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
        palette: &Palette,
    ) -> impl IntoElement {
        let locale = self.locale;
        let strings = tr(locale);
        let progress = self.overall();
        let processed = self.processed_count();
        let running = self.running;
        let header = file_list_header(locale, running, processed, self.files.len());
        let header = if running {
            format!("{header} · {}%", (progress * 100.).floor() as u32)
        } else {
            header
        };
        v_flex()
            .flex_1()
            .min_h(px(180.))
            .rounded(px(14.))
            .border_1()
            .border_color(rgb(palette.border))
            .bg(rgb(palette.card))
            .overflow_hidden()
            .child(
                h_flex()
                    .px(px(12.))
                    .h(px(36.))
                    .justify_between()
                    .items_center()
                    .border_b_1()
                    .border_color(rgb(palette.row_line))
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui_kit::FontWeight::MEDIUM)
                            .child(header),
                    )
                    .child(
                        h_flex()
                            .gap(px(6.))
                            .child(
                                Button::new("add-more")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label(strings.add_files)
                                    .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx))),
                            )
                            .child(
                                Button::new("paste")
                                    .ghost()
                                    .xsmall()
                                    .label(strings.paste)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.paste_clipboard(window, cx);
                                    })),
                            ),
                    ),
            )
            .when(running, |el| {
                el.child(
                    div()
                        .h(px(6.))
                        .flex_shrink_0()
                        .w_full()
                        .bg(rgb(palette.track))
                        .child(div().h_full().w(relative(progress)).bg(rgb(palette.accent))),
                )
            })
            .child(
                div()
                    .id("file-rows")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .children(
                        self.files
                            .iter()
                            .map(|file| self.file_row(file, running, palette, locale, cx)),
                    ),
            )
            .child(
                div()
                    .id("drop-more-slot")
                    .py(px(8.))
                    .text_xs()
                    .text_center()
                    .text_color(rgb(palette.muted))
                    .cursor_pointer()
                    .hover(|style| style.text_color(rgb(palette.accent)))
                    .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx)))
                    .child(strings.drop_more_hint),
            )
    }

    pub(super) fn file_row(
        &self,
        file: &FileRow,
        batch_running: bool,
        palette: &Palette,
        locale: Locale,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let strings = tr(locale);
        let id = file.id;
        let running = matches!(file.status, RowStatus::Running { .. });
        let bg = if running {
            palette.accent_soft
        } else {
            palette.card
        };
        let dims = match (file.width, file.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => format!("{w}×{h}"),
            _ => {
                if file.format_label.is_empty() {
                    strings.reading_dims.into()
                } else {
                    file.format_label.to_string()
                }
            }
        };
        let original = file
            .original_size
            .map(format_bytes)
            .unwrap_or_else(|| "…".into());
        let (right, detail) = match &file.status {
            RowStatus::Running { shown } => (
                format!(
                    "{} {}%",
                    strings.status_running,
                    (shown.clamp(0.0, 0.99) * 100.).floor() as u32
                ),
                None,
            ),
            RowStatus::Done {
                new_size, action, ..
            } => {
                let detail = match action {
                    OutcomeAction::Copied => Some(strings.status_copied.into()),
                    OutcomeAction::NotSmallerUntouched => {
                        Some(strings.status_not_smaller_untouched.into())
                    }
                    OutcomeAction::NotSmallerCopied => {
                        Some(strings.status_not_smaller_copied.into())
                    }
                    OutcomeAction::Optimized
                    | OutcomeAction::Converted
                    | OutcomeAction::Resized => file
                        .original_size
                        .map(|size| size_change_label(locale, size, *new_size)),
                };
                (format!("{original} → {}", format_bytes(*new_size)), detail)
            }
            RowStatus::Failed { message } => (strings.status_failed.into(), Some(message.clone())),
            RowStatus::Cancelled => (strings.status_cancelled.into(), None),
            RowStatus::Pending => (strings.status_pending.into(), None),
            RowStatus::Probing => (strings.status_probing.into(), None),
        };
        v_flex()
            .id(SharedString::from(format!("file-row-{id}")))
            .px(px(12.))
            .py(px(8.))
            .bg(rgb(bg))
            .border_b_1()
            .border_color(rgb(palette.row_line))
            .gap(px(6.))
            .child(
                h_flex()
                    .gap(px(10.))
                    .items_center()
                    .child(thumb(file, palette))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().text_sm().truncate().child(file.name.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(palette.muted))
                                    .child(row_meta_line(locale, &dims, &original)),
                            ),
                    )
                    .child(
                        v_flex()
                            .items_end()
                            .gap(px(2.))
                            .max_w(relative(0.5))
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(gpui_kit::FontWeight::MEDIUM)
                                    .child(right),
                            )
                            .when_some(detail, |el, detail| {
                                el.child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(
                                            if matches!(file.status, RowStatus::Failed { .. }) {
                                                palette.danger
                                            } else if matches!(
                                                file.status,
                                                RowStatus::Done {
                                                    action: OutcomeAction::Optimized
                                                        | OutcomeAction::Converted
                                                        | OutcomeAction::Resized,
                                                    ..
                                                }
                                            ) {
                                                palette.accent
                                            } else {
                                                palette.muted
                                            },
                                        ))
                                        .child(detail),
                                )
                            }),
                    )
                    .when_some(
                        match &file.status {
                            RowStatus::Done { output, .. } => Some(output.clone()),
                            _ => None,
                        },
                        |el, output| {
                            el.child(
                                Button::new(SharedString::from(format!("reveal-{id}")))
                                    .ghost()
                                    .xsmall()
                                    .icon(AssetIcon::FolderOpen)
                                    .tooltip(reveal_label(locale))
                                    .on_click(cx.listener(move |_, _, _, _| {
                                        reveal_in_file_manager(&output);
                                    })),
                            )
                        },
                    )
                    .child(status_mark(&file.status, palette))
                    .when(!batch_running, |el| {
                        el.child(
                            Button::new(SharedString::from(format!("remove-{id}")))
                                .ghost()
                                .xsmall()
                                .icon(AssetIcon::X)
                                .tooltip(strings.remove_file_tooltip)
                                .disabled(batch_running)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_file(id, cx);
                                })),
                        )
                    }),
            )
            .when(running, |el| {
                let RowStatus::Running { shown } = file.status else {
                    return el;
                };
                el.child(
                    div()
                        .ml(px(46.))
                        .h(px(4.))
                        .rounded_full()
                        .overflow_hidden()
                        .bg(rgb(palette.track))
                        .child(
                            div()
                                .h_full()
                                .w(relative(shown.clamp(0.0, 0.99)))
                                .bg(rgb(palette.accent)),
                        ),
                )
            })
    }
}

pub(super) fn thumb(file: &FileRow, palette: &Palette) -> gpui_kit::AnyElement {
    if let Some(path) = &file.thumb {
        img(path.as_path())
            .size(px(36.))
            .rounded(px(8.))
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    } else {
        let color = match file.format_label.as_ref() {
            "JPEG" => 0xE08A3C,
            "WebP" => 0x3C7CA8,
            "GIF" => 0x8A6BB8,
            "BMP" => 0x7D8480,
            "TIFF" => 0x3C8A86,
            "AVIF" => 0xC45A78,
            _ => palette.accent,
        };
        div()
            .size(px(36.))
            .rounded(px(8.))
            .bg(rgb(color))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(0xFFFFFF))
            .text_xs()
            .child(if file.format_label.is_empty() {
                "IMG".to_string()
            } else {
                file.format_label.chars().take(3).collect::<String>()
            })
            .into_any_element()
    }
}

pub(super) fn status_mark(status: &RowStatus, palette: &Palette) -> impl IntoElement {
    let (icon, color) = match status {
        RowStatus::Done { kept: true, .. } => (IconName::Minus, palette.muted),
        RowStatus::Done { kept: false, .. } => (IconName::CircleCheck, palette.accent),
        RowStatus::Failed { .. } => (IconName::CircleAlert, palette.danger),
        RowStatus::Cancelled => (IconName::Minus, palette.muted),
        RowStatus::Running { .. } => (IconName::LoaderCircle, palette.accent),
        RowStatus::Pending | RowStatus::Probing => (IconName::Minus, palette.muted),
    };
    let mark = if matches!(status, RowStatus::Running { .. }) {
        Spinner::new()
            .icon(IconName::LoaderCircle)
            .small()
            .color(rgb(color).into())
            .ease(|delta| delta)
            .into_any_element()
    } else {
        Icon::new(icon)
            .small()
            .text_color(rgb(color))
            .into_any_element()
    };
    div()
        .w(px(18.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .child(mark)
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{Render, TestAppContext};

    struct StatusHost(RowStatus);

    impl Render for StatusHost {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            status_mark(&self.0, &Palette::new(false))
        }
    }

    #[gpui_kit::test]
    fn active_status_requests_animation_frames_without_progress_events(cx: &mut TestAppContext) {
        let window = cx.open_window(gpui_kit::size(px(100.), px(100.)), |_, _| {
            StatusHost(RowStatus::Running { shown: 0.18 })
        });
        cx.run_until_parked();
        assert!(
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap()
                > 0
        );
        window
            .update(cx, |view, _, cx| {
                view.0 = RowStatus::Pending;
                cx.notify();
            })
            .unwrap();
        cx.run_until_parked();
        // Drain the callback left by the final spinning frame, then draw idle.
        window
            .update(cx, |_, window, cx| {
                window.simulate_next_frame(cx);
            })
            .unwrap();
        cx.run_until_parked();
        assert_eq!(
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap(),
            0
        );
    }

    #[gpui_kit::test]
    fn active_status_respects_reduced_motion(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let window = cx.open_window(gpui_kit::size(px(100.), px(100.)), |_, _| {
            StatusHost(RowStatus::Running { shown: 0.18 })
        });
        cx.run_until_parked();
        assert_eq!(
            window
                .update(cx, |_, window, cx| window.simulate_next_frame(cx))
                .unwrap(),
            0
        );
    }
}
