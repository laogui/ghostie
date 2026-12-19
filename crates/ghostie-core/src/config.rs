//! The app config (active preset, theme, language, presets) and its JSON file on disk.

use std::collections::HashSet;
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
    /// Unknown top-level fields from newer config versions, preserved across saves.
    #[serde(flatten, default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub extra: serde_json::Map<String, serde_json::Value>,
    /// Non-empty when an existing config file failed to load (e.g. unreadable permissions).
    /// Saving is refused while this is set so factory defaults never overwrite user presets.
    #[serde(skip)]
    pub load_error: Option<String>,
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
            extra: serde_json::Map::new(),
            load_error: None,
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
        if !self
            .presets
            .iter()
            .any(|p| p.id.trim() == DEFAULT_PRESET_ID)
        {
            self.presets.insert(0, Preset::builtin_default());
        }
        let mut reserved: HashSet<String> = self
            .presets
            .iter()
            .map(|p| p.id.trim())
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
            .collect();
        let mut seen: HashSet<String> = HashSet::new();
        for preset in &mut self.presets {
            let trimmed = preset.id.trim().to_owned();
            let unique_id = if !trimmed.is_empty() && seen.insert(trimmed.clone()) {
                trimmed
            } else {
                let (base, start) = if trimmed.is_empty() {
                    ("preset", 1usize)
                } else {
                    (trimmed.as_str(), 2usize)
                };
                let mut n = start;
                loop {
                    let candidate = format!("{base}-{n}");
                    if !reserved.contains(&candidate) && seen.insert(candidate.clone()) {
                        reserved.insert(candidate.clone());
                        break candidate;
                    }
                    n += 1;
                }
            };
            preset.id = unique_id;
            preset.builtin = preset.id == DEFAULT_PRESET_ID;
            preset.options = preset.options.clone().normalized();
            if preset.name.trim().is_empty() {
                preset.name = if preset.builtin {
                    "均衡".into()
                } else {
                    "未命名".into()
                };
            }
        }
        if !self.presets.iter().any(|p| p.id == self.active_preset_id) {
            self.active_preset_id = DEFAULT_PRESET_ID.into();
        }
        if self.version < CONFIG_VERSION {
            self.version = CONFIG_VERSION;
        }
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

fn backup_broken_config(path: &Path) -> Result<PathBuf, std::io::Error> {
    // Keep the unreadable file instead of overwriting the user's
    // presets with factory defaults on the next save.
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    let mut backup = path.with_extension(format!("json.broken-{ts}"));
    let mut seq = 1u32;
    while backup.exists() {
        backup = path.with_extension(format!("json.broken-{ts}-{seq}"));
        seq += 1;
    }
    fs::rename(path, &backup)?;
    Ok(backup)
}

pub const FUTURE_CONFIG: &str = "Configuration was created by a newer version of Ghostie";

