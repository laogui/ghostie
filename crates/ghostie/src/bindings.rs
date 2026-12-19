//! Engine-thread bindings. Workers send data; only this layer writes signals.
use crate::{
    i18n, jobs,
    model::{
        restore_safe_suffix, unique_millis, would_overwrite, Model, Notice, NoticeKind,
        RenameOutcome, Row, Section, Status,
    },
};
use ghostie_core::{AppConfig, JobEvent, Locale, OptimizeOptions, ScanFilter, ThemePreference};
use nsh_base::alert_dialog;
use nsh_core::{element::create_root, file_dialog::OpenDialog, prelude::*};
use std::{
    collections::{HashMap, VecDeque},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc, Arc, Mutex,
    },
    time::{Duration, Instant},
};
use tokio::sync::Semaphore;

type Save = (u64, AppConfig, PathBuf);
const THUMB_CONCURRENCY: usize = 4;

#[derive(Clone, Copy)]
pub struct Ui {
    owner: Stored<Owner>,
    pub state: Signal<Model>,
    pub row_ids: Signal<Vec<u64>>,
    pub output_folder: Signal<Option<PathBuf>>,
    rows: Stored<HashMap<u64, (Owner, Signal<Row>)>>,
    pub locale: Memo<Locale>,
    pub running: Memo<bool>,
    pub dialog: Memo<bool>,
    pub menu_open: Memo<bool>,
    pub settings: Memo<bool>,
    pub summary: Memo<(String, Option<String>)>,
    pub overall: Memo<f32>,
    pub path: Stored<Option<PathBuf>>,
    imports: Stored<Vec<Spawned<()>>>,
    scan_cancel: Stored<Arc<AtomicBool>>,
    thumb_sem: Stored<Arc<Semaphore>>,
    cache: Stored<Option<Arc<tempfile::TempDir>>>,
    saves: Stored<mpsc::Sender<Save>>,
    pub settings_button: ElementRef,
    pub composing: Signal<bool>,
    pub rename_draft: Signal<String>,
    pub scrolls: Stored<[(f32, f32); 2]>,
}

