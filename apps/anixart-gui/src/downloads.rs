use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anixart_api::models::Episode;
use anixart_api::ApiClient;
use anixart_parsers::{ParsedVideo, Stream};
use serde::{Deserialize, Serialize};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, Semaphore};

use crate::runtime;
use crate::ui::episodes::{resolve, Resolved};

const MAX_CONCURRENT_DOWNLOADS: usize = 2;
const DOWNLOAD_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64; rv:132.0) Gecko/20100101 Firefox/132.0";

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Предпочитаемое качество видео при скачивании.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DownloadQuality {
    #[default]
    Best,
    P1080,
    P720,
    P480,
    P360,
}

impl DownloadQuality {
    pub const ALL: [Self; 5] = [Self::Best, Self::P1080, Self::P720, Self::P480, Self::P360];

    pub fn label(self) -> &'static str {
        match self {
            Self::Best => "Максимальное",
            Self::P1080 => "1080p",
            Self::P720 => "720p",
            Self::P480 => "480p",
            Self::P360 => "360p",
        }
    }

    pub fn as_key(self) -> &'static str {
        match self {
            Self::Best => "best",
            Self::P1080 => "1080p",
            Self::P720 => "720p",
            Self::P480 => "480p",
            Self::P360 => "360p",
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key {
            "1080p" => Self::P1080,
            "720p" => Self::P720,
            "480p" => Self::P480,
            "360p" => Self::P360,
            _ => Self::Best,
        }
    }

    pub fn as_index(self) -> u32 {
        match self {
            Self::Best => 0,
            Self::P1080 => 1,
            Self::P720 => 2,
            Self::P480 => 3,
            Self::P360 => 4,
        }
    }

    pub fn from_index(index: u32) -> Self {
        Self::ALL.get(index as usize).copied().unwrap_or(Self::Best)
    }

    pub fn target_height(self) -> Option<u32> {
        match self {
            Self::Best => None,
            Self::P1080 => Some(1080),
            Self::P720 => Some(720),
            Self::P480 => Some(480),
            Self::P360 => Some(360),
        }
    }
}

/// Ключ серии в рамках релиза и источника.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct EpisodeKey {
    pub release_id: i64,
    pub source_id: i64,
    pub position: i32,
}

/// Текущее состояние задачи загрузки.
#[derive(Debug, Clone, PartialEq)]
pub enum DownloadStatus {
    Queued,
    Resolving,
    Downloading {
        progress: Option<f64>,
        bytes_done: u64,
        bytes_total: Option<u64>,
        time_secs: Option<f64>,
    },
    Completed {
        path: PathBuf,
        size_bytes: u64,
    },
    Failed {
        message: String,
    },
    Cancelled,
}

impl DownloadStatus {
    pub fn is_active(&self) -> bool {
        matches!(
            self,
            Self::Queued | Self::Resolving | Self::Downloading { .. }
        )
    }
}

/// Параметры постановки серии в очередь загрузки.
#[derive(Debug, Clone)]
pub struct DownloadRequest {
    pub release_id: i64,
    pub release_title: String,
    pub voice_name: String,
    pub source_name: String,
    pub episode: Episode,
    pub quality: DownloadQuality,
    pub download_dir: PathBuf,
}

impl DownloadRequest {
    pub fn key(&self) -> EpisodeKey {
        EpisodeKey {
            release_id: self.release_id,
            source_id: self.episode.source_id,
            position: self.episode.position,
        }
    }
}

/// Элемент списка загрузок для UI.
#[derive(Debug, Clone)]
pub struct DownloadItem {
    pub id: u64,
    pub key: EpisodeKey,
    pub release_title: String,
    pub voice_name: String,
    pub source_name: String,
    pub episode_name: String,
    pub quality_label: String,
    pub status: DownloadStatus,
    pub request: Option<DownloadRequest>,
}

/// Персистентная запись о скачанной серии (`~/.local/share/anixart/downloads.json`).
#[derive(Debug, Clone, Serialize, Deserialize)]
struct DownloadedRecord {
    release_id: i64,
    source_id: i64,
    position: i32,
    release_title: String,
    voice_name: String,
    source_name: String,
    episode_name: String,
    quality_label: String,
    path: PathBuf,
    size_bytes: u64,
}

enum DownloadEvent {
    Resolving(u64),
    Quality {
        id: u64,
        label: String,
    },
    Progress {
        id: u64,
        progress: Option<f64>,
        bytes_done: u64,
        bytes_total: Option<u64>,
        time_secs: Option<f64>,
    },
    Completed {
        id: u64,
        path: PathBuf,
        size_bytes: u64,
    },
    Failed {
        id: u64,
        message: String,
    },
    Cancelled(u64),
}

struct TaskControl {
    cancel: Arc<AtomicBool>,
    notify: Arc<Notify>,
    child_pid: Arc<Mutex<Option<u32>>>,
}

impl TaskControl {
    fn cancel_now(&self) {
        self.cancel.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
        if let Ok(guard) = self.child_pid.lock() {
            if let Some(pid) = *guard {
                if pid > 0 && pid <= i32::MAX as u32 {
                    unsafe {
                        libc::kill(pid as libc::pid_t, libc::SIGTERM);
                    }
                }
            }
        }
    }
}

type ListenerList = Vec<(u64, Rc<dyn Fn()>)>;

struct ManagerInner {
    next_id: u64,
    next_listener_id: u64,
    items: Vec<DownloadItem>,
    by_key: HashMap<EpisodeKey, u64>,
    controls: HashMap<u64, TaskControl>,
    listeners: ListenerList,
    sender: async_channel::Sender<DownloadEvent>,
    receiver: Option<async_channel::Receiver<DownloadEvent>>,
    semaphore: Arc<Semaphore>,
}

