//! UI-independent application state and output/preset rules.
use ghostie_core::{
    AppConfig, BatchItem, JobEvent, Locale, OptimizeOptions, OptimizeOutcome, OutputFormat, Preset,
    SaveMode, DEFAULT_PRESET_ID,
};
use std::{
    path::PathBuf,
    sync::{atomic::AtomicBool, Arc},
    time::Instant,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Probing,
    Pending,
    Running(f32),
    Done(OptimizeOutcome),
    Failed(String),
    Cancelled,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: u64,
    pub path: PathBuf,
    pub status: Status,
    pub original_size: u64,
    pub dimensions: Option<(u32, u32)>,
    pub format: String,
    pub thumbnail: Option<String>,
    pub previous_output: Option<PathBuf>,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Section {
    #[default]
    Compression,
    General,
}
#[derive(Clone)]
pub struct Model {
    pub config: AppConfig,
    pub rows: Vec<Row>,
    pub next_id: u64,
    pub importing: usize,
    pub running: bool,
    pub stopping: bool,
    pub dialog: bool,
    pub menu_open: bool,
    pub started: Option<Instant>,
    pub cancel: Arc<AtomicBool>,
    pub message: String,
    pub error: bool,
    pub settings: bool,
    pub section: Section,
    pub advanced: bool,
    pub widget_epoch: u64,
    pub editing_preset: Option<String>,
    pub revision: u64,
    pub saved_revision: u64,
}
impl Model {
    pub fn new(mut config: AppConfig) -> Self {
        config.normalize();
        Self {
            config,
            rows: vec![],
            next_id: 1,
            importing: 0,
            running: false,
            stopping: false,
            dialog: false,
            menu_open: false,
            started: None,
            cancel: Arc::new(AtomicBool::new(false)),
            message: String::new(),
            error: false,
            settings: false,
            section: Section::Compression,
            advanced: false,
            widget_epoch: 0,
            editing_preset: None,
            revision: 0,
            saved_revision: 0,
        }
    }
    pub fn locale(&self) -> Locale {
        self.config.language.resolve()
    }
    pub fn label(&self, zh: &str, en: &str) -> String {
        self.locale().pick(zh, en).to_owned()
    }
    pub fn options(&self) -> &OptimizeOptions {
        &self.config.active().options
    }
    pub fn all_finished(&self) -> bool {
        !self.rows.is_empty()
            && !self.running
            && self
                .rows
                .iter()
                .all(|r| matches!(r.status, Status::Done(_) | Status::Failed(_)))
    }
    pub fn changed(&mut self) {
        self.revision += 1;
    }
    pub fn notice(&mut self, message: String, error: bool) {
        self.message = message;
        self.error = error;
    }
    pub fn accept(&mut self, paths: Vec<PathBuf>) -> Vec<(u64, PathBuf)> {
        let mut fresh = vec![];
        for path in paths {
            if self.rows.iter().any(|r| r.path == path) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            self.rows.push(Row {
                id,
                path: path.clone(),
                status: Status::Probing,
                original_size: 0,
                dimensions: None,
                format: String::new(),
                thumbnail: None,
                previous_output: None,
            });
            fresh.push((id, path));
        }
        fresh
    }
    pub fn event(&mut self, event: JobEvent) {
        let (id, status) = match event {
            JobEvent::Progress { id, progress } => (id, Status::Running(progress.clamp(0.0, 1.0))),
            JobEvent::Finished { id, outcome } => (id, Status::Done(outcome)),
            JobEvent::Failed { id, message } => (id, Status::Failed(message)),
            JobEvent::Cancelled { id } => (id, Status::Cancelled),
        };
        if let Some(row) = self.rows.iter_mut().find(|r| r.id == id) {
            row.status = status;
        }
    }
    pub fn disconnected(&mut self) {
        let message = self.label("任务意外中断，请重试", "Task interrupted. Please retry.");
        for row in &mut self.rows {
            if matches!(row.status, Status::Running(_)) {
                row.status = Status::Failed(message.clone());
            }
        }
        self.running = false;
        self.stopping = false;
    }
    pub fn has_pending(&self) -> bool {
        self.rows
            .iter()
            .any(|r| matches!(r.status, Status::Pending))
    }
    pub fn has_retry(&self) -> bool {
        self.rows
            .iter()
            .any(|r| matches!(r.status, Status::Failed(_) | Status::Cancelled))
    }
    pub fn output(&self) -> Option<PathBuf> {
        self.rows.iter().find_map(|r| match &r.status {
            Status::Done(o) => Some(o.output.clone()),
            _ => None,
        })
    }
    pub fn batch_items(&mut self, rerun: bool) -> Vec<BatchItem> {
        let pending = self.has_pending();
        let failed = self.has_retry();
        self.rows
            .iter_mut()
            .filter_map(|row| {
                let eligible = match &row.status {
                    Status::Pending => true,
                    Status::Failed(_) | Status::Cancelled => !pending,
                    Status::Done(out) => rerun && !pending && !failed && out.output != row.path,
                    _ => false,
                };
                if !eligible {
                    return None;
                }
                if let Status::Done(out) = &row.status {
                    row.previous_output = Some(out.output.clone());
                }
                row.status = Status::Running(0.0);
                Some(BatchItem {
                    id: row.id,
                    path: row.path.clone(),
                    replace_ok: row.previous_output.clone(),
                })
            })
            .collect()
    }
    pub fn add_preset(&mut self) -> String {
        let mut serial = self.next_id;
        let id = loop {
            let id = format!("p{}-{serial}", unique_millis());
            if !self.config.presets.iter().any(|p| p.id == id) {
                break id;
            }
            serial += 1;
        };
        let name = self.label("新预设", "New preset");
        self.config.presets.push(Preset {
            id: id.clone(),
            name,
            builtin: false,
            options: self.options().clone(),
        });
        self.config.active_preset_id = id.clone();
        self.changed();
        id
    }
    pub fn rename(&mut self, id: &str, name: &str) {
        let name = name.trim();
        if name.is_empty() {
            return;
        }
        if let Some(p) = self
            .config
            .presets
            .iter_mut()
            .find(|p| p.id == id && !p.builtin)
        {
            p.name = name.into();
            self.changed();
        }
    }
    pub fn delete_preset(&mut self, id: &str) {
        if self.config.presets.iter().any(|p| p.id == id && p.builtin) {
            return;
        }
        self.config.presets.retain(|p| p.id != id);
        if self.config.active_preset_id == id {
            self.config.active_preset_id = DEFAULT_PRESET_ID.into();
        }
        self.config.normalize();
        self.changed();
    }
    pub fn reset(&mut self, id: &str) {
        if let Some(p) = self.config.presets.iter_mut().find(|p| p.id == id) {
            p.options = Preset::reference_options_for_id(id).unwrap_or_default();
            self.changed();
        }
    }
}
pub fn would_overwrite(options: &OptimizeOptions) -> bool {
    !(options.save_mode == SaveMode::Custom
        || (options.add_subfolder
            && ghostie_core::safe_subfolder(&options.subfolder_name).is_some())
        || (options.add_suffix && !ghostie_core::safe_suffix(&options.suffix).is_empty())
        || options.output_format != OutputFormat::Original)
}
pub fn restore_safe_suffix(options: &mut OptimizeOptions) {
    options.add_suffix = true;
    if ghostie_core::safe_suffix(&options.suffix).is_empty() {
        options.suffix = "-min".into();
    }
}
pub fn dimension(value: &str) -> Option<u32> {
    if value.is_empty() {
        Some(0)
    } else if value.len() <= 6 && value.bytes().all(|c| c.is_ascii_digit()) {
        value.parse().ok()
    } else {
        None
    }
}
pub fn unique_millis() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}