pub fn load_config_from(path: &Path) -> AppConfig {
    let mut config = match fs::read(path) {
        Ok(bytes) => {
            // Inspect the version before decoding fields whose types may have changed.
            #[derive(Deserialize)]
            struct Header {
                version: u64,
            }
            if let Ok(header) = serde_json::from_slice::<Header>(&bytes) {
                if header.version > u64::from(CONFIG_VERSION) {
                    let backup = path.with_extension(format!("json.v{}.bak", header.version));
                    if !backup.exists() {
                        let _ = crate::atomic_write_mode(&backup, &bytes, false);
                    }
                    let mut config = serde_json::from_slice::<AppConfig>(&bytes)
                        .unwrap_or_else(|_| AppConfig::fresh());
                    config.load_error = Some(FUTURE_CONFIG.into());
                    config.normalize();
                    return config;
                }
            }
            match serde_json::from_slice::<AppConfig>(&bytes).ok() {
                Some(config) => config,
                None => {
                    let mut fresh = AppConfig::fresh();
                    if let Err(err) = backup_broken_config(path) {
                        fresh.load_error = Some(err.to_string());
                    }
                    fresh
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => AppConfig::fresh(),
        Err(err) => {
            let mut fresh = AppConfig::fresh();
            fresh.load_error = Some(err.to_string());
            fresh
        }
    };
    config.normalize();
    config
}

pub fn save_config(config: &AppConfig) -> Result<(), Error> {
    save_config_to(config, &config_file_path())
}

pub fn save_config_to(config: &AppConfig, path: &Path) -> Result<(), Error> {
    if let Some(ref reason) = config.load_error {
        return Err(Error::ConfigReadOnly(reason.clone()));
    }
    if config.version > CONFIG_VERSION {
        return Err(Error::ConfigReadOnly(FUTURE_CONFIG.into()));
    }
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

    #[test]
    fn non_utf8_config_file_is_backed_up_not_overwritten() {
        let dir = std::env::temp_dir().join(format!("ghostie-cfg-nonutf8-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let raw = b"\xff\xfe{\x00";
        fs::write(&path, raw).unwrap();

        let loaded = load_config_from(&path);
        assert_eq!(loaded.presets.len(), 3);
        let backups: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains("broken"))
            .collect();
        assert_eq!(backups.len(), 1, "non-UTF-8 config must be backed up");
        assert_eq!(fs::read(backups[0].path()).unwrap(), raw);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn future_version_config_is_not_downgraded_and_keeps_unknown_fields() {
        let dir = std::env::temp_dir().join(format!("ghostie-cfg-future-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let future_json = r#"{
            "version": 2,
            "active_preset_id": "default",
            "theme": "dark",
            "future_flag": true,
            "presets": [{
                "id": "default",
                "name": "均衡",
                "builtin": true,
                "options": { "compression_level": 3 }
            }]
        }"#;
        fs::write(&path, future_json).unwrap();

        let loaded = load_config_from(&path);
        assert_eq!(
            loaded.version, 2,
            "must not downgrade version > CONFIG_VERSION"
        );
        assert!(matches!(
            save_config_to(&loaded, &path),
            Err(Error::ConfigReadOnly(_))
        ));

        let saved_val: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(saved_val["version"], 2);
        assert_eq!(saved_val["future_flag"], true);
        let backup = dir.join("config.json.v2.bak");
        assert!(backup.exists(), "future-version backup should be preserved");
        assert_eq!(fs::read_to_string(&backup).unwrap(), future_json);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_repairs_duplicate_empty_ids_and_spurious_builtin_flags() {
        let json = r#"{
            "version": 1,
            "active_preset_id": "web",
            "theme": "system",
            "presets": [
                { "id": "default", "name": "均衡", "builtin": false, "options": {} },
                { "id": "default", "name": "Duplicate Default", "builtin": true, "options": {} },
                { "id": "web", "name": "Web A", "builtin": false, "options": {} },
                { "id": "web", "name": "Web B", "builtin": false, "options": {} },
                { "id": "", "name": "Empty Id", "builtin": false, "options": {} },
                { "id": "custom", "name": "Locked Custom", "builtin": true, "options": {} }
            ]
        }"#;
        let mut config: AppConfig = serde_json::from_str(json).unwrap();
        config.normalize();

        let ids: Vec<&str> = config.presets.iter().map(|p| p.id.as_str()).collect();
        let unique: std::collections::HashSet<&str> = ids.iter().copied().collect();
        assert_eq!(
            unique.len(),
            ids.len(),
            "preset IDs must be unique: {ids:?}"
        );
        assert!(
            ids.iter().all(|id| !id.trim().is_empty()),
            "preset IDs must be non-empty: {ids:?}"
        );
        let builtins: Vec<&str> = config
            .presets
            .iter()
            .filter(|p| p.builtin)
            .map(|p| p.id.as_str())
            .collect();
        assert_eq!(
            builtins,
            vec![DEFAULT_PRESET_ID],
            "only the single default preset may be marked builtin"
        );
    }
}
