//! Optimization options and presets.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{current_locale, Locale};

pub const CONFIG_VERSION: u32 = 1;
pub const DEFAULT_PRESET_ID: &str = "default";

fn default_level() -> u8 {
    2
}
fn default_true() -> bool {
    true
}
fn default_suffix() -> String {
    "-min".into()
}
/// Missing quality fields deserialize as 0 and are migrated in `normalized`.
fn unset_quality() -> u8 {
    0
}
fn default_avif_threads() -> usize {
    2
}
fn is_false(value: &bool) -> bool {
    !*value
}

pub const DEFAULT_JPEG_QUALITY: u8 = 92;
pub const DEFAULT_WEBP_QUALITY: u8 = 82;
pub const DEFAULT_AVIF_QUALITY: u8 = 68;

/// Where finished files are written.
///
/// The custom directory is stored separately so toggling back to the original
/// folder does not forget the path the user picked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SaveMode {
    /// Next to the source. In-place paths overwrite via a temp file.
    #[default]
    Original,
    /// `custom_directory`, created on demand.
    Custom,
}

/// Container written for each file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutputFormat {
    #[default]
    Original,
    Png,
    Webp,
    Avif,
    Jpeg,
}

impl OutputFormat {
    pub fn label(self) -> &'static str {
        self.label_in(current_locale())
    }

    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Original => locale.pick("保持原格式", "Keep Original"),
            Self::Png => "PNG",
            Self::Webp => "WebP",
            Self::Avif => "AVIF",
            Self::Jpeg => "JPEG",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::Original,
            Self::Png,
            Self::Webp,
            Self::Avif,
            Self::Jpeg,
        ]
    }
}

/// Metadata stripping, mapped onto oxipng for PNG output.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StripMode {
    #[default]
    None,
    /// Drop metadata that does not affect pixels (text, timestamps, …).
    Safe,
    /// Drop metadata that does not affect display. Color information (ICC,
    /// sRGB, cICP, gAMA, cHRM) is kept, so wide-gamut photos do not shift.
    All,
}

impl StripMode {
    pub fn label(self) -> &'static str {
        self.label_in(current_locale())
    }

    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::None => locale.pick("保留", "None"),
            Self::Safe => locale.pick("安全", "Safe"),
            Self::All => locale.pick("全部", "All"),
        }
    }

    pub fn all() -> &'static [Self] {
        &[Self::None, Self::Safe, Self::All]
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InterlaceMode {
    #[default]
    Off,
    Adam7,
}

impl InterlaceMode {
    pub fn label(self) -> &'static str {
        self.label_in(current_locale())
    }

    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::Off => locale.pick("关闭", "Off"),
            Self::Adam7 => locale.pick("开启", "On"),
        }
    }
}

/// `Auto` resolves to the machine's available parallelism.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadSetting {
    #[default]
    Auto,
    Fixed(usize),
}

impl ThreadSetting {
    pub fn resolve(self) -> usize {
        match self {
            Self::Auto => std::thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(1),
            Self::Fixed(n) => n.clamp(1, 64),
        }
    }

    pub fn label(self) -> String {
        self.label_in(current_locale())
    }

    pub fn label_in(self, locale: Locale) -> String {
        match self {
            Self::Auto => match locale {
                Locale::ZhCn => format!("自动 ({})", self.resolve()),
                Locale::En => format!("Auto ({})", self.resolve()),
            },
            Self::Fixed(n) => n.to_string(),
        }
    }
}

/// How output pixel dimensions are constrained by `resize_width` and `resize_height`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResizeMode {
    /// Both edges are `0`: keep the source image's dimensions.
    KeepOriginal,
    /// Only width is set (`W × 0`): scale height proportionally.
    FitWidth(u32),
    /// Only height is set (`0 × H`): scale width proportionally.
    FitHeight(u32),
    /// Both width and height are set (`W × H`): exact pixel dimensions.
    Exact(u32, u32),
}

impl ResizeMode {
    pub const fn from_dimensions(width: u32, height: u32) -> Self {
        match (width, height) {
            (0, 0) => Self::KeepOriginal,
            (w, 0) => Self::FitWidth(w),
            (0, h) => Self::FitHeight(h),
            (w, h) => Self::Exact(w, h),
        }
    }

