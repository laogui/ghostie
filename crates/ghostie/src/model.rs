//! UI-independent application state and output/preset rules.
use crate::i18n;
use ghostie_core::{
    AppConfig, BatchItem, JobEvent, Locale, OptimizeOptions, OptimizeOutcome, OutputFormat, Preset,
    DEFAULT_PRESET_ID,
};
use std::{
    collections::{HashMap, HashSet},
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverwriteRisk {
    None,
    SameFormat,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeKind {
    #[default]
    General,
    SaveSettingsFailed,
    MissingOutputDir,
}

#[derive(Clone)]
pub struct Model {
    pub config: AppConfig,
    pub rows: Vec<Row>,
    row_index: HashMap<u64, usize>,
    batch_ids: HashSet<u64>,
    pub next_id: u64,
    pub paste_serial: u64,
    pub importing: usize,
    pub running: bool,
    pub stopping: bool,
    pub dialog: bool,
    pub pending_overwrite: bool,
    pub menu_open: bool,
    pub started: Option<Instant>,
    pub cancel: Arc<AtomicBool>,
    pub message: String,
    pub error: bool,
    pub notice_kind: NoticeKind,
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
            row_index: HashMap::new(),
            batch_ids: HashSet::new(),
            next_id: 1,
            paste_serial: 0,
            importing: 0,
            running: false,
            stopping: false,
            dialog: false,
            pending_overwrite: false,
            menu_open: false,
            started: None,
            cancel: Arc::new(AtomicBool::new(false)),
            message: String::new(),
            error: false,
            notice_kind: NoticeKind::General,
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

    pub fn options(&self) -> &OptimizeOptions {
        &self.config.active().options
    }

    pub fn row(&self, id: u64) -> Option<&Row> {
        if let Some(&idx) = self.row_index.get(&id) {
            if let Some(row) = self.rows.get(idx) {
                if row.id == id {
                    return Some(row);
                }
            }
        }
        self.rows.iter().find(|r| r.id == id)
    }

    pub fn row_mut(&mut self, id: u64) -> Option<&mut Row> {
        if let Some(&idx) = self.row_index.get(&id) {
            if self.rows.get(idx).is_some_and(|r| r.id == id) {
                return self.rows.get_mut(idx);
            }
        }
        self.rows.iter_mut().find(|r| r.id == id)
    }

    pub fn remove_row(&mut self, id: u64) -> Option<Row> {
        let idx = self
            .row_index
            .get(&id)
            .copied()
            .filter(|&i| self.rows.get(i).is_some_and(|r| r.id == id))
            .or_else(|| self.rows.iter().position(|r| r.id == id))?;
        let removed = self.rows.remove(idx);
        self.row_index.remove(&id);
        for (offset, row) in self.rows[idx..].iter().enumerate() {
            self.row_index.insert(row.id, idx + offset);
        }
        self.batch_ids.remove(&id);
        Some(removed)
    }

    pub fn clear_rows(&mut self) {
        self.rows.clear();
        self.row_index.clear();
        self.batch_ids.clear();
    }

    pub fn all_finished(&self) -> bool {
        !self.rows.is_empty()
            && !self.running
            && self
                .rows
                .iter()
                .all(|r| matches!(r.status, Status::Done(_)))
    }

    pub fn primary_disabled(&self) -> bool {
        if self.running {
            self.dialog || self.stopping
        } else {
            self.rows.is_empty() || self.importing > 0 || self.dialog
        }
    }

    pub fn can_recompress(&self) -> bool {
        self.all_finished()
            && self.rows.iter().any(|row| {
                matches!(
                    &row.status,
                    Status::Done(out) if !ghostie_core::paths_equal(&out.output, &row.path)
                )
            })
    }

    pub fn processed_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|r| {
                matches!(
                    r.status,
                    Status::Done(_) | Status::Failed(_) | Status::Cancelled
                )
            })
            .count()
    }

    pub fn actionable_count(&self) -> usize {
        let pending_or_probing = self
            .rows
            .iter()
            .filter(|r| matches!(r.status, Status::Pending | Status::Probing))
            .count();
        if pending_or_probing > 0 {
            pending_or_probing
        } else {
            self.rows
                .iter()
                .filter(|r| matches!(r.status, Status::Cancelled | Status::Failed(_)))
                .count()
        }
    }

    pub fn overall_progress(&self) -> f32 {
        if self.rows.is_empty() {
            return 0.0;
        }
        self.rows
            .iter()
            .map(|r| match r.status {
                Status::Running(p) => p.clamp(0.0, 0.99),
                Status::Done(_) | Status::Failed(_) | Status::Cancelled => 1.0,
                Status::Probing | Status::Pending => 0.0,
            })
            .sum::<f32>()
            / self.rows.len() as f32
    }

    pub fn summary(&self) -> (String, Option<String>) {
        let locale = self.locale();
        if self.rows.is_empty() {
            return (i18n::tr(locale).empty_summary.into(), None);
        }
        if self.running && self.stopping {
            return (i18n::tr(locale).stopping_banner.into(), None);
        }
        let processed = self.processed_count();
        if processed == 0 && !self.running {
            return (
                i18n::pending_summary_text(
                    locale,
                    self.rows.len(),
                    self.rows.iter().map(|r| r.original_size).sum(),
                ),
                None,
            );
        }
        let (mut succeeded, mut failed, mut cancelled, mut before, mut after) =
            (0usize, 0usize, 0usize, 0u64, 0u64);
        for r in &self.rows {
            match &r.status {
                Status::Done(o) => {
                    succeeded += 1;
                    before += o.original_size;
                    after += o.new_size;
                }
                Status::Failed(_) => failed += 1,
                Status::Cancelled => cancelled += 1,
                _ => {}
            }
        }
        (
            i18n::summary_text(
                locale,
                i18n::BatchSummary {
                    running: self.running,
                    succeeded,
                    failed,
                    cancelled,
                    total: self.rows.len(),
                    original: before,
                    produced: after,
                },
            ),
            (before > 0).then(|| i18n::size_change_label(locale, before, after)),
        )
    }

    pub fn changed(&mut self) {
        self.revision += 1;
    }

    pub fn notice(&mut self, message: String, error: bool) {
        self.notice_with_kind(message, error, NoticeKind::General);
    }

    pub fn notice_with_kind(&mut self, message: String, error: bool, kind: NoticeKind) {
        self.message = message;
        self.error = error;
        self.notice_kind = kind;
    }

    pub fn clear_notice(&mut self) {
        self.message.clear();
        self.error = false;
        self.notice_kind = NoticeKind::General;
    }

    pub fn clear_notice_if(&mut self, kind: NoticeKind) {
        if self.notice_kind == kind {
            self.clear_notice();
        }
    }

    pub fn clear_missing_output_dir_notice_if_resolved(&mut self) {
        if self.notice_kind == NoticeKind::MissingOutputDir
            && (self.options().save_mode != ghostie_core::SaveMode::Custom
                || !self.options().custom_directory.trim().is_empty())
        {
            self.clear_notice();
        }
    }

    pub fn next_paste_serial(&mut self) -> u64 {
        self.paste_serial += 1;
        self.paste_serial
    }

    pub fn accept(&mut self, paths: Vec<PathBuf>) -> Vec<(u64, PathBuf)> {
        let mut existing: HashSet<PathBuf> = self.rows.iter().map(|r| r.path.clone()).collect();
        let mut fresh = vec![];
        for path in paths {
            if !existing.insert(path.clone()) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            let idx = self.rows.len();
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
            self.row_index.insert(id, idx);
            fresh.push((id, path));
        }
        fresh
    }

    pub fn event(&mut self, event: JobEvent) -> Option<Row> {
        let (id, status) = match event {
            JobEvent::Progress { id, progress } => (id, Status::Running(progress.clamp(0.0, 1.0))),
            JobEvent::Finished { id, outcome } => (id, Status::Done(outcome)),
            JobEvent::Failed { id, message } => (id, Status::Failed(message)),
            JobEvent::Cancelled { id } => (id, Status::Cancelled),
        };
        let row = self.row_mut(id)?;
        row.status = status;
        Some(row.clone())
    }

    pub fn disconnected(&mut self) -> Vec<u64> {
        let message = i18n::tr(self.locale()).worker_interrupted.to_owned();
        let stopping = self.stopping;
        let check_all = self.batch_ids.is_empty();
        let batch_ids = std::mem::take(&mut self.batch_ids);
        let mut changed_ids = Vec::new();
        for row in &mut self.rows {
            match row.status {
                Status::Running(_) => {
                    row.status = Status::Failed(message.clone());
                    changed_ids.push(row.id);
                }
                Status::Pending if check_all || batch_ids.contains(&row.id) => {
                    row.status = if stopping {
                        Status::Cancelled
                    } else {
                        Status::Failed(message.clone())
                    };
                    changed_ids.push(row.id);
                }
                _ => {}
            }
        }
        self.running = false;
        self.stopping = false;
        changed_ids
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

    /// Compute candidate batch items without mutating row statuses or outputs.
    pub fn candidate_items(&self, rerun: bool) -> Vec<BatchItem> {
        let pending = self.has_pending();
        let failed = self.has_retry();
        self.rows
            .iter()
            .filter_map(|row| {
                let eligible = match &row.status {
                    Status::Pending => true,
                    Status::Failed(_) | Status::Cancelled => !pending,
                    Status::Done(out) => {
                        rerun
                            && !pending
                            && !failed
                            && !ghostie_core::paths_equal(&out.output, &row.path)
                    }
                    _ => false,
                };
                if !eligible {
                    return None;
                }
                let replace_ok = match &row.status {
                    Status::Done(out) => Some(out.output.clone()),
                    _ => row.previous_output.clone(),
                };
                Some(BatchItem {
                    id: row.id,
                    path: row.path.clone(),
                    replace_ok,
                })
            })
            .collect()
    }

    /// Prepare eligible rows for execution, keeping queued items in `Status::Pending`
    /// until a worker actually picks them up and emits `JobEvent::Progress`.
    pub fn batch_items(&mut self, rerun: bool) -> Vec<BatchItem> {
        let pending = self.has_pending();
        let failed = self.has_retry();
        let items: Vec<BatchItem> = self
            .rows
            .iter_mut()
            .filter_map(|row| {
                let eligible = match &row.status {
                    Status::Pending => true,
                    Status::Failed(_) | Status::Cancelled => !pending,
                    Status::Done(out) => {
                        rerun
                            && !pending
                            && !failed
                            && !ghostie_core::paths_equal(&out.output, &row.path)
                    }
                    _ => false,
                };
                if !eligible {
                    return None;
                }
                if let Status::Done(out) = &row.status {
                    row.previous_output = Some(out.output.clone());
                }
                row.status = Status::Pending;
                Some(BatchItem {
                    id: row.id,
                    path: row.path.clone(),
                    replace_ok: row.previous_output.clone(),
                })
            })
            .collect();
        self.batch_ids = items.iter().map(|i| i.id).collect();
        items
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
        let name = i18n::tr(self.locale()).default_new_preset_name.to_owned();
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

pub fn overwrite_risk(options: &OptimizeOptions) -> OverwriteRisk {
    if options.saves_new_files() {
        OverwriteRisk::None
    } else if options.output_format == OutputFormat::Original {
        OverwriteRisk::All
    } else {
        OverwriteRisk::SameFormat
    }
}

pub fn would_overwrite(options: &OptimizeOptions) -> bool {
    overwrite_risk(options) == OverwriteRisk::All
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