impl std::fmt::Debug for ManagerInner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DownloadManager")
            .field("items", &self.items.len())
            .finish()
    }
}

/// Менеджер очереди загрузок и индекса скачанных серий (живёт в GTK-потоке).
#[derive(Clone, Debug)]
pub struct DownloadManager {
    inner: Rc<RefCell<ManagerInner>>,
    dispatcher_started: Rc<Cell<bool>>,
}

impl Default for DownloadManager {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadManager {
    pub fn new() -> Self {
        let (sender, receiver) = async_channel::unbounded();
        Self {
            inner: Rc::new(RefCell::new(ManagerInner {
                next_id: 1,
                next_listener_id: 1,
                items: Vec::new(),
                by_key: HashMap::new(),
                controls: HashMap::new(),
                listeners: Vec::new(),
                sender,
                receiver: Some(receiver),
                semaphore: Arc::new(Semaphore::new(MAX_CONCURRENT_DOWNLOADS)),
            })),
            dispatcher_started: Rc::new(Cell::new(false)),
        }
    }

    /// Загружает сохранённый список скачанных серий с диска (отбрасывая удалённые файлы).
    pub fn load_saved(&self) {
        let Some(path) = index_path() else {
            return;
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            return;
        };
        let records = match serde_json::from_str::<Vec<DownloadedRecord>>(&text) {
            Ok(records) => records,
            Err(_) => {
                let backup = path.with_extension("json.corrupt.bak");
                if !backup.exists() {
                    let _ = std::fs::copy(&path, &backup);
                }
                return;
            }
        };
        let mut inner = self.inner.borrow_mut();
        let mut pruned = false;
        for rec in records {
            if !rec.path.is_file() {
                pruned = true;
                continue;
            }
            let key = EpisodeKey {
                release_id: rec.release_id,
                source_id: rec.source_id,
                position: rec.position,
            };
            if inner.by_key.contains_key(&key) {
                continue;
            }
            let id = inner.next_id;
            inner.next_id = inner.next_id.wrapping_add(1);
            let size_bytes = std::fs::metadata(&rec.path)
                .map(|m| m.len())
                .unwrap_or(rec.size_bytes);
            inner.by_key.insert(key, id);
            inner.items.push(DownloadItem {
                id,
                key,
                release_title: rec.release_title,
                voice_name: rec.voice_name,
                source_name: rec.source_name,
                episode_name: rec.episode_name,
                quality_label: rec.quality_label,
                status: DownloadStatus::Completed {
                    path: rec.path,
                    size_bytes,
                },
                request: None,
            });
        }
        drop(inner);
        if pruned {
            self.persist_index();
        }
    }

    /// Отменяет все активные загрузки (вызывается при завершении приложения).
    pub fn cancel_all(&self) {
        let controls: Vec<TaskControl> = {
            let mut inner = self.inner.borrow_mut();
            for item in &mut inner.items {
                if item.status.is_active() {
                    item.status = DownloadStatus::Cancelled;
                }
            }
            inner.controls.drain().map(|(_, ctrl)| ctrl).collect()
        };
        for ctrl in controls {
            ctrl.cancel_now();
        }
    }

    /// Регистрирует обработчик изменений очереди. Возвращает токен для `unsubscribe`.
    pub fn subscribe(&self, listener: Rc<dyn Fn()>) -> u64 {
        self.ensure_dispatcher();
        let mut inner = self.inner.borrow_mut();
        let token = inner.next_listener_id;
        inner.next_listener_id = inner.next_listener_id.wrapping_add(1);
        inner.listeners.push((token, listener));
        token
    }

    /// Удаляет обработчик по токену (например, при `connect_destroy` виджета).
    pub fn unsubscribe(&self, token: u64) {
        self.inner
            .borrow_mut()
            .listeners
            .retain(|(id, _)| *id != token);
    }

    /// Возвращает снимок всех элементов (активные сверху, затем завершённые/ошибки).
    pub fn items(&self) -> Vec<DownloadItem> {
        let inner = self.inner.borrow();
        let mut list = inner.items.clone();
        list.sort_by(|a, b| {
            b.status
                .is_active()
                .cmp(&a.status.is_active())
                .then_with(|| b.id.cmp(&a.id))
        });
        list
    }

    /// Количество активных загрузок (в очереди, разрешаются или качаются).
    pub fn active_count(&self) -> usize {
        self.inner
            .borrow()
            .items
            .iter()
            .filter(|item| item.status.is_active())
            .count()
    }

    /// Текущий статус конкретной серии в памяти (O(1) без синхронного `stat()`).
    pub fn status_for(&self, key: EpisodeKey) -> Option<DownloadStatus> {
        let inner = self.inner.borrow();
        let id = *inner.by_key.get(&key)?;
        inner
            .items
            .iter()
            .find(|item| item.id == id)
            .map(|item| item.status.clone())
    }

    /// Локальный путь уже скачанной серии, если файл действительно существует на диске.
    /// Если файл был удалён вне приложения — очищает устаревшую запись.
    pub fn local_path(&self, key: EpisodeKey) -> Option<PathBuf> {
        let found = {
            let inner = self.inner.borrow();
            let id = *inner.by_key.get(&key)?;
            inner.items.iter().find_map(|item| {
                if item.id != id {
                    return None;
                }
                match &item.status {
                    DownloadStatus::Completed { path, .. } => Some((id, path.clone())),
                    _ => None,
                }
            })
        };
        let (id, path) = found?;
        if path.is_file() {
            Some(path)
        } else {
            self.remove(id, false);
            None
        }
    }