impl Ui {
    pub fn new(config: AppConfig, path: Option<PathBuf>) -> Self {
        let state = signal_with(Model::new(config), SignalEquals::Never);
        let row_ids = signal(Vec::new());
        let rows = stored(HashMap::new());
        let locale = computed(move || state.with(|m| m.locale()));
        let running = computed(move || state.with(|m| m.running));
        let dialog = computed(move || state.with(|m| m.dialog));
        let menu_open = computed(move || state.with(|m| m.menu_open));
        let settings = computed(move || state.with(|m| m.settings));
        let summary = computed(move || state.with(Model::summary));
        let overall = computed(move || state.with(Model::overall_progress));

        let save_guard = Arc::new((Mutex::new(()), AtomicU64::new(0)));
        let worker_guard = save_guard.clone();
        let (tx, rx) = mpsc::channel::<Save>();
        let (results, mut saved) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            for (revision, config, path) in rx {
                let result = {
                    let _lock = worker_guard.0.lock().unwrap_or_else(|e| e.into_inner());
                    if revision < worker_guard.1.load(Ordering::Acquire) {
                        Ok(())
                    } else {
                        let res =
                            ghostie_core::save_config_to(&config, &path).map_err(|e| e.to_string());
                        if res.is_ok() {
                            worker_guard.1.fetch_max(revision, Ordering::Release);
                        }
                        res
                    }
                };
                if results.send((revision, result)).is_err() {
                    break;
                }
            }
        });

        let ui = Self {
            owner: stored(Owner::current()),
            state,
            row_ids,
            output_folder: signal(None),
            rows,
            locale,
            running,
            dialog,
            menu_open,
            settings,
            summary,
            overall,
            path: stored(path),
            imports: stored(vec![]),
            scan_cancel: stored(Arc::new(AtomicBool::new(false))),
            thumb_sem: stored(Arc::new(Semaphore::new(THUMB_CONCURRENCY))),
            cache: stored(
                tempfile::Builder::new()
                    .prefix("ghostie-")
                    .tempdir()
                    .ok()
                    .map(Arc::new),
            ),
            saves: stored(tx),
            settings_button: element_ref(),
            composing: signal(false),
            rename_draft: signal(String::new()),
            scrolls: stored([(0.0, 0.0); 2]),
        };

        spawn(async move {
            while let Some((revision, result)) = saved.recv().await {
                state.update(|m| match result {
                    Ok(()) => {
                        m.saved_revision = m.saved_revision.max(revision);
                        m.clear_notice_if(NoticeKind::SaveSettingsFailed);
                    }
                    Err(error) => {
                        m.set_notice(Notice::SaveSettingsFailed(error));
                    }
                });
            }
        });

        let appearance = computed(move || state.with(|m| m.config.theme.clone()));
        effect(move || {
            set_color_scheme(match appearance.get() {
                ThemePreference::System => Appearance::System,
                ThemePreference::Light => Appearance::Light,
                ThemePreference::Dark => Appearance::Dark,
            })
        });
        let language = computed(move || state.with(|m| m.config.language));
        effect(move || ghostie_core::set_current_locale(language.get().resolve()));

        let folder = computed(move || {
            state.with(|m| {
                let opts = m.options();
                (opts.save_mode == ghostie_core::SaveMode::Custom
                    && !opts.custom_directory.is_empty())
                .then(|| PathBuf::from(&opts.custom_directory))
            })
        });
        effect(move || {
            let requested = folder.get();
            ui.output_folder.set(None);
            if let Some(path) = requested {
                ui.spawn(async move {
                    let target = path.clone();
                    let resolved = blocking(move || std::fs::canonicalize(target).ok()).await;
                    if folder.get_untracked().as_ref() == Some(&path) {
                        ui.output_folder.set(resolved.ok().flatten());
                    }
                });
            }
        });

        let exit_path = ui.path;
        let exit_scan = ui.scan_cancel;
        cleanup(move || {
            exit_scan.with(|c| c.store(true, Ordering::Relaxed));
            state.with_untracked(|m| {
                m.cancel.store(true, Ordering::Relaxed);
                if m.revision != m.saved_revision
                    && !m.dialog
                    && !m.pending_overwrite
                    && m.config.load_error.is_none()
                    && !m.invalid_width
                    && !m.invalid_height
                {
                    if let Some(path) = exit_path.with(|p| p.clone()) {
                        let _lock = save_guard.0.lock().unwrap_or_else(|e| e.into_inner());
                        if ghostie_core::save_config_to(&m.config, &path).is_ok() {
                            save_guard.1.fetch_max(m.revision, Ordering::Release);
                        }
                    }
                }
            });
        });

        ui
    }

    pub fn spawn(self, future: impl std::future::Future<Output = ()> + 'static) -> Spawned<()> {
        self.owner.with(|owner| owner.run(|| spawn(future)))
    }

    pub fn locked(self) -> bool {
        self.running.get() || self.dialog.get()
    }

    fn locked_now(self) -> bool {
        self.state.with_untracked(|m| m.running || m.dialog)
    }

    pub fn row_signal(self, id: u64) -> Option<ReadSignal<Row>> {
        self.rows
            .with(|map| map.get(&id).map(|(_, sig)| sig.read_only()))
    }

    fn has_row(self, id: u64) -> bool {
        self.rows.with(|map| map.contains_key(&id))
    }

    fn sync_row(self, id: u64) {
        let Some(row) = self.state.with_untracked(|m| m.row(id).cloned()) else {
            return;
        };
        if let Some(sig) = self.rows.with(|map| map.get(&id).map(|(_, sig)| *sig)) {
            sig.set(row);
        }
    }

    pub fn persist(self, debounce: bool) {
        let revision = self.state.with_untracked(|m| m.revision);
        self.spawn(async move {
            if debounce {
                timer(Duration::from_millis(400)).await;
            }
            if self.state.with_untracked(|m| {
                m.revision != revision
                    || m.dialog
                    || m.pending_overwrite
                    || m.config.load_error.is_some()
                    || m.invalid_width
                    || m.invalid_height
            }) {
                return;
            }
            if let Some(path) = self.path.with(|p| p.clone()) {
                let config = self.state.with_untracked(|m| m.config.clone());
                if self
                    .saves
                    .with(|tx| tx.send((revision, config, path)).is_err())
                {
                    self.state
                        .update(|m| m.set_notice(Notice::SettingsWriterClosed));
                }
            }
        });
    }

    pub fn fail(self, error: String) {
        self.state.update(|m| m.notice(error, true));
    }

    fn confirm_overwrite(self) {
        self.state.update(|m| {
            m.pending_overwrite = false;
            m.dialog = true;
        });
        self.spawn(async move {
            let accepted = self.confirm("").await;
            self.state.update(|m| {
                m.dialog = false;
                if !accepted {
                    restore_safe_suffix(&mut m.config.active_mut().options);
                    m.changed();
                    m.widget_epoch += 1;
                }
            });
            self.persist(false);
        });
    }

    pub fn flush_pending_overwrite(self) {
        let should_confirm = self.state.with_untracked(|m| {
            m.pending_overwrite && !m.running && !m.dialog && would_overwrite(m.options())
        });
        if should_confirm {
            self.confirm_overwrite();
        }
    }

    pub fn edit(self, mutate: impl FnOnce(&mut OptimizeOptions), debounce: bool) {
        if self.locked_now() {
            return;
        }
        let was = self.state.with_untracked(|m| would_overwrite(m.options()));
        self.state.update(|m| {
            mutate(&mut m.config.active_mut().options);
            m.config.active_mut().options = m.options().clone().normalized();
            m.clear_missing_output_dir_notice_if_resolved();
            m.changed();
        });
        let (now, pending_overwrite, revision) = self.state.with_untracked(|m| {
            (
                would_overwrite(m.options()),
                m.pending_overwrite,
                m.revision,
            )
        });
        if !now {
            if pending_overwrite {
                self.state.update(|m| m.pending_overwrite = false);
            }
            self.persist(debounce);
        } else if !was || pending_overwrite {
            if debounce {
                self.state.update(|m| m.pending_overwrite = true);
                self.spawn(async move {
                    timer(Duration::from_millis(400)).await;
                    let should_confirm = self.state.with_untracked(|m| {
                        m.pending_overwrite
                            && m.revision == revision
                            && !m.running
                            && !m.dialog
                            && would_overwrite(m.options())
                    });
                    if should_confirm {
                        self.confirm_overwrite();
                    }
                });
            } else {
                self.confirm_overwrite();
            }
        } else {
            self.persist(debounce);
        }
    }

    async fn confirm(self, paths: &str) -> bool {
        let s = i18n::tr(self.locale.get_untracked());
        match alert_dialog()
            .title(s.overwrite_confirm_title)
            .description(format!("{}{paths}", s.overwrite_confirm_body))
            .cancel("cancel", s.cancel)
            .destructive("replace", s.overwrite_confirm_accept)
            .close_on_escape(true)
            .show()
            .await
        {
            Ok(answer) => answer.action.as_deref() == Some("replace"),
            Err(error) => {
                self.fail(error);
                false
            }
        }
    }

    pub fn settings(self, open: bool) {
        self.commit_rename(false);
        self.composing.set(false);
        self.state.update(|m| {
            if open {
                m.snapshot_dimensions();
            } else {
                m.revert_invalid_dimensions();
            }
            m.settings = open;
            m.menu_open = false;
            m.section = Section::Compression;
            m.editing_preset = None;
        });
        if !open {
            if self.state.with_untracked(|m| {
                m.pending_overwrite && !m.running && !m.dialog && would_overwrite(m.options())
            }) {
                self.confirm_overwrite();
            } else if self
                .state
                .with_untracked(|m| m.revision != m.saved_revision && !m.dialog)
            {
                self.persist(false);
            }
            self.spawn(async move {
                next_frame().await;
                self.settings_button.focus();
            });
        }
    }

    pub fn switch_preset(self, id: String) {
        if self.locked_now() {
            return;
        }
        self.commit_rename(false);
        self.state.update(|m| {
            if m.config.presets.iter().any(|p| p.id == id) {
                if m.pending_overwrite && would_overwrite(m.options()) {
                    restore_safe_suffix(&mut m.config.active_mut().options);
                }
                m.revert_invalid_dimensions();
                m.pending_overwrite = false;
                m.config.active_preset_id = id;
                m.snapshot_dimensions();
                m.editing_preset = None;
                m.widget_epoch += 1;
                m.clear_missing_output_dir_notice_if_resolved();
                m.changed();
            }
        });
        self.persist(false);
    }

    pub fn new_preset(self) {
        if self.locked_now() {
            return;
        }
        self.commit_rename(false);
        self.state.update(|m| {
            if m.pending_overwrite && would_overwrite(m.options()) {
                restore_safe_suffix(&mut m.config.active_mut().options);
            }
            m.revert_invalid_dimensions();
            m.pending_overwrite = false;
            let id = m.add_preset();
            m.editing_preset = Some(id);
            m.widget_epoch += 1;
        });
        self.rename_draft.set(
            self.state
                .with_untracked(|m| m.config.active().name.clone()),
        );
        self.persist(false);
    }

    /// Deleting a preset cannot be undone, so it asks first and names the
    /// preset it removes.
    pub fn delete_active_preset(self) {
        if self.locked_now() {
            return;
        }
        self.commit_rename(false);
        let Some((id, name)) = self.state.with_untracked(|m| {
            let p = m.config.active();
            (!p.builtin).then(|| (p.id.clone(), p.display_name(m.locale()).to_owned()))
        }) else {
            return;
        };
        self.state.update(|m| m.dialog = true);
        self.spawn(async move {
            let locale = self.locale.get_untracked();
            let s = i18n::tr(locale);
            let answer = alert_dialog()
                .title(i18n::delete_preset_confirm_title(locale, &name))
                .description(s.delete_preset_confirm_body)
                .cancel("cancel", s.cancel)
                .destructive("delete", s.delete_preset_confirm_accept)
                .close_on_escape(true)
                .show()
                .await;
            let accepted = match answer {
                Ok(answer) => answer.action.as_deref() == Some("delete"),
                Err(error) => {
                    self.fail(error);
                    false
                }
            };
            let mut flush = false;
            let mut confirm_pending = false;
            self.state.update(|m| {
                m.dialog = false;
                if accepted {
                    m.pending_overwrite = false;
                    m.delete_preset(&id);
                    m.snapshot_dimensions();
                    m.clear_missing_output_dir_notice_if_resolved();
                    m.widget_epoch += 1;
                    flush = true;
                } else if m.pending_overwrite && would_overwrite(m.options()) {
                    confirm_pending = true;
                } else if m.revision != m.saved_revision {
                    flush = true;
                }
            });
            if confirm_pending {
                self.confirm_overwrite();
            } else if flush {
                self.persist(false);
            }
        });
    }

    pub fn begin_rename(self, id: String) {
        self.commit_rename(false);
        let name = self.state.with_untracked(|m| {
            m.config
                .presets
                .iter()
                .find(|p| p.id == id && !p.builtin)
                .map(|p| p.display_name(m.locale()).to_owned())
        });
        if let Some(name) = name {
            self.rename_draft.set(name);
            self.state.update(|m| m.editing_preset = Some(id));
        }
    }

    pub fn commit_rename(self, keep_open_on_duplicate: bool) {
        let Some(id) = self.state.with_untracked(|m| m.editing_preset.clone()) else {
            return;
        };
        let name = self.rename_draft.get_untracked();
        let mut renamed = false;
        self.state.update(|m| match m.rename(&id, &name) {
            RenameOutcome::Renamed => {
                m.editing_preset = None;
                renamed = true;
            }
            RenameOutcome::Duplicate if keep_open_on_duplicate => {}
            RenameOutcome::Duplicate | RenameOutcome::Empty | RenameOutcome::NotFound => {
                m.editing_preset = None;
            }
        });
        if renamed {
            self.persist(false);
        }
    }

    pub fn section(self, section: Section) {
        self.commit_rename(false);
        self.state.update(|m| {
            m.menu_open = false;
            m.section = section;
        });
    }

    pub fn clear(self) {
        if self.locked_now() {
            return;
        }
        let previous_cancel = self.scan_cancel.replace(Arc::new(AtomicBool::new(false)));
        previous_cancel.store(true, Ordering::Relaxed);
        self.imports.with(|tasks| {
            for task in tasks.drain(..) {
                task.cancel();
            }
        });
        self.row_ids.set(Vec::new());
        let disposed: Vec<Owner> = self
            .rows
            .with(|map| map.drain().map(|(_, (owner, _))| owner).collect());
        for owner in disposed {
            owner.dispose();
        }
        self.state.update(|m| {
            m.clear_rows();
            m.importing = 0;
            m.clear_notice();
        });
        self.cache.with(|cache| {
            *cache = tempfile::Builder::new()
                .prefix("ghostie-")
                .tempdir()
                .ok()
                .map(Arc::new);
        });
    }

    pub fn remove(self, id: u64) {
        if self.locked_now() {
            return;
        }
        let mut removed = None;
        let mut ids = Vec::new();
        self.state.update(|m| {
            removed = m.remove_row(id);
            ids = m.rows.iter().map(|r| r.id).collect();
        });
        self.row_ids.set(ids);
        if let Some((owner, _)) = self.rows.with(|map| map.remove(&id)) {
            owner.dispose();
        }
        if let Some(uri) = removed.and_then(|r| r.thumbnail) {
            self.spawn(async move {
                let _ = blocking(move || {
                    if let Ok(path) = url::Url::parse(&uri)
                        .and_then(|u| u.to_file_path().map_err(|_| url::ParseError::EmptyHost))
                    {
                        let _ = std::fs::remove_file(path);
                    }
                })
                .await;
            });
        }
    }

    pub fn import_urls(self, urls: Vec<String>) {
        match jobs::file_urls(urls) {
            Ok(paths) => self.import(paths),
            Err(error) => self.fail(error),
        }
    }

    pub fn import(self, paths: Vec<PathBuf>) {
        if self.state.with_untracked(|m| m.dialog || m.settings) {
            return;
        }
        let options = self.state.with_untracked(|m| m.options().clone());
        let scan_cancel = self.scan_cancel.get();
        self.state.update(|m| {
            m.importing += 1;
            m.clear_notice();
        });
        let task = self.spawn(async move {
            let scan_token = scan_cancel.clone();
            let found = blocking(move || {
                let filter = ScanFilter::from_options(&options);
                let report =
                    ghostie_core::collect_image_files_report(&paths, &filter, Some(&scan_token));
                (Model::import_keys(report.files), report.permission_denied)
            })
            .await;
            if scan_cancel.load(Ordering::Relaxed) {
                return;
            }
            match found {
                Ok((files, permission_denied)) => {
                    let empty = files.is_empty();
                    let mut fresh = Vec::new();
                    let mut created_rows = Vec::new();
                    let mut all_ids = Vec::new();
                    self.state.update(|m| {
                        fresh = m.accept_keyed(files);
                        for &(id, _) in &fresh {
                            if let Some(row) = m.row(id) {
                                created_rows.push(row.clone());
                            }
                        }
                        all_ids = m.rows.iter().map(|r| r.id).collect();
                    });
                    if !created_rows.is_empty() {
                        for row in created_rows {
                            let id = row.id;
                            let entry = self
                                .owner
                                .with(|owner| owner.run(|| create_root(|| signal(row))));
                            self.rows.with(|map| {
                                map.insert(id, entry);
                            });
                        }
                        self.row_ids.set(all_ids);
                        if permission_denied {
                            self.state
                                .update(|m| m.set_notice(Notice::PartialPermissionDenied));
                        }
                    } else if empty && permission_denied {
                        self.state
                            .update(|m| m.set_notice(Notice::PermissionDeniedImport));
                    } else if permission_denied {
                        self.state
                            .update(|m| m.set_notice(Notice::PartialPermissionDenied));
                    } else {
                        self.state.update(|m| {
                            m.set_notice(if empty {
                                Notice::NoSupportedImages
                            } else {
                                Notice::AlreadyInList
                            });
                        });
                    }

                    // Phase 1: fast header probe so `primary-go` unlocks immediately.
                    let mut thumb_jobs = Vec::new();
                    for chunk in fresh.chunks(32) {
                        if scan_cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        let items = chunk.to_vec();
                        let chunk_cancel = scan_cancel.clone();
                        let probed = blocking(move || {
                            let mut out = Vec::with_capacity(items.len());
                            for (id, path) in items {
                                if chunk_cancel.load(Ordering::Relaxed) {
                                    break;
                                }
                                let probe = jobs::probe_header(&path);
                                out.push((id, path, probe));
                            }
                            out
                        })
                        .await;
                        if scan_cancel.load(Ordering::Relaxed) {
                            return;
                        }
                        match probed {
                            Ok(results) => {
                                batch(|| {
                                    self.state.update(|m| {
                                        for (id, _, probe) in &results {
                                            if let Some(row) = m.row_mut(*id) {
                                                row.original_size = probe.file_size;
                                                row.dimensions = probe.dimensions;
                                                row.format = probe
                                                    .format
                                                    .map(|f| f.label().to_owned())
                                                    .unwrap_or_default();
                                                if matches!(row.status, Status::Probing) {
                                                    row.status = Status::Pending;
                                                }
                                            }
                                        }
                                    });
                                    for (id, path, probe) in results {
                                        self.sync_row(id);
                                        if jobs::should_generate_thumbnail(&probe) {
                                            thumb_jobs.push((id, path));
                                        }
                                    }
                                });
                            }
                            Err(error) => {
                                let msg = error.to_string();
                                batch(|| {
                                    self.state.update(|m| {
                                        for (id, _) in chunk {
                                            if let Some(row) = m.row_mut(*id) {
                                                row.status = Status::Failed(msg.clone());
                                            }
                                        }
                                    });
                                    for (id, _) in chunk {
                                        self.sync_row(*id);
                                    }
                                });
                            }
                        }
                    }

                    self.state
                        .update(|m| m.importing = m.importing.saturating_sub(1));

                    // Phase 2: bounded async thumbnail generation (never overwrites status).
                    if !thumb_jobs.is_empty() && !scan_cancel.load(Ordering::Relaxed) {
                        let workers = thumb_jobs.len().min(THUMB_CONCURRENCY);
                        let queue = Arc::new(Mutex::new(VecDeque::from(thumb_jobs)));
                        let sem = self.thumb_sem.get();
                        let cache = self.cache.get();
                        for _ in 0..workers {
                            let queue = queue.clone();
                            let sem = sem.clone();
                            let cache = cache.clone();
                            let thumb_cancel = scan_cancel.clone();
                            let worker = self.spawn(async move {
                                loop {
                                    if thumb_cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    let next = queue.lock().ok().and_then(|mut q| q.pop_front());
                                    let Some((id, path)) = next else { break };
                                    let Ok(_permit) = sem.clone().acquire_owned().await else {
                                        break;
                                    };
                                    if thumb_cancel.load(Ordering::Relaxed) || !self.has_row(id) {
                                        continue;
                                    }
                                    let Some(ref dir) = cache else { break };
                                    let cache_dir = dir.path().to_path_buf();
                                    let thumb = blocking(move || {
                                        jobs::generate_thumbnail_url(&path, id, &cache_dir)
                                    })
                                    .await
                                    .ok()
                                    .flatten();
                                    if thumb_cancel.load(Ordering::Relaxed) {
                                        break;
                                    }
                                    if let Some(uri) = thumb {
                                        if self.has_row(id) {
                                            batch(|| {
                                                self.state.update(|m| {
                                                    if let Some(row) = m.row_mut(id) {
                                                        row.thumbnail = Some(uri.clone());
                                                    }
                                                });
                                                self.rows.with(|map| {
                                                    if let Some((_, sig)) = map.get(&id) {
                                                        sig.update(|r| r.thumbnail = Some(uri));
                                                    }
                                                });
                                            });
                                        }
                                    }
                                }
                            });
                            self.imports.with(|tasks| tasks.push(worker));
                        }
                    }
                    return;
                }
                Err(error) => self.fail(error.to_string()),
            }
            if !scan_cancel.load(Ordering::Relaxed) {
                self.state
                    .update(|m| m.importing = m.importing.saturating_sub(1));
            }
        });
        self.imports.with(|tasks| tasks.push(task));
    }

    pub fn pick(self, folder: bool) {
        if self.state.with_untracked(|m| m.dialog || m.settings) {
            return;
        }
        self.spawn(async move {
            match pick_paths(
                if folder {
                    OpenDialog::folders()
                } else {
                    OpenDialog::files()
                }
                .multiple(true),
            )
            .await
            {
                Ok(Some(paths)) => self.import(paths),
                Ok(None) => {}
                Err(error) => self.fail(error),
            }
        });
    }

    pub fn pick_output(self) {
        if self.locked_now() {
            return;
        }
        self.spawn(async move {
            match pick_paths(OpenDialog::folders()).await {
                Ok(Some(paths)) => {
                    if let Some(path) = paths.first() {
                        let path = path.to_string_lossy().into_owned();
                        self.edit(
                            move |o| {
                                o.save_mode = ghostie_core::SaveMode::Custom;
                                o.custom_directory = path;
                            },
                            false,
                        );
                        self.state.update(|m| m.widget_epoch += 1);
                    }
                }
                Ok(None) => {}
                Err(error) => self.fail(error),
            }
        });
    }

    pub fn paste(self) {
        if self
            .state
            .with_untracked(|m| m.settings || m.dialog || m.menu_open)
        {
            return;
        }
        let paste_cancel = self.scan_cancel.get();
        let task = self.spawn(async move {
            let files = clipboard_files().await;
            if paste_cancel.load(Ordering::Relaxed) {
                return;
            }
            if !files.is_empty() {
                self.import_urls(files);
                return;
            }
            if let Some(image) = clipboard_image().await {
                if paste_cancel.load(Ordering::Relaxed) {
                    return;
                }
                let opts = self.state.with_untracked(|m| m.options().clone());
                let mut serial = 0;
                self.state.update(|m| serial = m.next_paste_serial());
                match blocking(move || {
                    jobs::save_clipboard(&image.url, &opts, unique_millis(), serial)
                })
                .await
                {
                    Ok(Ok(path)) => {
                        if paste_cancel.load(Ordering::Relaxed) {
                            self.spawn(async move {
                                let _ = blocking(move || {
                                    let _ = std::fs::remove_file(path);
                                })
                                .await;
                            });
                            return;
                        }
                        self.finish_clipboard_paste(path);
                        return;
                    }
                    Ok(Err(error)) => {
                        if !paste_cancel.load(Ordering::Relaxed) {
                            self.state
                                .update(|m| m.set_notice(Notice::ClipboardReadFailed(error)));
                        }
                        return;
                    }
                    Err(error) => {
                        if !paste_cancel.load(Ordering::Relaxed) {
                            self.state.update(|m| {
                                m.set_notice(Notice::ClipboardReadFailed(error.to_string()))
                            });
                        }
                        return;
                    }
                }
            }
            if paste_cancel.load(Ordering::Relaxed) {
                return;
            }
            let has_image = clipboard_has_image().await;
            let text = clipboard_string().await;
            if paste_cancel.load(Ordering::Relaxed) {
                return;
            }
            let cancel_lines = paste_cancel.clone();
            let paths = if text.trim().is_empty() {
                Vec::new()
            } else {
                blocking(move || {
                    let mut out = Vec::new();
                    for line in text.lines() {
                        if cancel_lines.load(Ordering::Relaxed) {
                            return Vec::new();
                        }
                        let line = line.trim().trim_matches('"');
                        if line.is_empty() {
                            continue;
                        }
                        let path = if line.starts_with("file:") {
                            match jobs::file_url(line) {
                                Some(p) => p,
                                None => continue,
                            }
                        } else {
                            PathBuf::from(line)
                        };
                        if path.exists() {
                            out.push(path);
                        }
                    }
                    out
                })
                .await
                .unwrap_or_default()
            };
            if paste_cancel.load(Ordering::Relaxed) {
                return;
            }
            if !paths.is_empty() {
                self.import(paths);
            } else {
                self.state.update(|m| {
                    m.set_notice(if has_image {
                        Notice::ClipboardImageTooLarge
                    } else {
                        Notice::ClipboardEmpty
                    });
                });
            }
        });
        self.imports.with(|tasks| tasks.push(task));
    }

    pub(crate) fn finish_clipboard_paste(self, path: PathBuf) {
        if self.state.with_untracked(|m| m.dialog || m.settings) {
            self.spawn(async move {
                let _ = blocking(move || {
                    let _ = std::fs::remove_file(path);
                })
                .await;
            });
            return;
        }
        self.import(vec![path]);
    }

    pub fn reveal(self, path: Option<PathBuf>) {
        if let Some(path) = path {
            self.spawn(async move {
                if let Err(error) = reveal_path(path).await {
                    self.fail(error);
                }
            });
        }
    }

    pub fn primary(self, rerun: bool) {
        enum Action {
            None,
            Stop(Arc<AtomicBool>),
            Reveal(Option<PathBuf>),
            MissingOutputDir,
            Run(Vec<ghostie_core::BatchItem>),
        }

        let action = self.state.with_untracked(|m| {
            if m.dialog || m.settings || m.menu_open {
                return Action::None;
            }
            if m.running {
                if !m.stopping
                    && m.started
                        .is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
                {
                    return Action::Stop(m.cancel.clone());
                }
                return Action::None;
            }
            if m.importing > 0 || m.rows.is_empty() {
                return Action::None;
            }
            if !rerun && !m.has_pending() && !m.has_retry() {
                return Action::Reveal(m.output());
            }
            if m.options().save_mode == ghostie_core::SaveMode::Custom
                && m.options().custom_directory.trim().is_empty()
            {
                return Action::MissingOutputDir;
            }
            let candidates = m.candidate_items(rerun);
            if candidates.is_empty() {
                Action::None
            } else {
                Action::Run(candidates)
            }
        });

        match action {
            Action::None => {}
            Action::Stop(cancel) => {
                cancel.store(true, Ordering::Relaxed);
                self.state.update(|m| m.stopping = true);
            }
            Action::Reveal(target) => self.reveal(target),
            Action::MissingOutputDir => {
                self.state
                    .update(|m| m.set_notice(Notice::SelectOutputDirFirst));
            }
            Action::Run(candidates) => {
                self.state.update(|m| m.dialog = true);
                self.spawn(async move {
                    let options = self.state.with_untracked(|m| m.options().clone());
                    let check_opts = options.clone();
                    let Ok((items, paths)) = blocking(move || {
                        let mut items = candidates;
                        let mut paths = String::new();
                        for item in &mut items {
                            if let Some(path) = item.prepare_overwrite(&check_opts) {
                                paths.push('\n');
                                paths.push_str(&path.to_string_lossy());
                            }
                        }
                        (items, paths)
                    })
                    .await
                    else {
                        self.state.update(|m| m.dialog = false);
                        self.fail(ghostie_core::Error::UnconfirmedOverwrite.to_string());
                        return;
                    };
                    if !paths.is_empty() && !self.confirm(&paths).await {
                        self.state.update(|m| {
                            m.dialog = false;
                            restore_safe_suffix(&mut m.config.active_mut().options);
                            m.changed();
                            m.widget_epoch += 1;
                            m.set_notice(Notice::OverwriteCancelled);
                        });
                        self.persist(false);
                        return;
                    }

                    let cancel = Arc::new(AtomicBool::new(false));
                    let worker_cancel = cancel.clone();
                    batch(|| {
                        self.state.update(|m| {
                            m.dialog = false;
                            m.begin_batch(&items);
                            m.running = !items.is_empty();
                            m.stopping = false;
                            m.started = Some(Instant::now());
                            m.cancel = cancel;
                            m.clear_notice();
                        });
                        for item in &items {
                            self.sync_row(item.id);
                        }
                    });
                    if items.is_empty() {
                        return;
                    }

                    let mut events = jobs::start(items, options, worker_cancel);
                    while let Some(first) = events.recv().await {
                        let mut latest_progress: HashMap<u64, f32> = HashMap::new();
                        let mut terminals: Vec<JobEvent> = Vec::new();
                        let mut burst_count = 0usize;
                        let mut collect = |ev: JobEvent| {
                            burst_count += 1;
                            match ev {
                                JobEvent::Progress { id, progress } => {
                                    latest_progress.insert(id, progress);
                                }
                                terminal @ (JobEvent::Finished { id, .. }
                                | JobEvent::Failed { id, .. }
                                | JobEvent::Cancelled { id }) => {
                                    latest_progress.remove(&id);
                                    terminals.push(terminal);
                                }
                            }
                        };
                        collect(first);
                        while let Ok(ev) = events.try_recv() {
                            collect(ev);
                        }

                        let has_active_progress = !latest_progress.is_empty();
                        batch(|| {
                            let mut updated_rows =
                                Vec::with_capacity(latest_progress.len() + terminals.len());
                            self.state.update(|m| {
                                for (id, progress) in latest_progress {
                                    if let Some(row) = m.event(JobEvent::Progress { id, progress })
                                    {
                                        updated_rows.push(row);
                                    }
                                }
                                for terminal in terminals {
                                    if let Some(row) = m.event(terminal) {
                                        updated_rows.push(row);
                                    }
                                }
                            });
                            self.rows.with(|map| {
                                for row in updated_rows {
                                    if let Some((_, sig)) = map.get(&row.id) {
                                        sig.set(row);
                                    }
                                }
                            });
                        });

                        if has_active_progress || burst_count > 1 {
                            timer(Duration::from_millis(16)).await;
                        }
                    }

                    batch(|| {
                        let mut changed_ids = Vec::new();
                        self.state.update(|m| {
                            changed_ids = m.disconnected();
                        });
                        for id in changed_ids {
                            self.sync_row(id);
                        }
                    });
                });
            }
        }
    }
}
