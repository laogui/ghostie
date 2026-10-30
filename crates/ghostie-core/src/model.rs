//! Presets, optimization options, and the on-disk config.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{current_locale, LanguagePreference, Locale};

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
    /// Drop every ancillary chunk. Re-encoded formats drop metadata too.
    All,
}

impl StripMode {
    pub fn label(self) -> &'static str {
        self.label_in(current_locale())
    }

    pub fn label_in(self, locale: Locale) -> &'static str {
        match self {
            Self::None => locale.pick("保留", "Keep"),
            Self::Safe => locale.pick("常规", "Safe"),
            Self::All => locale.pick("彻底", "All"),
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
    pub resize_width: u32,
    pub resize_height: u32,
    pub strip: StripMode,
    pub interlace: InterlaceMode,
    pub zopfli: bool,
    pub optimize_alpha: bool,
    #[serde(default = "default_true")]
    pub preserve_timestamps: bool,
    #[serde(default = "default_true")]
    pub keep_original_if_bigger: bool,
    pub threads: ThreadSetting,
}

impl Default for OptimizeOptions {
    fn default() -> Self {
        Self {
            compression_level: default_level(),
            save_mode: SaveMode::Original,
            custom_directory: default_custom_directory(),
            add_subfolder: false,
            subfolder_name: String::new(),
            add_suffix: false,
            suffix: default_suffix(),
            output_format: OutputFormat::Original,
            resize_width: 0,
            resize_height: 0,
            strip: StripMode::None,
            interlace: InterlaceMode::Off,
            zopfli: false,
            optimize_alpha: false,
            preserve_timestamps: true,
            keep_original_if_bigger: true,
            threads: ThreadSetting::Auto,
        }
    }
}