    /// Ставит серию в очередь скачивания. Возвращает `id` задачи.
    pub fn enqueue(&self, client: ApiClient, request: DownloadRequest) -> u64 {
        self.ensure_dispatcher();
        let key = request.key();
        let (id, sender, semaphore, cancel, notify, child_pid) = {
            let mut inner = self.inner.borrow_mut();
            if let Some(&existing_id) = inner.by_key.get(&key) {
                if let Some(existing) = inner.items.iter().find(|item| item.id == existing_id) {
                    match &existing.status {
                        DownloadStatus::Queued
                        | DownloadStatus::Resolving
                        | DownloadStatus::Downloading { .. } => return existing.id,
                        DownloadStatus::Completed { path, .. } if path.is_file() => {
                            return existing.id
                        }
                        _ => {}
                    }
                }
            }
            inner.items.retain(|item| item.key != key);

            let id = inner.next_id;
            inner.next_id = inner.next_id.wrapping_add(1);
            let episode_name = display_episode_name(&request.episode);
            inner.by_key.insert(key, id);
            inner.items.push(DownloadItem {
                id,
                key,
                release_title: request.release_title.clone(),
                voice_name: request.voice_name.clone(),
                source_name: request.source_name.clone(),
                episode_name,
                quality_label: request.quality.label().to_owned(),
                status: DownloadStatus::Queued,
                request: Some(request.clone()),
            });

            let cancel = Arc::new(AtomicBool::new(false));
            let notify = Arc::new(Notify::new());
            let child_pid = Arc::new(Mutex::new(None));
            inner.controls.insert(
                id,
                TaskControl {
                    cancel: cancel.clone(),
                    notify: notify.clone(),
                    child_pid: child_pid.clone(),
                },
            );
            (
                id,
                inner.sender.clone(),
                inner.semaphore.clone(),
                cancel,
                notify,
                child_pid,
            )
        };

        self.notify();

        runtime::spawn(async move {
            run_download_task(
                id, client, request, semaphore, cancel, notify, child_pid, sender,
            )
            .await;
        });

        id
    }

    /// Отменяет активную загрузку.
    pub fn cancel(&self, id: u64) {
        let mut changed = false;
        {
            let mut inner = self.inner.borrow_mut();
            if let Some(control) = inner.controls.remove(&id) {
                control.cancel_now();
            }
            if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                if item.status.is_active() {
                    item.status = DownloadStatus::Cancelled;
                    changed = true;
                }
            }
        }
        if changed {
            self.notify();
        }
    }

    /// Повторяет неудавшуюся или отменённую загрузку.
    pub fn retry(&self, id: u64, client: ApiClient) {
        let request = {
            let inner = self.inner.borrow();
            inner
                .items
                .iter()
                .find(|item| item.id == id)
                .and_then(|item| item.request.clone())
        };
        if let Some(request) = request {
            self.enqueue(client, request);
        }
    }

