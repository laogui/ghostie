//! UI-independent application state and output/preset rules.
use crate::i18n;
use ghostie_core::{
    AppConfig, BatchItem, JobEvent, Locale, OptimizeOptions, OptimizeOutcome, OutputFingerprint,
    OutputFormat, Preset, SaveMode, DEFAULT_PRESET_ID,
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
    canonical_path: PathBuf,
    pub status: Status,
    pub original_size: u64,
    pub dimensions: Option<(u32, u32)>,
    pub format: String,
    pub thumbnail: Option<String>,
    pub previous_output: Option<OutputFingerprint>,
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
    CustomMayOverwrite,
    SameFormat,
    All,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoticeKind {
    #[default]
    General,
    SaveSettingsFailed,
    MissingOutputDir,
    ConfigLoadFailed,
    DuplicatePresetName,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notice {
    NoSupportedImages,
    AlreadyInList,
    PermissionDeniedImport,
    PartialPermissionDenied,
    ClipboardEmpty,
    ClipboardImageTooLarge,
    ClipboardReadFailed(String),
    SelectOutputDirFirst,
    SettingsWriterClosed,
    SaveSettingsFailed(String),
    ConfigLoadFailed(String),
    OverwriteCancelled,
    InvalidDimensionReverted,
    DuplicatePresetName(String),
    Raw { message: String, error: bool },
}

impl Notice {
    pub fn is_error(&self) -> bool {
        match self {
            Self::PermissionDeniedImport
            | Self::ClipboardEmpty
            | Self::ClipboardImageTooLarge
            | Self::ClipboardReadFailed(_)
            | Self::SelectOutputDirFirst
            | Self::SettingsWriterClosed
            | Self::SaveSettingsFailed(_)
            | Self::ConfigLoadFailed(_)
            | Self::DuplicatePresetName(_) => true,
            Self::NoSupportedImages
            | Self::AlreadyInList
            | Self::PartialPermissionDenied
            | Self::OverwriteCancelled
            | Self::InvalidDimensionReverted => false,
            Self::Raw { error, .. } => *error,
        }
    }

    pub fn kind(&self) -> NoticeKind {
        match self {
            Self::SaveSettingsFailed(_) => NoticeKind::SaveSettingsFailed,
            Self::SelectOutputDirFirst => NoticeKind::MissingOutputDir,
            Self::ConfigLoadFailed(_) => NoticeKind::ConfigLoadFailed,
            Self::DuplicatePresetName(_) => NoticeKind::DuplicatePresetName,
            _ => NoticeKind::General,
        }
    }

    pub fn render(&self, locale: Locale) -> String {
        let s = i18n::tr(locale);
        match self {
            Self::NoSupportedImages => s.no_supported_images.into(),
            Self::AlreadyInList => s.already_in_list.into(),
            Self::PermissionDeniedImport => s.permission_denied_import.into(),
            Self::PartialPermissionDenied => s.partial_permission_denied_import.into(),
            Self::ClipboardEmpty => s.clipboard_empty.into(),
            Self::ClipboardImageTooLarge => s.clipboard_image_too_large.into(),
            Self::ClipboardReadFailed(err) => i18n::clipboard_read_failed(locale, err),
            Self::SelectOutputDirFirst => s.select_output_dir_first.into(),
            Self::SettingsWriterClosed => s.settings_writer_closed.into(),
            Self::SaveSettingsFailed(err) => i18n::save_settings_failed(locale, err),
            Self::ConfigLoadFailed(err) => i18n::config_load_failed(locale, err),
            Self::OverwriteCancelled => s.overwrite_cancelled_notice.into(),
            Self::InvalidDimensionReverted => s.invalid_dimension_reverted.into(),
            Self::DuplicatePresetName(name) => i18n::duplicate_preset_name(locale, name),
            Self::Raw { message, .. } => message.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameOutcome {
    Renamed,
    Empty,
    Duplicate,
    NotFound,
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
    pub notice_state: Option<Notice>,
    pub message: String,
    pub error: bool,
    pub notice_kind: NoticeKind,
    pub settings: bool,
    pub section: Section,
    pub advanced: bool,
    pub widget_epoch: u64,
    pub editing_preset: Option<String>,
    pub invalid_width: bool,
    pub invalid_height: bool,
    pub dim_snapshot: (u32, u32),
    pub revision: u64,
    pub saved_revision: u64,
}

impl Model {
    pub fn new(mut config: AppConfig) -> Self {
        config.normalize();
        let initial_notice = config.load_error.clone().map(Notice::ConfigLoadFailed);
        let locale = config.language.resolve();
        let (message, error, notice_kind) = match &initial_notice {
            Some(n) => (n.render(locale), n.is_error(), n.kind()),
            None => (String::new(), false, NoticeKind::General),
        };
        let dim_snapshot = {
            let opts = &config.active().options;
            (opts.resize_width, opts.resize_height)
        };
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
            notice_state: initial_notice,
            message,
            error,
            notice_kind,
            settings: false,
            section: Section::Compression,
            advanced: false,
            widget_epoch: 0,
            editing_preset: None,
            invalid_width: false,
            invalid_height: false,
            dim_snapshot,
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
        if self.running && !self.batch_ids.is_empty() {
            return self
                .rows
                .iter()
                .filter(|r| {
                    self.batch_ids.contains(&r.id)
                        && matches!(
                            r.status,
                            Status::Done(_) | Status::Failed(_) | Status::Cancelled
                        )
                })
                .count();
        }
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

    pub fn batch_total(&self) -> usize {
        if self.running && !self.batch_ids.is_empty() {
            let count = self
                .rows
                .iter()
                .filter(|r| self.batch_ids.contains(&r.id))
                .count();
            if count > 0 {
                return count;
            }
        }
        self.rows.len()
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
        let scoped = self.running && !self.batch_ids.is_empty();
        let (mut sum, mut count) = (0.0f32, 0usize);
        for r in &self.rows {
            if scoped && !self.batch_ids.contains(&r.id) {
                continue;
            }
            count += 1;
            sum += match r.status {
                Status::Running(p) => p.clamp(0.0, 0.99),
                Status::Done(_) | Status::Failed(_) | Status::Cancelled => 1.0,
                Status::Probing | Status::Pending => 0.0,
            };
        }
        if count == 0 {
            0.0
        } else {
            sum / count as f32
        }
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
        let scoped = self.running && !self.batch_ids.is_empty();
        let (mut succeeded, mut failed, mut cancelled, mut before, mut after) =
            (0usize, 0usize, 0usize, 0u64, 0u64);
        for r in &self.rows {
            if scoped && !self.batch_ids.contains(&r.id) {
                continue;
            }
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
                    total: self.batch_total(),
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

    pub fn set_notice(&mut self, notice: Notice) {
        let locale = self.locale();
        self.message = notice.render(locale);
        self.error = notice.is_error();
        self.notice_kind = notice.kind();
        self.notice_state = Some(notice);
    }

    pub fn notice_text(&self, locale: Locale) -> (String, bool) {
        match &self.notice_state {
            Some(notice) => (notice.render(locale), notice.is_error()),
            None => (String::new(), false),
        }
    }

    pub fn has_notice(&self) -> bool {
        self.notice_state.is_some()
    }

    pub fn notice(&mut self, message: String, error: bool) {
        self.set_notice(Notice::Raw { message, error });
    }

    pub fn clear_notice(&mut self) {
        self.notice_state = None;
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

    pub fn snapshot_dimensions(&mut self) {
        let opts = self.options();
        self.dim_snapshot = (opts.resize_width, opts.resize_height);
        self.invalid_width = false;
        self.invalid_height = false;
    }

    pub fn revert_invalid_dimensions(&mut self) -> bool {
        if !self.invalid_width && !self.invalid_height {
            return false;
        }
        let (w, h) = self.dim_snapshot;
        let opts = &mut self.config.active_mut().options;
        if self.invalid_width {
            opts.resize_width = w;
        }
        if self.invalid_height {
            opts.resize_height = h;
        }
        self.invalid_width = false;
        self.invalid_height = false;
        self.widget_epoch += 1;
        self.set_notice(Notice::InvalidDimensionReverted);
        self.changed();
        true
    }

    pub fn next_paste_serial(&mut self) -> u64 {
        self.paste_serial += 1;
        self.paste_serial
    }

    pub fn import_keys(paths: Vec<PathBuf>) -> Vec<(PathBuf, PathBuf)> {
        paths
            .into_iter()
            .map(|path| {
                let key = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
                (path, key)
            })
            .collect()
    }

    #[cfg(test)]
    pub fn accept(&mut self, paths: Vec<PathBuf>) -> Vec<(u64, PathBuf)> {
        self.accept_keyed(Self::import_keys(paths))
    }

    pub fn accept_keyed(&mut self, paths: Vec<(PathBuf, PathBuf)>) -> Vec<(u64, PathBuf)> {
        let mut existing: HashSet<PathBuf> =
            self.rows.iter().map(|r| r.canonical_path.clone()).collect();
        let mut fresh = vec![];
        for (path, key) in paths {
            if !existing.insert(key.clone()) {
                continue;
            }
            let id = self.next_id;
            self.next_id += 1;
            let idx = self.rows.len();
            self.rows.push(Row {
                id,
                path: path.clone(),
                canonical_path: key,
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
        match event {
            JobEvent::Progress { id, progress } => {
                let row = self.row_mut(id)?;
                row.status = Status::Running(progress.clamp(0.0, 1.0));
                Some(row.clone())
            }
            JobEvent::Finished { id, outcome } => {
                let row = self.row_mut(id)?;
                row.original_size = outcome.original_size;
                if outcome.source_width > 0 && outcome.source_height > 0 {
                    row.dimensions = Some((outcome.source_width, outcome.source_height));
                }
                row.status = Status::Done(outcome);
                Some(row.clone())
            }
            JobEvent::Failed { id, message } => {
                let row = self.row_mut(id)?;
                row.status = Status::Failed(message);
                Some(row.clone())
            }
            JobEvent::Cancelled { id } => {
                let row = self.row_mut(id)?;
                row.status = Status::Cancelled;
                Some(row.clone())
            }
        }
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
        let protected_sources: Arc<[PathBuf]> = self
            .rows
            .iter()
            .map(|r| r.path.clone())
            .collect::<Vec<_>>()
            .into();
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
                    Status::Done(out) => out.output_fingerprint.clone(),
                    _ => row.previous_output.clone(),
                };
                let mut item = BatchItem::new(row.id, row.path.clone());
                item.replace_ok = replace_ok;
                item.protected_sources = protected_sources.clone();
                Some(item)
            })
            .collect()
    }

    pub fn begin_batch(&mut self, items: &[BatchItem]) {
        self.batch_ids = items.iter().map(|i| i.id).collect();
        for item in items {
            if let Some(row) = self.row_mut(item.id) {
                row.previous_output = item.replace_ok.clone();
                row.status = Status::Pending;
            }
        }
    }

    #[cfg(test)]
    pub fn batch_items(&mut self, rerun: bool) -> Vec<BatchItem> {
        let items = self.candidate_items(rerun);
        self.begin_batch(&items);
        items
    }

    pub fn has_duplicate_preset_name(&self, id: &str, name: &str) -> bool {
        let trimmed = name.trim();
        let locale = self.locale();
        self.config.presets.iter().any(|p| {
            p.id != id && (p.name.trim() == trimmed || p.display_name(locale).trim() == trimmed)
        })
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
        let base = i18n::tr(self.locale()).default_new_preset_name;
        let name = if !self.has_duplicate_preset_name(&id, base) {
            base.to_owned()
        } else {
            let mut n = 2usize;
            loop {
                let candidate = format!("{base} {n}");
                if !self.has_duplicate_preset_name(&id, &candidate) {
                    break candidate;
                }
                n += 1;
            }
        };
        self.config.presets.push(Preset {
            id: id.clone(),
            name,
            builtin: false,
            custom_name: true,
            options: self.options().clone(),
            extra: Default::default(),
        });
        self.config.active_preset_id = id.clone();
        self.snapshot_dimensions();
        self.changed();
        id
    }

    pub fn rename(&mut self, id: &str, name: &str) -> RenameOutcome {
        let name = name.trim();
        if name.is_empty() {
            return RenameOutcome::Empty;
        }
        if !self.config.presets.iter().any(|p| p.id == id && !p.builtin) {
            return RenameOutcome::NotFound;
        }
        if self.has_duplicate_preset_name(id, name) {
            self.set_notice(Notice::DuplicatePresetName(name.to_owned()));
            return RenameOutcome::Duplicate;
        }
        if let Some(p) = self
            .config
            .presets
            .iter_mut()
            .find(|p| p.id == id && !p.builtin)
        {
            p.name = name.into();
            p.custom_name = true;
            self.clear_notice_if(NoticeKind::DuplicatePresetName);
            self.changed();
            RenameOutcome::Renamed
        } else {
            RenameOutcome::NotFound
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
    overwrite_risk_for_rows(options, &[], None)
}

pub fn overwrite_risk_for_rows(
    options: &OptimizeOptions,
    rows: &[Row],
    resolved_folder: Option<&std::path::Path>,
) -> OverwriteRisk {
    if options.effective_subfolder().is_some() || options.effective_suffix().is_some() {
        return OverwriteRisk::None;
    }
    match options.save_mode {
        SaveMode::Original => {
            if options.output_format == OutputFormat::Original {
                OverwriteRisk::All
            } else {
                OverwriteRisk::SameFormat
            }
        }
        // Pure preview using cached paths. The worker resolves aliases before confirmation.
        SaveMode::Custom
            if rows.iter().any(|row| {
                let folder = resolved_folder
                    .unwrap_or_else(|| std::path::Path::new(&options.custom_directory));
                (row.path.parent() == Some(folder) || row.canonical_path.parent() == Some(folder))
                    && ghostie_core::ImageFormat::from_path(&row.path).is_some_and(|format| {
                        ghostie_core::resolve_format(format, options.output_format) == format
                    })
            }) =>
        {
            if options.output_format == OutputFormat::Original {
                OverwriteRisk::All
            } else {
                OverwriteRisk::SameFormat
            }
        }
        SaveMode::Custom => OverwriteRisk::CustomMayOverwrite,
    }
}

pub fn would_overwrite(options: &OptimizeOptions) -> bool {
    options.save_mode == SaveMode::Original && overwrite_risk(options) == OverwriteRisk::All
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
