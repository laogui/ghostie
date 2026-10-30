//! Colour palette for light and dark appearance.

use gpui_kit::WindowAppearance;

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub(super) bg: u32,
    pub(super) card: u32,
    pub(super) border: u32,
    pub(super) text: u32,
    pub(super) muted: u32,
    pub(super) accent: u32,
    pub(super) accent_hover: u32,
    pub(super) accent_soft: u32,
    pub(super) primary_disabled_bg: u32,
    pub(super) primary_disabled_text: u32,
    pub(super) drop_bg: u32,
    pub(super) drop_border: u32,
    pub(super) track: u32,
    pub(super) warn: u32,
    pub(super) danger: u32,
    pub(super) row_line: u32,
}

impl Palette {
    pub(super) fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x161918,
                card: 0x222624,
                border: 0x313633,
                text: 0xE7EBE6,
                muted: 0x9AA399,
                accent: 0x2DBA7B,
                accent_hover: 0x36CC89,
                accent_soft: 0x1A3328,
                primary_disabled_bg: 0x28302C,
                primary_disabled_text: 0x677069,
                drop_bg: 0x1C2420,
                drop_border: 0x3C4A42,
                track: 0x2C312E,
                warn: 0xE09A4A,
                danger: 0xF07178,
                row_line: 0x2A2F2C,
            }
        } else {
            Self {
                bg: 0xF4F5F2,
                card: 0xFFFFFF,
                border: 0xE4E7E2,
                text: 0x1C1F1C,
                muted: 0x7A827A,
                accent: 0x1F7A4D,
                accent_hover: 0x18633E,
                accent_soft: 0xE7F3EC,
                primary_disabled_bg: 0xE2E7E3,
                primary_disabled_text: 0x97A098,
                drop_bg: 0xF3F8F5,
                drop_border: 0xC5D5CC,
                track: 0xECEEEA,
                warn: 0xC4552A,
                danger: 0xC4473A,
                row_line: 0xEEF0EC,
            }
        }
    }
}

pub(super) fn is_dark(appearance: WindowAppearance) -> bool {
    matches!(
        appearance,
        WindowAppearance::Dark | WindowAppearance::VibrantDark
    )
}