    /// Удаляет запись из менеджера (и опционально удаляет `.mp4` файл с диска, не переходя по симлинкам).
    pub fn remove(&self, id: u64, delete_file: bool) {
        let path_to_delete = {
            let mut inner = self.inner.borrow_mut();
            if let Some(control) = inner.controls.remove(&id) {
                control.cancel_now();
            }
            let path = if delete_file {
                inner.items.iter().find_map(|item| {
                    if item.id != id {
                        return None;
                    }
                    match &item.status {
                        DownloadStatus::Completed { path, .. } => Some(path.clone()),
                        _ => None,
                    }
                })
            } else {
                None
            };
            if let Some(pos) = inner.items.iter().position(|item| item.id == id) {
                let removed = inner.items.remove(pos);
                if inner.by_key.get(&removed.key) == Some(&id) {
                    inner.by_key.remove(&removed.key);
                }
            }
            path
        };

        if let Some(path) = path_to_delete {
            let is_regular_mp4 = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
                && std::fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_file());
            if is_regular_mp4 {
                let _ = std::fs::remove_file(&path);
            }
        }
        self.persist_index();
        self.notify();
    }

    /// Убирает из списка все завершённые с ошибкой и отменённые задачи.
    pub fn clear_failed(&self) {
        let mut inner = self.inner.borrow_mut();
        let before = inner.items.len();
        let inner_ref = &mut *inner;
        let items = &mut inner_ref.items;
        let by_key = &mut inner_ref.by_key;
        items.retain(|item| {
            let drop_it = matches!(
                item.status,
                DownloadStatus::Failed { .. } | DownloadStatus::Cancelled
            );
            if drop_it && by_key.get(&item.key) == Some(&item.id) {
                by_key.remove(&item.key);
            }
            !drop_it
        });
        let changed = inner.items.len() != before;
        drop(inner);
        if changed {
            self.notify();
        }
    }

    fn ensure_dispatcher(&self) {
        if self.dispatcher_started.replace(true) {
            return;
        }
        let receiver = self.inner.borrow_mut().receiver.take();
        let Some(receiver) = receiver else {
            return;
        };
        let manager = self.clone();
        glib::spawn_future_local(async move {
            while let Ok(event) = receiver.recv().await {
                manager.apply_event(event);
            }
        });
    }

    fn apply_event(&self, event: DownloadEvent) {
        let mut persist = false;
        let mut orphan_path: Option<PathBuf> = None;
        {
            let mut inner = self.inner.borrow_mut();
            match event {
                DownloadEvent::Resolving(id) => {
                    if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                        if item.status.is_active() {
                            item.status = DownloadStatus::Resolving;
                        }
                    }
                }
                DownloadEvent::Quality { id, label } => {
                    if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                        item.quality_label = label;
                    }
                }
                DownloadEvent::Progress {
                    id,
                    progress,
                    bytes_done,
                    bytes_total,
                    time_secs,
                } => {
                    if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                        if item.status.is_active() {
                            item.status = DownloadStatus::Downloading {
                                progress,
                                bytes_done,
                                bytes_total,
                                time_secs,
                            };
                        }
                    }
                }
                DownloadEvent::Completed {
                    id,
                    path,
                    size_bytes,
                } => {
                    inner.controls.remove(&id);
                    match inner.items.iter_mut().find(|item| item.id == id) {
                        Some(item) if !matches!(item.status, DownloadStatus::Cancelled) => {
                            item.status = DownloadStatus::Completed { path, size_bytes };
                            persist = true;
                        }
                        _ => {
                            // Задача уже отменена или удалена — не оставляем бесхозный файл на диске.
                            orphan_path = Some(path);
                        }
                    }
                }
                DownloadEvent::Failed { id, message } => {
                    inner.controls.remove(&id);
                    if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                        if !matches!(item.status, DownloadStatus::Cancelled) {
                            item.status = DownloadStatus::Failed { message };
                        }
                    }
                }
                DownloadEvent::Cancelled(id) => {
                    inner.controls.remove(&id);
                    if let Some(item) = inner.items.iter_mut().find(|item| item.id == id) {
                        item.status = DownloadStatus::Cancelled;
                    }
                }
            }
        }
        if let Some(path) = orphan_path {
            let _ = std::fs::remove_file(path);
        }
        if persist {
            self.persist_index();
        }
        self.notify();
    }

    fn notify(&self) {
        let listeners: Vec<Rc<dyn Fn()>> = self
            .inner
            .borrow()
            .listeners
            .iter()
            .map(|(_, cb)| cb.clone())
            .collect();
        for cb in listeners {
            cb();
        }
    }

    fn persist_index(&self) {
        let Some(path) = index_path() else {
            return;
        };
        let records: Vec<DownloadedRecord> = self
            .inner
            .borrow()
            .items
            .iter()
            .filter_map(|item| match &item.status {
                DownloadStatus::Completed {
                    path: file_path,
                    size_bytes,
                } => Some(DownloadedRecord {
                    release_id: item.key.release_id,
                    source_id: item.key.source_id,
                    position: item.key.position,
                    release_title: item.release_title.clone(),
                    voice_name: item.voice_name.clone(),
                    source_name: item.source_name.clone(),
                    episode_name: item.episode_name.clone(),
                    quality_label: item.quality_label.clone(),
                    path: file_path.clone(),
                    size_bytes: *size_bytes,
                }),
                _ => None,
            })
            .collect();
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let Ok(json) = serde_json::to_string_pretty(&records) else {
            return;
        };
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = path.with_extension(format!("json.tmp.{}.{seq}", std::process::id()));
        let ok = (|| -> std::io::Result<()> {
            let mut file = std::fs::File::create(&tmp)?;
            file.write_all(json.as_bytes())?;
            file.sync_all()?;
            drop(file);
            std::fs::rename(&tmp, &path)?;
            Ok(())
        })()
        .is_ok();
        if !ok {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

fn index_path() -> Option<PathBuf> {
    let dir = std::env::var("XDG_DATA_HOME")
        .ok()
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var("HOME")
                .ok()
                .filter(|s| !s.is_empty())
                .map(|home| PathBuf::from(home).join(".local").join("share"))
        })?;
    Some(dir.join("anixart").join("downloads.json"))
}

fn display_episode_name(episode: &Episode) -> String {
    let name = episode.name.trim();
    if name.is_empty() {
        format!("Серия {}", episode.position)
    } else if name.starts_with(&episode.position.to_string()) {
        name.to_owned()
    } else {
        format!("{}. {name}", episode.position)
    }
}