    /// Resolve output dimensions for a source image of `width × height`.
    pub fn target_size(self, width: u32, height: u32) -> (u32, u32) {
        if width == 0 || height == 0 {
            return (width.max(1), height.max(1));
        }
        match self {
            Self::KeepOriginal => (width, height),
            Self::FitHeight(th) => {
                let th = th.max(1);
                let nw =
                    ((width as u64 * th as u64) / height as u64).clamp(1, u32::MAX as u64) as u32;
                (nw, th)
            }
            Self::FitWidth(tw) => {
                let tw = tw.max(1);
                let nh =
                    ((height as u64 * tw as u64) / width as u64).clamp(1, u32::MAX as u64) as u32;
                (tw, nh)
            }
            Self::Exact(tw, th) => (tw.max(1), th.max(1)),
        }
    }
}

/// Every knob the window edits. Serialized inside each preset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OptimizeOptions {
    #[serde(default = "default_level")]
    pub compression_level: u8,
    pub save_mode: SaveMode,
    #[serde(default = "default_custom_directory")]
    pub custom_directory: String,
    pub add_subfolder: bool,
    pub subfolder_name: String,
    pub add_suffix: bool,
    #[serde(default = "default_suffix")]
    pub suffix: String,
    pub output_format: OutputFormat,
    /// JPEG output quality, 1–100. Only used when a JPEG is re-encoded.
    #[serde(default = "unset_quality")]
    pub jpeg_quality: u8,
    /// WebP output quality, 1–100.
    #[serde(default = "unset_quality")]
    pub webp_quality: u8,
    /// AVIF output quality, 1–100.
    #[serde(default = "unset_quality")]
    pub avif_quality: u8,
    pub resize_width: u32,
    pub resize_height: u32,
    /// Ignore a resize that would enlarge the image.
    #[serde(default = "default_true")]
    pub shrink_only: bool,
    pub strip: StripMode,
    pub interlace: InterlaceMode,
    pub zopfli: bool,
    pub optimize_alpha: bool,
    #[serde(default = "default_true")]
    pub preserve_timestamps: bool,
    #[serde(default = "default_true")]
    pub keep_original_if_bigger: bool,
    /// Replace a file already at the target path (other than the source itself).
    pub replace_existing: bool,
    pub threads: ThreadSetting,
    /// Threads per AVIF encode. Set by the batch runner, not saved.
    #[serde(skip, default = "default_avif_threads")]
    pub avif_threads: usize,
    /// Unknown option fields from newer config versions, preserved across saves.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Default for OptimizeOptions {
    fn default() -> Self {
        Self {
            compression_level: default_level(),
            save_mode: SaveMode::Original,
            custom_directory: default_custom_directory(),
            add_subfolder: false,
            subfolder_name: String::new(),
            add_suffix: true,
            suffix: default_suffix(),
            output_format: OutputFormat::Original,
            jpeg_quality: DEFAULT_JPEG_QUALITY,
            webp_quality: DEFAULT_WEBP_QUALITY,
            avif_quality: DEFAULT_AVIF_QUALITY,
            resize_width: 0,
            resize_height: 0,
            shrink_only: true,
            strip: StripMode::None,
            interlace: InterlaceMode::Off,
            zopfli: false,
            optimize_alpha: false,
            preserve_timestamps: true,
            keep_original_if_bigger: true,
            replace_existing: false,
            threads: ThreadSetting::Auto,
            avif_threads: default_avif_threads(),
            extra: serde_json::Map::new(),
        }
    }
}

impl OptimizeOptions {
    /// Clamp values that a hand-edited config might get wrong.
    pub fn normalized(mut self) -> Self {
        self.compression_level = self.compression_level.clamp(1, 6);
        // Configs from before quality had its own fields: keep the quality the
        // old level produced, so upgrading does not silently change output.
        if self.jpeg_quality == 0 {
            self.jpeg_quality = crate::legacy_jpeg_quality(self.compression_level);
        }
        if self.webp_quality == 0 {
            self.webp_quality = crate::legacy_webp_quality(self.compression_level);
        }
        if self.avif_quality == 0 {
            self.avif_quality = crate::legacy_avif_quality(self.compression_level);
        }
        self.jpeg_quality = self.jpeg_quality.clamp(1, 100);
        self.webp_quality = self.webp_quality.clamp(1, 100);
        self.avif_quality = self.avif_quality.clamp(1, 100);
        self.threads = match self.threads {
            ThreadSetting::Fixed(n) => ThreadSetting::Fixed(n.clamp(1, 64)),
            ThreadSetting::Auto => ThreadSetting::Auto,
        };
        self
    }

