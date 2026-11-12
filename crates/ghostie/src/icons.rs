//! Lucide SVGs for the desktop UI (ISC license in assets/icons).
use crate::palette::{palette, Palette};
use nsh_base::{theme, Theme};
use nsh_core::element::Image;
use nsh_core::prelude::*;
pub fn icon(name: &'static str, edge: f32, color: fn(Palette) -> u32) -> Image {
    let source = svg(name);
    image(move || {
        nsh_core::element::ImageSrc::svg_markup(
            &source.replace("currentColor", &format!("#{:06x}", color(palette()))),
        )
    })
    .w(px(edge))
    .h(px(edge))
    .flex_shrink_0()
}
/// An icon in a theme color, at the 16 point size of the type it sits next to.
pub fn theme_icon(name: &'static str, color: fn(&Theme) -> AdaptiveColor) -> Image {
    let source = svg(name);
    image(move || {
        let color = color(&theme());
        let color = if dark() { color.dark } else { color.light };
        nsh_core::element::ImageSrc::svg_markup(&source.replace("currentColor", &color.to_hex()))
    })
    .size_4()
    .flex_shrink_0()
}
fn svg(name: &'static str) -> &'static str {
    match name {
        "check" => include_str!("../assets/icons/check.svg"),
        "settings" => include_str!("../assets/icons/settings.svg"),
        "image-plus" => include_str!("../assets/icons/image-plus.svg"),
        "plus" => include_str!("../assets/icons/plus.svg"),
        "trash" => include_str!("../assets/icons/trash.svg"),
        "folder-open" => include_str!("../assets/icons/folder-open.svg"),
        "folder-output" => include_str!("../assets/icons/folder-output.svg"),
        "pencil" => include_str!("../assets/icons/pencil.svg"),
        "rotate-ccw" => include_str!("../assets/icons/rotate-ccw.svg"),
        "play" => include_str!("../assets/icons/play.svg"),
        "square" => include_str!("../assets/icons/square.svg"),
        "x" => include_str!("../assets/icons/x.svg"),
        "chevron-right" => include_str!("../assets/icons/chevron-right.svg"),
        "chevron-up" => include_str!("../assets/icons/chevron-up.svg"),
        "chevron-down" => include_str!("../assets/icons/chevron-down.svg"),
        "gauge" => include_str!("../assets/icons/gauge.svg"),
        "scaling" => include_str!("../assets/icons/scaling.svg"),
        "shield-check" => include_str!("../assets/icons/shield-check.svg"),
        "zap" => include_str!("../assets/icons/zap.svg"),
        "layers" => include_str!("../assets/icons/layers.svg"),
        "clock" => include_str!("../assets/icons/clock.svg"),
        "undo-2" => include_str!("../assets/icons/undo-2.svg"),
        "cpu" => include_str!("../assets/icons/cpu.svg"),
        "loader-circle" => include_str!("../assets/icons/loader-circle.svg"),
        "circle-check" => include_str!("../assets/icons/circle-check.svg"),
        "circle-alert" => include_str!("../assets/icons/circle-alert.svg"),
        "minus" => include_str!("../assets/icons/minus.svg"),
        "file-image" => include_str!("../assets/icons/file-image.svg"),
        "triangle-alert" => include_str!("../assets/icons/triangle-alert.svg"),
        "palette" => include_str!("../assets/icons/palette.svg"),
        "languages" => include_str!("../assets/icons/languages.svg"),
        "circle-question-mark" => include_str!("../assets/icons/circle-question-mark.svg"),
        "folder" => include_str!("../assets/icons/folder.svg"),
        "ellipsis" => include_str!("../assets/icons/ellipsis.svg"),
        _ => include_str!("../assets/icons/settings.svg"),
    }
}