/// Очищает компонент имени файла от недопустимых символов и ограничивает длину по байтам UTF-8
/// (≤ 140 байт, чтобы итоговое имя с префиксом и `.part.<id>.mp4` никогда не превышало `NAME_MAX = 255`).
pub fn sanitize_filename(name: &str) -> String {
    const MAX_BYTES: usize = 140;
    let mut out = String::with_capacity(name.len().min(MAX_BYTES));
    let mut prev_space = false;
    for ch in name.chars() {
        let bad = matches!(ch, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
            || ch.is_control();
        let next = if bad || ch.is_whitespace() {
            if prev_space || out.is_empty() {
                continue;
            }
            prev_space = true;
            ' '
        } else {
            prev_space = false;
            ch
        };
        if out.len() + next.len_utf8() > MAX_BYTES {
            break;
        }
        out.push(next);
    }
    let trimmed = out.trim_matches(|c: char| c == ' ' || c == '.');
    if trimmed.is_empty() {
        "Unknown".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Итоговый путь сохранения серии: `<dir>/<Релиз>/<Озвучка (Источник)>/01 - <Название>.mp4`.
pub fn build_output_path(request: &DownloadRequest) -> PathBuf {
    let release_dir = sanitize_filename(&request.release_title);
    let voice_raw = if request.source_name.trim().is_empty() {
        request.voice_name.clone()
    } else {
        format!("{} ({})", request.voice_name.trim(), request.source_name.trim())
    };
    let voice_dir = sanitize_filename(&voice_raw);
    let ep_name = sanitize_filename(request.episode.name.trim());
    let file_stem = if ep_name == "Unknown" {
        format!(
            "{:02} - Серия {}",
            request.episode.position, request.episode.position
        )
    } else {
        format!("{:02} - {ep_name}", request.episode.position)
    };
    request
        .download_dir
        .join(release_dir)
        .join(voice_dir)
        .join(format!("{file_stem}.mp4"))
}

/// Проверяет, что URL использует безопасную схему `http` или `https` и содержит хост.
pub fn is_http_url(url: &str) -> bool {
    url::Url::parse(url)
        .ok()
        .is_some_and(|u| matches!(u.scheme(), "http" | "https") && u.host_str().is_some())
}

fn same_origin(a: &str, b: &str) -> bool {
    let (Ok(ua), Ok(ub)) = (url::Url::parse(a), url::Url::parse(b)) else {
        return false;
    };
    ua.scheme() == ub.scheme()
        && ua.host_str() == ub.host_str()
        && ua.port_or_known_default() == ub.port_or_known_default()
}

/// Числовая высота разрешения из строки качества (`"1080p"` → `1080`).
pub fn parse_quality_height(quality: &str) -> u32 {
    let digits: String = quality
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect();
    if let Ok(val) = digits.parse::<u32>() {
        if val >= 144 {
            return val;
        }
    }
    let lower = quality.to_ascii_lowercase();
    if lower.contains("4k") || lower.contains("uhd") {
        2160
    } else if lower.contains("fullhd") || lower.contains("fhd") {
        1080
    } else if lower.contains("hd") {
        720
    } else if lower.contains("sd") {
        480
    } else {
        0
    }
}

/// Выбирает оптимальный поток из `streams` под заданное предпочтение качества.
pub fn pick_stream(streams: &[Stream], pref: DownloadQuality) -> Option<&Stream> {
    if streams.is_empty() {
        return None;
    }
    let Some(target) = pref.target_height() else {
        return streams
            .iter()
            .max_by_key(|s| parse_quality_height(&s.quality));
    };
    if let Some(exact) = streams
        .iter()
        .find(|s| parse_quality_height(&s.quality) == target)
    {
        return Some(exact);
    }
    if let Some(below) = streams
        .iter()
        .filter(|s| {
            let h = parse_quality_height(&s.quality);
            h > 0 && h <= target
        })
        .max_by_key(|s| parse_quality_height(&s.quality))
    {
        return Some(below);
    }
    if let Some(above) = streams
        .iter()
        .filter(|s| parse_quality_height(&s.quality) > target)
        .min_by_key(|s| parse_quality_height(&s.quality))
    {
        return Some(above);
    }
    streams.first()
}

/// Является ли URL HLS-плейлистом (`.m3u8`).
pub fn is_hls_url(url: &str) -> bool {
    let base = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    base.ends_with(".m3u8") || base.contains(":hls:") || base.contains(".m3u8/")
}

/// Суммирует длительность сегментов `#EXTINF:` в тексте медиа-плейлиста HLS.
pub fn parse_hls_duration(playlist: &str) -> Option<f64> {
    let mut total = 0.0f64;
    let mut count = 0usize;
    for line in playlist.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("#EXTINF:") {
            let num = rest.split(',').next().unwrap_or("").trim();
            if let Ok(sec) = num.parse::<f64>() {
                if sec.is_finite() && sec > 0.0 {
                    total += sec;
                    count += 1;
                }
            }
        }
    }
    if count > 0 && total > 0.0 {
        Some(total)
    } else {
        None
    }
}

fn first_hls_variant_url(master: &str, base_url: &str) -> Option<String> {
    let mut expect_uri = false;
    for line in master.lines() {
        let line = line.trim();
        if line.starts_with("#EXT-X-STREAM-INF") {
            expect_uri = true;
            continue;
        }
        if expect_uri && !line.is_empty() && !line.starts_with('#') {
            if let Ok(base) = url::Url::parse(base_url) {
                if let Ok(joined) = base.join(line) {
                    return Some(joined.to_string());
                }
            }
            return Some(line.to_owned());
        }
    }
    None
}

/// Форматирует размер файла (`124.5 МБ`).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} ГБ", b / GB)
    } else if b >= MB {
        format!("{:.1} МБ", b / MB)
    } else if b >= KB {
        format!("{:.0} КБ", b / KB)
    } else {
        format!("{bytes} Б")
    }
}