    /// Explicit resize mode encoded by `(resize_width, resize_height)`.
    pub const fn resize_mode(&self) -> ResizeMode {
        ResizeMode::from_dimensions(self.resize_width, self.resize_height)
    }

    /// The lossy encoding quality (1–100) for the active output format, or `None`
    /// when the format does not use a lossy quality slider (`Original`, `Png`).
    pub const fn active_quality(&self) -> Option<u8> {
        match self.output_format {
            OutputFormat::Jpeg => Some(self.jpeg_quality),
            OutputFormat::Webp => Some(self.webp_quality),
            OutputFormat::Avif => Some(self.avif_quality),
            OutputFormat::Original | OutputFormat::Png => None,
        }
    }

    /// Update the lossy encoding quality for the currently active output format.
    pub fn set_active_quality(&mut self, value: u8) {
        let clamped = value.clamp(1, 100);
        match self.output_format {
            OutputFormat::Jpeg => self.jpeg_quality = clamped,
            OutputFormat::Webp => self.webp_quality = clamped,
            OutputFormat::Avif => self.avif_quality = clamped,
            OutputFormat::Original | OutputFormat::Png => {}
        }
    }

    /// Validated subfolder name if `add_subfolder` is enabled and non-empty.
    pub fn effective_subfolder(&self) -> Option<String> {
        self.add_subfolder
            .then(|| crate::safe_subfolder(&self.subfolder_name))
            .flatten()
    }

    /// Validated filename suffix if `add_suffix` is enabled and non-empty.
    pub fn effective_suffix(&self) -> Option<String> {
        self.add_suffix
            .then(|| crate::safe_suffix(&self.suffix))
            .filter(|s| !s.is_empty())
    }

    /// Whether these options write to a separate folder, subfolder, or suffixed filename.
    pub fn saves_new_files(&self) -> bool {
        self.save_mode == SaveMode::Custom
            || self.effective_subfolder().is_some()
            || self.effective_suffix().is_some()
    }

    /// Whether these options can overwrite source files in place (saving to the
    /// source folder without a subfolder or filename suffix).
    pub fn overwrites_originals(&self) -> bool {
        !self.saves_new_files()
    }

    /// Shipped "网页" preset: resize for screens, lossless-or-lossy WebP, strip metadata.
    pub fn web() -> Self {
        Self {
            compression_level: 3,
            save_mode: SaveMode::Custom,
            custom_directory: default_custom_directory(),
            add_subfolder: true,
            subfolder_name: "web".into(),
            add_suffix: true,
            suffix: "-min".into(),
            output_format: OutputFormat::Webp,
            jpeg_quality: DEFAULT_JPEG_QUALITY,
            webp_quality: DEFAULT_WEBP_QUALITY,
            avif_quality: DEFAULT_AVIF_QUALITY,
            resize_width: 1920,
            resize_height: 0,
            shrink_only: true,
            strip: StripMode::All,
            interlace: InterlaceMode::Off,
            zopfli: false,
            optimize_alpha: true,
            preserve_timestamps: false,
            keep_original_if_bigger: true,
            replace_existing: false,
            threads: ThreadSetting::Auto,
            avif_threads: default_avif_threads(),
            extra: serde_json::Map::new(),
        }
    }

    /// Shipped "极限压缩" preset: highest oxipng level, Zopfli, strip. Keeps each
    /// file's format: forcing PNG would turn photos into much larger files.
    pub fn extreme() -> Self {
        Self {
            compression_level: 6,
            save_mode: SaveMode::Original,
            custom_directory: default_custom_directory(),
            add_subfolder: true,
            subfolder_name: "optimized".into(),
            add_suffix: false,
            suffix: "-min".into(),
            output_format: OutputFormat::Original,
            jpeg_quality: DEFAULT_JPEG_QUALITY,
            webp_quality: DEFAULT_WEBP_QUALITY,
            avif_quality: DEFAULT_AVIF_QUALITY,
            resize_width: 0,
            resize_height: 0,
            shrink_only: true,
            strip: StripMode::All,
            interlace: InterlaceMode::Off,
            zopfli: true,
            optimize_alpha: true,
            preserve_timestamps: true,
            keep_original_if_bigger: true,
            replace_existing: false,
            threads: ThreadSetting::Auto,
            avif_threads: default_avif_threads(),
            extra: serde_json::Map::new(),
        }
    }
}

