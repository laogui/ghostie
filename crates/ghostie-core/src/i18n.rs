//! Locale detection, language preference, and process-wide active locale.

use std::sync::atomic::{AtomicU8, Ordering};

use serde::{Deserialize, Serialize};

const LOCALE_ZH_CN: u8 = 0;
const LOCALE_EN: u8 = 1;

static CURRENT_LOCALE: AtomicU8 = AtomicU8::new(LOCALE_ZH_CN);

/// Supported UI and pipeline display locales.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Locale {
    #[default]
    ZhCn,
    En,
}

impl Locale {
    pub fn code(self) -> &'static str {
        match self {
            Self::ZhCn => "zh-CN",
            Self::En => "en",
        }
    }

    pub fn is_zh(self) -> bool {
        matches!(self, Self::ZhCn)
    }

    /// Parse a BCP-47 or POSIX locale tag (e.g. `"zh-CN"`, `"zh_Hans_CN.UTF-8"`, `"en_US"`).
    pub fn from_tag(tag: &str) -> Self {
        let trimmed = tag.trim();
        let primary = trimmed
            .split(['-', '_', '.', '@'])
            .next()
            .unwrap_or_default();
        if primary.eq_ignore_ascii_case("zh") {
            Self::ZhCn
        } else {
            Self::En
        }
    }

    pub fn pick<'a>(self, zh: &'a str, en: &'a str) -> &'a str {
        match self {
            Self::ZhCn => zh,
            Self::En => en,
        }
    }

    fn to_u8(self) -> u8 {
        match self {
            Self::ZhCn => LOCALE_ZH_CN,
            Self::En => LOCALE_EN,
        }
    }

    fn from_u8(val: u8) -> Self {
        match val {
            LOCALE_EN => Self::En,
            _ => Self::ZhCn,
        }
    }
}

/// User-facing language setting persisted in `config.json`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LanguagePreference {
    #[default]
    System,
    #[serde(alias = "zh-CN", alias = "zh")]
    ZhCn,
    #[serde(alias = "en-US")]
    En,
}

impl LanguagePreference {
    pub fn resolve(self) -> Locale {
        match self {
            Self::System => detect_system_locale(),
            Self::ZhCn => Locale::ZhCn,
            Self::En => Locale::En,
        }
    }
}

/// Detect the host operating system's preferred locale.
pub fn detect_system_locale() -> Locale {
    if let Some(tag) = sys_locale::get_locale() {
        return Locale::from_tag(&tag);
    }
    for var in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(val) = std::env::var(var) {
            if !val.trim().is_empty()
                && !val.eq_ignore_ascii_case("C")
                && !val.eq_ignore_ascii_case("POSIX")
            {
                return Locale::from_tag(&val);
            }
        }
    }
    Locale::En
}

/// Set the active process-wide locale used by default label and error formatters.
pub fn set_current_locale(locale: Locale) {
    CURRENT_LOCALE.store(locale.to_u8(), Ordering::Relaxed);
}

/// Read the active process-wide locale.
pub fn current_locale() -> Locale {
    Locale::from_u8(CURRENT_LOCALE.load(Ordering::Relaxed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_common_locale_tags() {
        for zh in ["zh", "zh-CN", "zh_CN.UTF-8", "zh-Hans-CN", "ZH_TW"] {
            assert_eq!(Locale::from_tag(zh), Locale::ZhCn, "tag: {zh}");
        }
        for en in ["en", "en-US", "en_GB.UTF-8", "ja-JP", "fr-FR", ""] {
            assert_eq!(Locale::from_tag(en), Locale::En, "tag: {en}");
        }
    }
}