/// Форматирует длительность в `MM:SS` или `H:MM:SS`.
pub fn format_duration(secs: f64) -> String {
    let total = secs.max(0.0) as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_download_task(
    id: u64,
    client: ApiClient,
    request: DownloadRequest,
    semaphore: Arc<Semaphore>,
    cancel: Arc<AtomicBool>,
    notify: Arc<Notify>,
    child_pid: Arc<Mutex<Option<u32>>>,
    sender: async_channel::Sender<DownloadEvent>,
) {
    let permit = tokio::select! {
        biased;
        _ = notify.notified() => None,
        res = semaphore.acquire_owned() => res.ok(),
    };
    let Some(_permit) = permit else {
        let _ = sender.send(DownloadEvent::Cancelled(id)).await;
        return;
    };
    if cancel.load(Ordering::SeqCst) {
        let _ = sender.send(DownloadEvent::Cancelled(id)).await;
        return;
    }

    let _ = sender.send(DownloadEvent::Resolving(id)).await;
    let resolved = tokio::select! {
        biased;
        _ = notify.notified() => Err(DownloadErr::Cancelled),
        res = resolve(&client, request.release_id, &request.episode) => match res {
            Ok(Resolved::Video { parsed, .. }) => Ok(*parsed),
            Ok(Resolved::External { .. }) => Err(DownloadErr::Message(
                "Источник отдаёт только внешний iframe — скачать напрямую нельзя".to_owned(),
            )),
            Err(message) => Err(DownloadErr::Message(message)),
        }
    };

    let parsed = match resolved {
        Ok(parsed) => parsed,
        Err(DownloadErr::Cancelled) => {
            let _ = sender.send(DownloadEvent::Cancelled(id)).await;
            return;
        }
        Err(DownloadErr::Message(message)) => {
            let _ = sender.send(DownloadEvent::Failed { id, message }).await;
            return;
        }
    };

    if cancel.load(Ordering::SeqCst) {
        let _ = sender.send(DownloadEvent::Cancelled(id)).await;
        return;
    }

    let Some(stream) = pick_stream(&parsed.streams, request.quality).cloned() else {
        let _ = sender
            .send(DownloadEvent::Failed {
                id,
                message: "Нет доступных видеопотоков".to_owned(),
            })
            .await;
        return;
    };

    if !is_http_url(&stream.url) {
        let _ = sender
            .send(DownloadEvent::Failed {
                id,
                message: "Неподдерживаемая схема URL видеопотока".to_owned(),
            })
            .await;
        return;
    }

    let _ = sender
        .send(DownloadEvent::Quality {
            id,
            label: stream.quality.clone(),
        })
        .await;

    let dest = build_output_path(&request);
    if let Some(parent) = dest.parent() {
        if let Err(err) = tokio::fs::create_dir_all(parent).await {
            let _ = sender
                .send(DownloadEvent::Failed {
                    id,
                    message: format!("Не удалось создать папку: {err}"),
                })
                .await;
            return;
        }
    }
    let part = dest.with_extension(format!("part.{id}.mp4"));

    let outcome = if is_hls_url(&stream.url) {
        download_hls(
            id, &stream.url, &parsed, &part, &cancel, &notify, &child_pid, &sender,
        )
        .await
    } else {
        match download_direct(id, &stream.url, &parsed, &part, &cancel, &notify, &sender).await {
            Ok(DirectOutcome::Done(size)) => Ok(size),
            Ok(DirectOutcome::IsHls) => {
                let _ = tokio::fs::remove_file(&part).await;
                download_hls(
                    id, &stream.url, &parsed, &part, &cancel, &notify, &child_pid, &sender,
                )
                .await
            }
            Err(err) => Err(err),
        }
    };

    match outcome {
        Ok(size_bytes) => {
            if cancel.load(Ordering::SeqCst) {
                let _ = tokio::fs::remove_file(&part).await;
                let _ = sender.send(DownloadEvent::Cancelled(id)).await;
                return;
            }
            if let Err(err) = tokio::fs::rename(&part, &dest).await {
                let _ = tokio::fs::remove_file(&part).await;
                let _ = sender
                    .send(DownloadEvent::Failed {
                        id,
                        message: format!("Не удалось сохранить файл: {err}"),
                    })
                    .await;
                return;
            }
            let final_size = tokio::fs::metadata(&dest)
                .await
                .map(|m| m.len())
                .unwrap_or(size_bytes);
            let _ = sender
                .send(DownloadEvent::Completed {
                    id,
                    path: dest,
                    size_bytes: final_size,
                })
                .await;
        }
        Err(DownloadErr::Cancelled) => {
            let _ = tokio::fs::remove_file(&part).await;
            let _ = sender.send(DownloadEvent::Cancelled(id)).await;
        }
        Err(DownloadErr::Message(message)) => {
            let _ = tokio::fs::remove_file(&part).await;
            let _ = sender.send(DownloadEvent::Failed { id, message }).await;
        }
    }
}

enum DirectOutcome {
    Done(u64),
    IsHls,
}

enum DownloadErr {
    Cancelled,
    Message(String),
}

fn build_http_client() -> Result<reqwest::Client, DownloadErr> {
    reqwest::Client::builder()
        .user_agent(DOWNLOAD_USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .read_timeout(Duration::from_secs(60))
        .build()
        .map_err(|e| DownloadErr::Message(format!("HTTP-клиент: {e}")))
}

fn apply_headers(
    mut req: reqwest::RequestBuilder,
    parsed: &ParsedVideo,
    include_cookie: bool,
) -> reqwest::RequestBuilder {
    if let Some(referer) = &parsed.referer {
        req = req.header("Referer", clean_header_value(referer));
    }
    if include_cookie {
        if let Some(cookie) = &parsed.cookie {
            req = req.header("Cookie", clean_header_value(cookie));
        }
    }
    req
}

async fn download_direct(
    id: u64,
    url: &str,
    parsed: &ParsedVideo,
    part: &Path,
    cancel: &Arc<AtomicBool>,
    notify: &Arc<Notify>,
    sender: &async_channel::Sender<DownloadEvent>,
) -> Result<DirectOutcome, DownloadErr> {
    let http = build_http_client()?;
    let mut response = tokio::select! {
        biased;
        _ = notify.notified() => return Err(DownloadErr::Cancelled),
        res = apply_headers(http.get(url), parsed, true).send() => {
            res.map_err(|e| DownloadErr::Message(format!("Сеть: {}", e.without_url())))?
        }
    };

    if !response.status().is_success() {
        return Err(DownloadErr::Message(format!(
            "Сервер вернул HTTP {}",
            response.status().as_u16()
        )));
    }

    if let Some(ct) = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
    {
        if ct.to_ascii_lowercase().contains("mpegurl") {
            return Ok(DirectOutcome::IsHls);
        }
    }

    let total = response.content_length();
    let mut file = tokio::fs::File::create(part)
        .await
        .map_err(|e| DownloadErr::Message(format!("Не удалось открыть файл: {e}")))?;

    let mut done = 0u64;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut first_chunk = true;

    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(DownloadErr::Cancelled);
        }
        let next_chunk = tokio::select! {
            biased;
            _ = notify.notified() => return Err(DownloadErr::Cancelled),
            res = response.chunk() => {
                res.map_err(|e| DownloadErr::Message(format!("Обрыв загрузки: {}", e.without_url())))?
            }
        };
        let Some(chunk) = next_chunk else {
            break;
        };
        if first_chunk {
            first_chunk = false;
            if chunk.starts_with(b"#EXTM3U") {
                return Ok(DirectOutcome::IsHls);
            }
        }
        file.write_all(&chunk)
            .await
            .map_err(|e| DownloadErr::Message(format!("Ошибка записи на диск: {e}")))?;
        done = done.saturating_add(chunk.len() as u64);

        if last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = Instant::now();
            let progress = total
                .filter(|&t| t > 0)
                .map(|t| (done as f64 / t as f64).clamp(0.0, 1.0));
            let _ = sender
                .send(DownloadEvent::Progress {
                    id,
                    progress,
                    bytes_done: done,
                    bytes_total: total,
                    time_secs: None,
                })
                .await;
        }
    }

    file.flush()
        .await
        .map_err(|e| DownloadErr::Message(format!("Ошибка сохранения: {e}")))?;

    if done == 0 {
        return Err(DownloadErr::Message("Сервер вернул пустой файл".to_owned()));
    }
    if let Some(expected) = total.filter(|&t| t > 0) {
        if done < expected {
            return Err(DownloadErr::Message(format!(
                "Загрузка оборвалась ({} из {})",
                format_bytes(done),
                format_bytes(expected)
            )));
        }
    }
    Ok(DirectOutcome::Done(done))
}

