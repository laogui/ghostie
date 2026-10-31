//! The app config (active preset, theme, language, presets) and its JSON file on disk.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{
    Error, LanguagePreference, Preset, ThemePreference, CONFIG_VERSION, DEFAULT_PRESET_ID,
};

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
            presets: vec![Preset::builtin_default(), Preset::extreme(), Preset::web()],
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
                    preset.name = "均衡".into();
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
        Ok(text) => match serde_json::from_str::<AppConfig>(&text) {
            Ok(config) => config,
            Err(_) => {
                // Keep the unreadable file instead of overwriting the user's
                // presets with factory defaults on the next save.
                let backup = path.with_extension(format!(
                    "json.broken-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or_default()
                ));
                let _ = fs::rename(path, backup);
                AppConfig::fresh()
            }
        },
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::OutputFormat;

    #[test]
    fn presets_round_trip_through_json() {
        let config = AppConfig::fresh();
        let json = serde_json::to_string_pretty(&config).unwrap();
        let back: AppConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(config, back);
        assert!(back.presets.iter().any(|p| p.name == "均衡" && p.builtin));
        assert!(back
            .presets
            .iter()
            .any(|p| p.name == "极限压缩" && !p.builtin));
        assert!(back
            .presets
            .iter()
            .any(|p| p.name == "网页优化" && !p.builtin));
        assert_eq!(back.active().options.compression_level, 2);
        assert!(back.active().options.add_suffix);
        assert_eq!(back.active().options.suffix, "-min");
        assert!(back.presets[1].options.zopfli);
        assert_eq!(back.presets[2].options.output_format, OutputFormat::Webp);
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
    fn unreadable_config_is_backed_up_not_lost() {
        let dir = std::env::temp_dir().join(format!("ghostie-cfg-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        fs::write(&path, b"{ not json").unwrap();
        let loaded = load_config_from(&path);
        assert_eq!(loaded.presets.len(), 3);
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("broken"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(backups[0].path()).unwrap(), b"{ not json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_configs_keep_the_quality_their_level_produced() {
        let json = r#"{
            "version": 1,
            "active_preset_id": "default",
            "theme": "system",
            "presets": [{
                "id": "default",
                "name": "均衡",
                "builtin": true,
                "options": { "compression_level": 4 }
            }]
        }"#;
        let mut config: AppConfig = serde_json::from_str(json).unwrap();
        config.normalize();
        let opts = &config.active().options;
        assert_eq!(
            (opts.jpeg_quality, opts.webp_quality, opts.avif_quality),
            (84, 76, 60)
        );
        assert!(opts.shrink_only);
        assert!(!opts.replace_existing);
        let fresh = AppConfig::fresh();
        let opts = &fresh.active().options;
        assert_eq!(
            (opts.jpeg_quality, opts.webp_quality, opts.avif_quality),
            (92, 82, 68)
        );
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
}