impl OptimizeOptions {
    /// Clamp values that a hand-edited config might get wrong.
    pub fn normalized(mut self) -> Self {
        self.compression_level = self.compression_level.clamp(1, 6);
        self.threads = match self.threads {
            ThreadSetting::Fixed(n) => ThreadSetting::Fixed(n.clamp(1, 64)),
            ThreadSetting::Auto => ThreadSetting::Auto,
        };
        self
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
            resize_width: 1920,
            resize_height: 0,
            strip: StripMode::All,
            interlace: InterlaceMode::Off,
            zopfli: false,
            optimize_alpha: true,
            preserve_timestamps: false,
            keep_original_if_bigger: true,
            threads: ThreadSetting::Auto,
        }
    }

    /// Shipped "极限压缩" preset: highest oxipng level, Zopfli, strip, PNG output.
    pub fn extreme() -> Self {
        Self {
            compression_level: 6,
            save_mode: SaveMode::Original,
            custom_directory: default_custom_directory(),
            add_subfolder: true,
            subfolder_name: "optimized".into(),
            add_suffix: false,
            suffix: "-min".into(),
            output_format: OutputFormat::Png,
            resize_width: 0,
            resize_height: 0,
            strip: StripMode::All,
            interlace: InterlaceMode::Off,
            zopfli: true,
            optimize_alpha: true,
            preserve_timestamps: true,
            keep_original_if_bigger: true,
            threads: ThreadSetting::Auto,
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
    pub options: OptimizeOptions,
}

impl Preset {
    pub fn builtin_default() -> Self {
        Self {
            id: DEFAULT_PRESET_ID.into(),
            name: "默认".into(),
            builtin: true,
            options: OptimizeOptions::default(),
        }
    }

    pub fn web() -> Self {
        Self {
            id: "web".into(),
            name: "网页".into(),
            builtin: false,
            options: OptimizeOptions::web(),
        }
    }

    pub fn extreme() -> Self {
        Self {
            id: "extreme".into(),
            name: "极限压缩".into(),
            builtin: false,
            options: OptimizeOptions::extreme(),
        }
    }

    /// Display name localized for shipped presets unless renamed by the user.
    pub fn display_name(&self, locale: Locale) -> &str {
        if self.id == DEFAULT_PRESET_ID && matches!(self.name.as_str(), "默认" | "Default") {
            locale.pick("默认", "Default")
        } else if self.id == "web" && matches!(self.name.as_str(), "网页" | "Web") {
            locale.pick("网页", "Web")
        } else if self.id == "extreme" && matches!(self.name.as_str(), "极限压缩" | "Extreme") {
            locale.pick("极限压缩", "Extreme")
        } else {
            &self.name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfig {
    pub version: u32,
    pub active_preset_id: String,
    pub theme: ThemePreference,
    #[serde(default)]
    pub language: LanguagePreference,
    pub presets: Vec<Preset>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::fresh()
    }
}

impl AppConfig {
    pub fn fresh() -> Self {
        Self {
            version: CONFIG_VERSION,
            active_preset_id: DEFAULT_PRESET_ID.into(),
            theme: ThemePreference::System,
            language: LanguagePreference::System,
            presets: vec![Preset::builtin_default(), Preset::web(), Preset::extreme()],
        }
    }

    pub fn active(&self) -> &Preset {
        self.presets
            .iter()
            .find(|p| p.id == self.active_preset_id)
            .or_else(|| self.presets.iter().find(|p| p.builtin))
            .unwrap_or(&self.presets[0])
    }

    pub fn active_mut(&mut self) -> &mut Preset {
        let id = self.active_preset_id.clone();
        if let Some(index) = self.presets.iter().position(|p| p.id == id) {
            return &mut self.presets[index];
        }
        if let Some(index) = self.presets.iter().position(|p| p.builtin) {
            self.active_preset_id = self.presets[index].id.clone();
            return &mut self.presets[index];
        }
        self.presets.insert(0, Preset::builtin_default());
        self.active_preset_id = DEFAULT_PRESET_ID.into();
        &mut self.presets[0]
    }

    /// Make sure 默认 still exists and ids/levels are usable after a hand edit.
    pub fn normalize(&mut self) {
        if !self.presets.iter().any(|p| p.id == DEFAULT_PRESET_ID) {
            self.presets.insert(0, Preset::builtin_default());
        }
        for preset in &mut self.presets {
            if preset.id == DEFAULT_PRESET_ID {
                preset.builtin = true;
                if preset.name.trim().is_empty() {
                    preset.name = "默认".into();
                }
            }
            preset.options = preset.options.clone().normalized();
            if preset.name.trim().is_empty() {
                preset.name = "未命名".into();
            }
        }
        if !self.presets.iter().any(|p| p.id == self.active_preset_id) {
            self.active_preset_id = DEFAULT_PRESET_ID.into();
        }
        self.version = CONFIG_VERSION;
    }
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("ghostie")
}

pub fn config_file_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn load_config() -> AppConfig {
    load_config_from(&config_file_path())
}

pub fn load_config_from(path: &Path) -> AppConfig {
    let mut config = match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<AppConfig>(&text).unwrap_or_else(|_| AppConfig::fresh()),
        Err(_) => AppConfig::fresh(),
    };
    config.normalize();
    config
}

pub fn save_config(config: &AppConfig) -> Result<(), Error> {
    save_config_to(config, &config_file_path())
}

pub fn save_config_to(config: &AppConfig, path: &Path) -> Result<(), Error> {
    let json = serde_json::to_vec_pretty(config).map_err(|err| Error::Config(err.to_string()))?;
    crate::atomic_write(path, &json)
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    Io(#[from] std::io::Error),
    Image(#[from] image::ImageError),
    Png(#[from] oxipng::PngError),
    UnsupportedFormat,
    MissingOutputDir,
    Config(String),
    Message(String),
}

impl Error {
    pub fn localized_message(&self, locale: Locale) -> String {
        match self {
            Self::Io(err) => match locale {
                Locale::ZhCn => format!("文件读写失败，请检查文件是否存在或有权限访问（{err}）"),
                Locale::En => format!("Could not read or write file ({err})"),
            },
            Self::Image(err) => match locale {
                Locale::ZhCn => format!("无法读取或处理这张图片，文件可能已损坏（{err}）"),
                Locale::En => format!("Could not process this image; the file may be corrupted ({err})"),
            },
            Self::Png(err) => match locale {
                Locale::ZhCn => format!("PNG 压缩失败（{err}）"),
                Locale::En => format!("PNG optimization failed ({err})"),
            },
            Self::UnsupportedFormat => locale
                .pick(
                    "暂不支持这种图片格式",
                    "This image format is not supported",
                )
                .into(),
            Self::MissingOutputDir => locale
                .pick(
                    "请先选择一个用于保存图片的文件夹",
                    "Please choose a folder to save your images first",
                )
                .into(),
            Self::Config(err) => match locale {
                Locale::ZhCn => format!("设置保存失败（{err}）"),
                Locale::En => format!("Could not save settings ({err})"),
            },
            Self::Message(msg) => msg.clone(),
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.localized_message(current_locale()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_through_json() {
        let config = AppConfig::fresh();
        let json = serde_json::to_string_pretty(&config).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, back);
        assert!(back.presets.iter().any(|p| p.name == "默认" && p.builtin));
        assert!(back.presets.iter().any(|p| p.name == "网页" && !p.builtin));
        assert!(back
            .presets
            .iter()
            .any(|p| p.name == "极限压缩" && !p.builtin));
        assert_eq!(back.active().options.compression_level, 2);
        assert_eq!(back.presets[1].options.output_format, OutputFormat::Webp);
        assert!(back.presets[2].options.zopfli);
    }

    #[test]
    fn partial_config_fills_defaults_and_keeps_builtin() {
        let json = r#"{
            "version": 1,
            "active_preset_id": "missing",
            "theme": "dark",
            "presets": [{
                "id": "default",
                "name": "默认",
                "builtin": false,
                "options": { "compression_level": 9, "zopfli": true }
            }]
        }"#;
        let mut config: AppConfig = serde_json::from_str(json).unwrap();
        config.normalize();
        assert!(config.active().builtin);
        assert_eq!(config.active_preset_id, DEFAULT_PRESET_ID);
        assert_eq!(config.active().options.compression_level, 6);
        assert!(config.active().options.zopfli);
        assert!(config.active().options.preserve_timestamps);
        assert_eq!(config.active().options.suffix, "-min");
        assert_eq!(config.theme, ThemePreference::Dark);
    }

    #[test]
    fn save_and_load_config_file() {
        let dir = std::env::temp_dir().join(format!("ghostie-cfg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let mut config = AppConfig::fresh();
        config.active_mut().options.compression_level = 4;
        config.active_preset_id = "web".into();
        save_config_to(&config, &path).unwrap();
        let loaded = load_config_from(&path);
        assert_eq!(loaded.active_preset_id, "web");
        assert_eq!(
            loaded
                .presets
                .iter()
                .find(|p| p.id == "default")
                .unwrap()
                .options
                .compression_level,
            4
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn localized_labels_and_preset_names_respect_locale_and_custom_renames() {
        assert_eq!(OutputFormat::Original.label_in(Locale::ZhCn), "保持原格式");
        assert_eq!(OutputFormat::Original.label_in(Locale::En), "Keep Original");
        assert_eq!(StripMode::None.label_in(Locale::ZhCn), "保留");
        assert_eq!(StripMode::None.label_in(Locale::En), "Keep");
        assert_eq!(InterlaceMode::Off.label_in(Locale::ZhCn), "关闭");
        assert_eq!(InterlaceMode::Off.label_in(Locale::En), "Off");
        assert!(ThreadSetting::Auto.label_in(Locale::ZhCn).starts_with("自动 ("));
        assert!(ThreadSetting::Auto.label_in(Locale::En).starts_with("Auto ("));

        let default_preset = Preset::builtin_default();
        assert_eq!(default_preset.display_name(Locale::ZhCn), "默认");
        assert_eq!(default_preset.display_name(Locale::En), "Default");

        let mut web = Preset::web();
        assert_eq!(web.display_name(Locale::ZhCn), "网页");
        assert_eq!(web.display_name(Locale::En), "Web");
        web.name = "My Web Preset".into();
        assert_eq!(web.display_name(Locale::ZhCn), "My Web Preset");
        assert_eq!(web.display_name(Locale::En), "My Web Preset");
    }
}