/// Pictures/Compressed when the OS exposes a pictures directory.
pub fn default_custom_directory() -> String {
    let base = dirs::picture_dir()
        .or_else(dirs::home_dir)
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Compressed").to_string_lossy().into_owned()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    /// The built-in 默认 preset can be edited but not renamed or deleted.
    pub builtin: bool,
    /// True once the user explicitly renames a preset, preventing legacy
    /// shipped-name localization from overriding their chosen name.
    #[serde(default, skip_serializing_if = "is_false")]
    pub custom_name: bool,
    pub options: OptimizeOptions,
    /// Unknown preset fields from newer config versions, preserved across saves.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Preset {
    pub fn builtin_default() -> Self {
        Self {
            id: DEFAULT_PRESET_ID.into(),
            name: "均衡".into(),
            builtin: true,
            custom_name: false,
            options: OptimizeOptions::default(),
            extra: serde_json::Map::new(),
        }
    }

    pub fn web() -> Self {
        Self {
            id: "web".into(),
            name: "网页优化".into(),
            builtin: false,
            custom_name: false,
            options: OptimizeOptions::web(),
            extra: serde_json::Map::new(),
        }
    }

    pub fn extreme() -> Self {
        Self {
            id: "extreme".into(),
            name: "极限压缩".into(),
            builtin: false,
            custom_name: false,
            options: OptimizeOptions::extreme(),
            extra: serde_json::Map::new(),
        }
    }

    /// Reference options for one of the three built-in modes.
    pub fn reference_options_for_id(id: &str) -> Option<OptimizeOptions> {
        match id {
            DEFAULT_PRESET_ID => Some(OptimizeOptions::default()),
            "web" => Some(OptimizeOptions::web()),
            "extreme" => Some(OptimizeOptions::extreme()),
            _ => None,
        }
    }

    /// Display name localized for shipped presets unless renamed by the user.
    pub fn display_name(&self, locale: Locale) -> &str {
        if self.custom_name {
            return &self.name;
        }
        if self.id == DEFAULT_PRESET_ID
            && matches!(self.name.as_str(), "默认" | "Default" | "均衡" | "Balanced")
        {
            locale.pick("均衡", "Balanced")
        } else if self.id == "web"
            && matches!(
                self.name.as_str(),
                "网页" | "Web" | "网页用" | "For Web" | "网页优化"
            )
        {
            locale.pick("网页优化", "Web")
        } else if self.id == "extreme"
            && matches!(
                self.name.as_str(),
                "极限压缩" | "Extreme" | "最小体积" | "Smallest" | "Maximum"
            )
        {
            locale.pick("极限压缩", "Maximum")
        } else {
            &self.name
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_labels_and_preset_names_respect_locale_and_custom_renames() {
        assert_eq!(OutputFormat::Original.label_in(Locale::ZhCn), "保持原格式");
        assert_eq!(OutputFormat::Original.label_in(Locale::En), "Keep Original");
        assert_eq!(StripMode::None.label_in(Locale::ZhCn), "保留");
        assert_eq!(StripMode::None.label_in(Locale::En), "None");
        assert_eq!(StripMode::Safe.label_in(Locale::ZhCn), "安全");
        assert_eq!(StripMode::Safe.label_in(Locale::En), "Safe");
        assert_eq!(StripMode::All.label_in(Locale::ZhCn), "全部");
        assert_eq!(StripMode::All.label_in(Locale::En), "All");
        assert_eq!(InterlaceMode::Off.label_in(Locale::ZhCn), "关闭");
        assert_eq!(InterlaceMode::Off.label_in(Locale::En), "Off");
        assert!(ThreadSetting::Auto
            .label_in(Locale::ZhCn)
            .starts_with("自动 ("));
        assert!(ThreadSetting::Auto
            .label_in(Locale::En)
            .starts_with("Auto ("));

        let default_preset = Preset::builtin_default();
        assert_eq!(default_preset.display_name(Locale::ZhCn), "均衡");
        assert_eq!(default_preset.display_name(Locale::En), "Balanced");
        assert!(default_preset.options.add_suffix);
        assert_eq!(default_preset.options.suffix, "-min");

        let extreme = Preset::extreme();
        assert_eq!(extreme.display_name(Locale::ZhCn), "极限压缩");
        assert_eq!(extreme.display_name(Locale::En), "Maximum");

        let mut web = Preset::web();
        assert_eq!(web.display_name(Locale::ZhCn), "网页优化");
        assert_eq!(web.display_name(Locale::En), "Web");
        web.name = "My Web Preset".into();
        assert_eq!(web.display_name(Locale::ZhCn), "My Web Preset");
        assert_eq!(web.display_name(Locale::En), "My Web Preset");
    }
}
