//! Ghostie's green on a warm gray ramp. Surfaces stay neutral; the accent
//! marks a choice or a finished size, and text on a dark accent fill is ink.
use nsh_core::prelude::dark;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub bg: u32,
    pub card: u32,
    pub border: u32,
    pub text: u32,
    pub muted: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub accent_hover: u32,
    pub accent_soft: u32,
    pub primary_disabled_bg: u32,
    pub primary_disabled_text: u32,
    pub drop_bg: u32,
    pub drop_border: u32,
    pub track: u32,
    pub warn: u32,
    pub danger: u32,
    pub row_line: u32,
}

impl Palette {
    pub const fn new(dark: bool) -> Self {
        if dark {
            Self {
                bg: 0x161918,
                card: 0x222624,
                border: 0x313633,
                text: 0xE7EBE6,
                muted: 0x9AA399,
                accent: 0x2DBA7B,
                on_accent: 0x161918,
                accent_hover: 0x36CC89,
                accent_soft: 0x1A3328,
                primary_disabled_bg: 0x28302C,
                primary_disabled_text: 0xB4BDB3,
                drop_bg: 0x1C2420,
                drop_border: 0x3C4A42,
                track: 0x3A413C,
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
                on_accent: 0xFFFFFF,
                accent_hover: 0x18633E,
                accent_soft: 0xE7F3EC,
                primary_disabled_bg: 0xE2E7E3,
                primary_disabled_text: 0x5C665C,
                drop_bg: 0xF3F8F5,
                drop_border: 0xC5D5CC,
                track: 0xD7DDD6,
                warn: 0xC4552A,
                danger: 0xC4473A,
                row_line: 0xEEF0EC,
            }
        }
    }
}

pub fn palette() -> Palette {
    Palette::new(dark())
}

/// Ink for a label drawn on the accent fill. The dark accent is too bright
/// for white type.
pub fn on_accent() -> u32 {
    palette().on_accent
}