async fn estimate_hls_duration(url: &str, parsed: &ParsedVideo) -> Option<f64> {
    let http = reqwest::Client::builder()
        .user_agent(DOWNLOAD_USER_AGENT)
        .timeout(Duration::from_secs(6))
        .build()
        .ok()?;
    let text = apply_headers(http.get(url), parsed, true)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    if let Some(dur) = parse_hls_duration(&text) {
        return Some(dur);
    }
    let variant_url = first_hls_variant_url(&text, url)?;
    if !is_http_url(&variant_url) {
        return None;
    }
    let keep_cookie = same_origin(url, &variant_url);
    let variant_text = apply_headers(http.get(&variant_url), parsed, keep_cookie)
        .send()
        .await
        .ok()?
        .text()
        .await
        .ok()?;
    parse_hls_duration(&variant_text)
}

fn clean_header_value(val: &str) -> String {
    val.chars().filter(|&c| c != '\r' && c != '\n').collect()
}

fn safe_ffmpeg_output_path(part: &Path) -> PathBuf {
    if part.is_absolute() {
        part.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(part)
    } else {
        PathBuf::from(".").join(part)
    }
}

#[allow(clippy::too_many_arguments)]
async fn download_hls(
    id: u64,
    url: &str,
    parsed: &ParsedVideo,
    part: &Path,
    cancel: &Arc<AtomicBool>,
    notify: &Arc<Notify>,
    child_pid: &Arc<Mutex<Option<u32>>>,
    sender: &async_channel::Sender<DownloadEvent>,
) -> Result<u64, DownloadErr> {
    let total_duration = tokio::select! {
        biased;
        _ = notify.notified() => return Err(DownloadErr::Cancelled),
        dur = estimate_hls_duration(url, parsed) => dur,
    };
    if cancel.load(Ordering::SeqCst) {
        return Err(DownloadErr::Cancelled);
    }

    let url = url.to_owned();
    let parsed = parsed.clone();
    let part = safe_ffmpeg_output_path(part);
    let cancel = cancel.clone();
    let child_pid = child_pid.clone();
    let sender = sender.clone();

    tokio::task::spawn_blocking(move || {
        run_ffmpeg_hls(
            id,
            &url,
            &parsed,
            &part,
            total_duration,
            &cancel,
            &child_pid,
            &sender,
        )
    })
    .await
    .map_err(|e| DownloadErr::Message(format!("Фоновая задача: {e}")))?
}

