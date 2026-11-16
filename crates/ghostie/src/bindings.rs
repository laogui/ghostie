//! Engine-thread bindings. Workers send data; only this layer writes signals.
use crate::{
    jobs,
    model::{restore_safe_suffix, unique_millis, would_overwrite, Model, Section, Status},
};
use ghostie_core::{AppConfig, OptimizeOptions, ScanFilter, ThemePreference};
use nsh_base::alert_dialog;
use nsh_core::{file_dialog::OpenDialog, prelude::*};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    time::{Duration, Instant},
};

type Save = (u64, AppConfig, PathBuf);
#[derive(Clone, Copy)]
pub struct Ui {
    owner: Stored<Owner>,
    pub state: Signal<Model>,
    pub path: Stored<Option<PathBuf>>,
    imports: Stored<Vec<Spawned<()>>>,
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
        let (tx, rx) = mpsc::channel::<Save>();
        let (results, mut saved) = tokio::sync::mpsc::unbounded_channel();
        std::thread::spawn(move || {
            for (revision, config, path) in rx {
                let result =
                    ghostie_core::save_config_to(&config, &path).map_err(|e| e.to_string());
                if results.send((revision, result)).is_err() {
                    break;
                }
            }
        });
        let ui = Self {
            owner: stored(Owner::current()),
            state,
            path: stored(path),
            imports: stored(vec![]),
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
                    Ok(()) => m.saved_revision = m.saved_revision.max(revision),
                    Err(error) => m.notice(
                        format!(
                            "{}: {error}",
                            m.label("设置保存失败", "Could not save settings")
                        ),
                        true,
                    ),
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
        cleanup(move || state.with(|m| m.cancel.store(true, Ordering::Relaxed)));
        ui
    }
    pub fn spawn(self, future: impl std::future::Future<Output = ()> + 'static) -> Spawned<()> {
        self.owner.with(|owner| owner.run(|| spawn(future)))
    }
    pub fn label(self, zh: &str, en: &str) -> String {
        self.state.with(|m| m.label(zh, en))
    }
    pub fn locked(self) -> bool {
        self.state.with(|m| m.running || m.dialog)
    }
    pub fn persist(self, debounce: bool) {
        let revision = self.state.with(|m| m.revision);
        self.spawn(async move {
            if debounce {
                timer(Duration::from_millis(400)).await;
            }
            if self.state.with(|m| m.revision != revision || m.dialog) {
                return;
            }
            if let Some(path) = self.path.with(|p| p.clone()) {
                let config = self.state.with(|m| m.config.clone());
                if self
                    .saves
                    .with(|tx| tx.send((revision, config, path)))
                    .is_err()
                {
                    self.fail(self.label("设置保存任务已关闭", "Settings writer closed"));
                }
            }
        });
    }
    pub fn fail(self, error: String) {
        self.state.update(|m| m.notice(error, true));
    }
    pub fn edit(self, mutate: impl FnOnce(&mut OptimizeOptions), debounce: bool) {
        if self.locked() {
            return;
        }
        let was = self.state.with(|m| would_overwrite(m.options()));
        self.state.update(|m| {
            mutate(&mut m.config.active_mut().options);
            m.config.active_mut().options = m.options().clone().normalized();
            m.changed();
        });
        if !was && self.state.with(|m| would_overwrite(m.options())) {
            self.state.update(|m| m.dialog = true);
            self.spawn(async move {
                let accepted = self.confirm().await;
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
        } else {
            self.persist(debounce);
        }
    }
    async fn confirm(self) -> bool {
        match alert_dialog().title(self.label("覆盖原图？", "Replace originals?"))
            .description(self.label("此设置可能替换源文件。此操作无法撤销，每次开始前都会再次确认。", "These settings may replace source files. This cannot be undone. Each batch requires confirmation."))
            .cancel("cancel",self.label("取消", "Cancel")).destructive("replace",self.label("覆盖", "Replace")).close_on_escape(true).show().await {
                Ok(answer)=>answer.action.as_deref()==Some("replace"),Err(error)=>{self.fail(error);false}
            }
    }
    pub fn settings(self, open: bool) {
        self.commit_rename();
        self.composing.set(false);
        self.state.update(|m| {
            m.settings = open;
            m.menu_open = false;
            m.section = Section::Compression;
            m.editing_preset = None;
        });
        if !open {
            self.spawn(async move {
                next_frame().await;
                self.settings_button.focus();
            });
        }
    }
    pub fn switch_preset(self, id: String) {
        if self.locked() {
            return;
        }
        self.commit_rename();
        self.state.update(|m| {
            if m.config.presets.iter().any(|p| p.id == id) {
                m.config.active_preset_id = id;
                m.editing_preset = None;
                m.widget_epoch += 1;
                m.changed();
            }
        });
        self.persist(false);
    }
    pub fn new_preset(self) {
        if self.locked() {
            return;
        }
        self.commit_rename();
        self.state.update(|m| {
            let id = m.add_preset();
            m.editing_preset = Some(id);
            m.widget_epoch += 1;
        });
        self.rename_draft
            .set(self.state.with(|m| m.config.active().name.clone()));
        self.persist(false);
    }
    /// Deleting a preset cannot be undone, so it asks first and names the
    /// preset it removes.
    pub fn delete_active_preset(self) {
        if self.locked() {
            return;
        }
        self.commit_rename();
        let Some((id, name)) = self.state.with(|m| {
            let p = m.config.active();
            (!p.builtin).then(|| (p.id.clone(), p.display_name(m.locale()).to_owned()))
        }) else {
            return;
        };
        self.state.update(|m| m.dialog = true);
        self.spawn(async move {
            let answer = alert_dialog()
                .title(self.label(&format!("删除“{name}”？"), &format!("Delete “{name}”?")))
                .description(self.label(
                    "预设中的参数会一并删除，此操作无法撤销。",
                    "Its settings are removed too. This can't be undone.",
                ))
                .cancel("cancel", self.label("取消", "Cancel"))
                .destructive("delete", self.label("删除", "Delete"))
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
            self.state.update(|m| {
                m.dialog = false;
                if accepted {
                    m.delete_preset(&id);
                    m.widget_epoch += 1;
                }
            });
            if accepted {
                self.persist(false);
            }
        });
    }
    pub fn begin_rename(self, id: String) {
        self.commit_rename();
        let name = self.state.with(|m| {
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
    pub fn commit_rename(self) {
        let Some(id) = self.state.with(|m| m.editing_preset.clone()) else {
            return;
        };
        let name = self.rename_draft.get();
        self.state.update(|m| {
            m.rename(&id, &name);
            m.editing_preset = None;
        });
        self.persist(false);
    }
    pub fn section(self, section: Section) {
        self.commit_rename();
        self.state.update(|m| {
            m.menu_open = false;
            m.section = section;
        });
    }
    pub fn clear(self) {
        if self.state.with(|m| m.running || m.dialog) {
            return;
        }
        self.imports.with(|tasks| {
            for task in tasks.drain(..) {
                task.cancel();
            }
        });
        self.state.update(|m| {
            m.rows.clear();
            m.importing = 0;
            m.message.clear();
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
        if self.locked() {
            return;
        }
        let thumbnail = self.state.with(|m| {
            m.rows
                .iter()
                .find(|r| r.id == id)
                .and_then(|r| r.thumbnail.clone())
        });
        self.state.update(|m| m.rows.retain(|r| r.id != id));
        if let Some(uri) = thumbnail {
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
        if self.state.with(|m| m.dialog || m.settings) {
            return;
        }
        let filter = ScanFilter::from_options(&self.state.with(|m| m.options().clone()));
        self.state.update(|m| {
            m.importing += 1;
            m.message.clear();
        });
        let task = self.spawn(async move {
            let found =
                blocking(move || ghostie_core::collect_image_files_report(&paths, &filter, None))
                    .await;
            match found {
                Ok(report) => {
                    let empty = report.files.is_empty();
                    let permission_denied = report.permission_denied;
                    let mut fresh = vec![];
                    self.state.update(|m| fresh = m.accept(report.files));
                    if fresh.is_empty() {
                        if empty && permission_denied {
                            self.fail(self.label(
                                "没有权限读取所选文件或文件夹",
                                "Permission denied while reading the selected files or folders",
                            ));
                        } else {
                            self.state.update(|m| {
                                m.notice(
                                    m.label(
                                        if empty {
                                            "没有找到支持的图片"
                                        } else {
                                            "这些图片已在列表中"
                                        },
                                        if empty {
                                            "No supported images found"
                                        } else {
                                            "These images are already in the list"
                                        },
                                    ),
                                    false,
                                )
                            });
                        }
                    }
                    for (id, path) in fresh {
                        let cache = self.cache.with(|c| c.clone());
                        let result = blocking(move || {
                            let mut probe = ghostie_core::probe_image(&path);
                            let thumb =
                                cache
                                    .zip(probe.thumbnail_png.take())
                                    .and_then(|(dir, png)| {
                                        let path = dir.path().join(format!("{id}.png"));
                                        std::fs::write(&path, png).ok()?;
                                        url::Url::from_file_path(path).ok().map(|u| u.to_string())
                                    });
                            (probe, thumb)
                        })
                        .await;
                        match result {
                            Ok((probe, thumb)) => self.state.update(|m| {
                                if let Some(row) = m.rows.iter_mut().find(|r| r.id == id) {
                                    row.original_size = probe.file_size;
                                    row.dimensions = probe.width.zip(probe.height);
                                    row.format = probe
                                        .format
                                        .map(|f| f.label().to_owned())
                                        .unwrap_or_default();
                                    row.thumbnail = thumb;
                                    row.status = Status::Pending;
                                }
                            }),
                            Err(error) => self.state.update(|m| {
                                if let Some(row) = m.rows.iter_mut().find(|r| r.id == id) {
                                    row.status = Status::Failed(error.to_string());
                                }
                            }),
                        }
                    }
                }
                Err(error) => self.fail(error.to_string()),
            }
            self.state
                .update(|m| m.importing = m.importing.saturating_sub(1));
        });
        self.imports.with(|tasks| tasks.push(task));
    }
    pub fn pick(self, folder: bool) {
        if self.state.with(|m| m.dialog || m.settings) {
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
        if self.locked() {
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
        if self.state.with(|m| m.settings || m.dialog || m.menu_open) {
            return;
        }
        self.spawn(async move{
            let files=clipboard_files().await;
            if !files.is_empty(){self.import_urls(files);return;}
            if let Some(image)=clipboard_image().await {
                let opts=self.state.with(|m|m.options().clone()); let serial=self.state.with(|m|m.next_id);
                match blocking(move||jobs::save_clipboard(&image.url,&opts,unique_millis(),serial)).await {
                    Ok(Ok(path))=>{self.import(vec![path]);return;},Ok(Err(error))=>{self.fail(error);return;},Err(error)=>{self.fail(error.to_string());return;}
                }
            }
            let text=clipboard_string().await;
            let paths=text.lines().filter_map(|line|{
                let line=line.trim().trim_matches('"');let path=if line.starts_with("file:"){jobs::file_url(line)?}else{PathBuf::from(line)};
                path.exists().then_some(path)
            }).collect::<Vec<_>>();
            if paths.is_empty(){self.fail(self.label("未能读取剪贴板图片或文件。图片可能超出 48 MB 限制，或剪贴板不可用。", "Could not read clipboard images or files. The image may exceed 48 MB, or the clipboard is unavailable."));}else{self.import(paths);}
        });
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
        let current = self.state.get();
        if current.dialog || current.settings || current.menu_open || current.importing > 0 {
            return;
        }
        if current.running {
            if current
                .started
                .is_some_and(|t| t.elapsed() >= Duration::from_millis(600))
            {
                current.cancel.store(true, Ordering::Relaxed);
                self.state.update(|m| m.stopping = true);
            }
            return;
        }
        if !rerun && (current.all_finished() || (!current.has_pending() && !current.has_retry())) {
            self.reveal(
                current
                    .output()
                    .or_else(|| current.rows.first().map(|r| r.path.clone())),
            );
            return;
        }
        if current.rows.is_empty() {
            return;
        }
        if current.options().save_mode == ghostie_core::SaveMode::Custom
            && current.options().custom_directory.trim().is_empty()
        {
            self.fail(self.label("请先选择输出目录", "Choose an output folder first"));
            return;
        }
        self.state.update(|m| m.dialog = true);
        self.spawn(async move {
            let options = self.state.with(|m| m.options().clone());
            if would_overwrite(&options) && !self.confirm().await {
                self.state.update(|m| {
                    m.dialog = false;
                    restore_safe_suffix(&mut m.config.active_mut().options);
                    m.changed();
                    m.widget_epoch += 1;
                    m.notice(
                        m.label(
                            "已取消覆盖；恢复安全后缀",
                            "Replacement cancelled; safe suffix restored",
                        ),
                        false,
                    );
                });
                self.persist(false);
                return;
            }
            let mut items = vec![];
            self.state.update(|m| {
                m.dialog = false;
                items = m.batch_items(rerun);
                m.running = !items.is_empty();
                m.started = Some(Instant::now());
                m.cancel = Arc::new(AtomicBool::new(false));
                m.message.clear();
            });
            if items.is_empty() {
                return;
            }
            let mut events = jobs::start(items, options, self.state.with(|m| m.cancel.clone()));
            while let Some(event) = events.recv().await {
                self.state.update(|m| m.event(event));
            }
            self.state.update(Model::disconnected);
        });
    }
}