#[allow(clippy::too_many_arguments)]
fn run_ffmpeg_hls(
    id: u64,
    url: &str,
    parsed: &ParsedVideo,
    part: &Path,
    total_duration: Option<f64>,
    cancel: &Arc<AtomicBool>,
    child_pid: &Arc<Mutex<Option<u32>>>,
    sender: &async_channel::Sender<DownloadEvent>,
) -> Result<u64, DownloadErr> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-hide_banner", "-loglevel", "error", "-nostats", "-y"]);
    // Ограничиваем протоколы (без file:/concat: LFI) и ставим сетевой read/write timeout 60s.
    cmd.args(["-protocol_whitelist", "http,https,tcp,tls,crypto"]);
    cmd.args(["-rw_timeout", "60000000"]);
    cmd.args(["-user_agent", DOWNLOAD_USER_AGENT]);

    let mut headers = String::new();
    if let Some(referer) = &parsed.referer {
        headers.push_str("Referer: ");
        headers.push_str(&clean_header_value(referer));
        headers.push_str("\r\n");
    }
    if let Some(cookie) = &parsed.cookie {
        headers.push_str("Cookie: ");
        headers.push_str(&clean_header_value(cookie));
        headers.push_str("\r\n");
    }
    if !headers.is_empty() {
        cmd.args(["-headers", &headers]);
    }

    cmd.args(["-i", url])
        .args(["-c", "copy", "-movflags", "+faststart"])
        .args(["-progress", "pipe:1", "-f", "mp4"])
        .arg(part)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let mut child = cmd.spawn().map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            DownloadErr::Message(
                "Не найден ffmpeg в PATH — нужен для скачивания HLS (.m3u8) серий".to_owned(),
            )
        } else {
            DownloadErr::Message(format!("Не удалось запустить ffmpeg: {err}"))
        }
    })?;

    if let Ok(mut guard) = child_pid.lock() {
        *guard = Some(child.id());
    }
    if cancel.load(Ordering::SeqCst) {
        let _ = child.kill();
        if let Ok(mut guard) = child_pid.lock() {
            *guard = None;
        }
        let _ = child.wait();
        return Err(DownloadErr::Cancelled);
    }

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let stderr_handle = std::thread::spawn(move || {
        let mut buf = String::new();
        if let Some(mut err_pipe) = stderr {
            use std::io::Read;
            let _ = err_pipe.read_to_string(&mut buf);
        }
        buf
    });

    let mut bytes_done = 0u64;
    let mut time_secs = 0.0f64;
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    if let Some(out) = stdout {
        let reader = BufReader::new(out);
        for line in reader.lines().map_while(Result::ok) {
            if cancel.load(Ordering::SeqCst) {
                let _ = child.kill();
                break;
            }
            if let Some(val) = line.strip_prefix("total_size=") {
                if let Ok(sz) = val.trim().parse::<u64>() {
                    bytes_done = sz;
                }
            } else if let Some(val) = line.strip_prefix("out_time_us=") {
                if let Ok(us) = val.trim().parse::<i64>() {
                    if us >= 0 {
                        time_secs = us as f64 / 1_000_000.0;
                    }
                }
            } else if let Some(val) = line.strip_prefix("out_time_ms=") {
                if let Ok(us) = val.trim().parse::<i64>() {
                    if us >= 0 && time_secs <= 0.0 {
                        time_secs = us as f64 / 1_000_000.0;
                    }
                }
            } else if line.starts_with("progress=")
                && last_emit.elapsed() >= Duration::from_millis(220)
            {
                last_emit = Instant::now();
                let progress = total_duration
                    .filter(|&d| d > 0.0)
                    .map(|d| (time_secs / d).clamp(0.0, 0.99));
                let _ = sender.send_blocking(DownloadEvent::Progress {
                    id,
                    progress,
                    bytes_done,
                    bytes_total: None,
                    time_secs: if time_secs > 0.0 {
                        Some(time_secs)
                    } else {
                        None
                    },
                });
            }
        }
    }

    if cancel.load(Ordering::SeqCst) {
        let _ = child.kill();
    }
    // Очищаем PID строго ДО child.wait(), чтобы исключить гонку переиспользования PID ядром.
    if let Ok(mut guard) = child_pid.lock() {
        *guard = None;
    }
    let status = child
        .wait()
        .map_err(|e| DownloadErr::Message(format!("ffmpeg wait: {e}")))?;
    let stderr_text = stderr_handle.join().unwrap_or_default();

    if cancel.load(Ordering::SeqCst) {
        return Err(DownloadErr::Cancelled);
    }
    if !status.success() {
        let first_err = stderr_text
            .lines()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("ошибка ffmpeg");
        return Err(DownloadErr::Message(format!("ffmpeg: {}", first_err.trim())));
    }

    let final_size = std::fs::metadata(part).map(|m| m.len()).unwrap_or(bytes_done);
    if final_size == 0 {
        return Err(DownloadErr::Message("ffmpeg сохранил пустой файл".to_owned()));
    }
    Ok(final_size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_filenames_safely_and_limits_utf8_bytes() {
        assert_eq!(sanitize_filename("Re:Zero / 2 сезон?"), "Re Zero 2 сезон");
        assert_eq!(sanitize_filename("...///..."), "Unknown");
        assert_eq!(sanitize_filename("  Обычное   название. "), "Обычное название");
        let long_cjk = "進撃の巨人".repeat(30);
        let safe = sanitize_filename(&long_cjk);
        assert!(safe.len() <= 140);
        assert!(!safe.is_empty());
    }

    #[test]
    fn output_path_distinguishes_sources() {
        let req1 = DownloadRequest {
            release_id: 1,
            release_title: "Аниме".into(),
            voice_name: "AniDUB".into(),
            source_name: "Kodik".into(),
            episode: Episode {
                position: 1,
                name: "1 серия".into(),
                ..Episode::default()
            },
            quality: DownloadQuality::Best,
            download_dir: PathBuf::from("/tmp/dl"),
        };
        let mut req2 = req1.clone();
        req2.source_name = "Sibnet".into();
        assert_ne!(build_output_path(&req1), build_output_path(&req2));
    }

    #[test]
    fn parses_quality_heights_and_picks_best() {
        let streams = vec![
            Stream {
                quality: "360p".into(),
                url: "https://ex/360.mp4".into(),
            },
            Stream {
                quality: "720p".into(),
                url: "https://ex/720.m3u8".into(),
            },
            Stream {
                quality: "1080p".into(),
                url: "https://ex/1080.m3u8".into(),
            },
        ];
        assert_eq!(
            pick_stream(&streams, DownloadQuality::Best).unwrap().quality,
            "1080p"
        );
        assert_eq!(
            pick_stream(&streams, DownloadQuality::P720).unwrap().quality,
            "720p"
        );
        assert_eq!(
            pick_stream(&streams, DownloadQuality::P480).unwrap().quality,
            "360p"
        );
    }

    #[test]
    fn detects_hls_and_parses_extinf_duration() {
        assert!(is_hls_url("https://cdn.example/video:hls:manifest.m3u8?tok=1"));
        assert!(!is_hls_url("https://cdn.example/video.mp4?token=abc"));
        assert!(is_http_url("https://cdn.example/a.mp4"));
        assert!(!is_http_url("file:///etc/passwd"));

        let playlist = "#EXTM3U\n#EXTINF:4.004,\nseg1.ts\n#EXTINF:5.5,\nseg2.ts\n#EXT-X-ENDLIST\n";
        let dur = parse_hls_duration(playlist).unwrap();
        assert!((dur - 9.504).abs() < 1e-6);
    }

    #[test]
    fn formats_bytes_and_duration() {
        assert_eq!(format_bytes(512), "512 Б");
        assert_eq!(format_bytes(2048), "2 КБ");
        assert_eq!(format_bytes(15 * 1024 * 1024), "15.0 МБ");
        assert_eq!(format_duration(125.0), "02:05");
        assert_eq!(format_duration(3665.0), "1:01:05");
    }
}
