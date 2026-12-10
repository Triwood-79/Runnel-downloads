use crate::{AppState, platform};
use reservoir_core::{
    Settings,
    capture::{Kind, classify, excluded_process, parse_cf_html},
    items::{Capture, Item, Source},
};
use serde::Serialize;
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Sender},
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
#[derive(Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickContext {
    pub item: Option<Item>,
    pub source: Source,
    pub previous_id: Option<String>,
    pub topic: String,
    pub return_window: usize,
}
pub struct Runtime {
    hotkeys: Sender<HotkeyCommand>,
    pub conflicts: Arc<Mutex<Vec<String>>>,
    pub quick: Mutex<QuickContext>,
    pub busy: AtomicBool,
    notice_state: Mutex<NoticeState>,
    pub notice_anchor: Mutex<Option<(i32, i32)>>,
}
enum HotkeyCommand {
    Rebind(Settings),
    Record { token: String, ready: Sender<()> },
    Release(Option<String>),
}
const RECORDING_LEASE: Duration = Duration::from_secs(5);
#[derive(Default)]
struct RecordingLease(Option<(String, Instant)>);
impl RecordingLease {
    fn renew(&mut self, token: String, now: Instant) -> bool {
        let was_active = self.0.is_some();
        self.0 = Some((token, now));
        !was_active
    }
    fn release(&mut self, token: Option<&str>) -> bool {
        if self
            .0
            .as_ref()
            .is_some_and(|(current, _)| token.is_none_or(|id| id == current))
        {
            self.0 = None;
            true
        } else {
            false
        }
    }
    fn expire(&mut self, now: Instant) -> bool {
        if self
            .0
            .as_ref()
            .is_some_and(|(_, renewed)| now.duration_since(*renewed) >= RECORDING_LEASE)
        {
            self.0 = None;
            true
        } else {
            false
        }
    }
    fn active(&self) -> bool {
        self.0.is_some()
    }
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
    pub generation: u64,
    pub key: String,
    pub item_id: Option<String>,
    pub topic: String,
}
// Keep successful registrations untouched; retry only keys Windows rejected.
fn register_pending_hotkeys(
    pending: &mut Vec<(i32, String)>,
    mut register: impl FnMut(i32, reservoir_core::capture::Hotkey) -> bool,
) -> Vec<String> {
    pending.retain(|(id, key)| {
        !reservoir_core::capture::parse_hotkey(key).is_some_and(|parsed| register(*id, parsed))
    });
    pending.iter().map(|(_, key)| key.clone()).collect()
}
pub fn initialize(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    // Preloaded WebViews can invoke capture commands as soon as they mount.
    let (sender, receiver) = mpsc::channel::<HotkeyCommand>();
    let conflicts = Arc::new(Mutex::new(Vec::new()));
    app.manage(Runtime {
        hotkeys: sender.clone(),
        conflicts: conflicts.clone(),
        quick: Mutex::new(QuickContext::default()),
        busy: AtomicBool::new(false),
        notice_state: Mutex::new(NoticeState::default()),
        notice_anchor: Mutex::new(None),
    });
    WebviewWindowBuilder::new(
        app,
        "toast",
        WebviewUrl::App("index.html?window=toast".into()),
    )
    .title("Runnel notification")
    .inner_size(300., 76.)
    .min_inner_size(1., 1.)
    .shadow(false)
    .decorations(false)
    .resizable(false)
    .transparent(true)
    .focused(false)
    .focusable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible(false)
    .build()?;
    let toast = app
        .get_webview_window("toast")
        .ok_or("Notification missing")?;
    if !platform::noactivate(toast.hwnd()?.0 as usize) {
        return Err("Notification focus styles unavailable".into());
    }
    WebviewWindowBuilder::new(
        app,
        "quicknote",
        WebviewUrl::App("index.html?window=quicknote".into()),
    )
    .title("Runnel quick note")
    .inner_size(440., 430.)
    .min_inner_size(380., 330.)
    .decorations(true)
    .resizable(true)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible(false)
    .build()?;
    let handle = app.handle().clone();
    thread::spawn(move || {
        let mut conflict_notice = false;
        let mut pending_hotkeys = Vec::new();
        let mut last_attempt = Instant::now();
        let mut configured = Vec::new();
        let mut recording = RecordingLease::default();
        loop {
            let mut rebound = recording.expire(Instant::now());
            while let Ok(command) = receiver.try_recv() {
                match command {
                    HotkeyCommand::Rebind(settings) => {
                        configured = settings
                            .hotkeys
                            .values()
                            .iter()
                            .enumerate()
                            .filter(|(_, key)| !key.trim().is_empty())
                            .map(|(index, key)| (index as i32 + 1, key.to_string()))
                            .collect::<Vec<_>>();
                        rebound = true;
                    }
                    HotkeyCommand::Record { token, ready } => {
                        if recording.renew(token, Instant::now()) {
                            for id in 1..=4 {
                                platform::unregister_hotkey(id);
                            }
                            while platform::next_hotkey().is_some() {}
                        }
                        let _ = ready.send(());
                    }
                    HotkeyCommand::Release(token) => {
                        rebound |= recording.release(token.as_deref());
                    }
                }
            }
            if rebound && !recording.active() {
                for id in 1..=4 {
                    platform::unregister_hotkey(id);
                }
                pending_hotkeys = configured.clone();
            }
            if !recording.active()
                && (rebound
                    || (!pending_hotkeys.is_empty()
                        && last_attempt.elapsed() >= Duration::from_secs(1)))
            {
                let failed =
                    register_pending_hotkeys(&mut pending_hotkeys, platform::register_hotkey);
                last_attempt = Instant::now();
                let changed = if let Ok(mut value) = conflicts.lock() {
                    let changed = *value != failed;
                    *value = failed.clone();
                    changed
                } else {
                    false
                };
                if rebound || changed {
                    let _ = handle.emit("preferences-changed", ());
                }
                if !failed.is_empty() && !conflict_notice {
                    notice(&handle, "conflict", None);
                    conflict_notice = true;
                }
                if failed.is_empty() {
                    conflict_notice = false;
                }
            }
            if recording.active() {
                while platform::next_hotkey().is_some() {}
            } else if let Some(action) = platform::next_hotkey() {
                let foreground = platform::foreground();
                let anchor = platform::cursor();
                let runtime = handle.state::<Runtime>();
                if !runtime.busy.swap(true, Ordering::AcqRel) {
                    let worker = handle.clone();
                    thread::spawn(move || {
                        if let Err(key) = run(&worker, action, foreground) {
                            notice_at(&worker, key, None, Some(anchor));
                        }
                        worker
                            .state::<Runtime>()
                            .busy
                            .store(false, Ordering::Release);
                    });
                }
            }
            thread::sleep(Duration::from_millis(8));
        }
    });
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .settings()?;
    let _ = sender.send(HotkeyCommand::Rebind(settings));
    Ok(())
}
pub fn rebind(app: &tauri::AppHandle, settings: Settings) {
    let _ = app
        .state::<Runtime>()
        .hotkeys
        .send(HotkeyCommand::Rebind(settings));
}
// Main-window focus loss also releases the lease if the webview misses blur/unmount.
pub fn stop_recording(app: &tauri::AppHandle) {
    if let Some(runtime) = app.try_state::<Runtime>() {
        let _ = runtime.hotkeys.send(HotkeyCommand::Release(None));
    }
}
#[tauri::command]
pub async fn set_hotkey_recording(
    window: tauri::WebviewWindow,
    token: String,
    active: bool,
) -> Result<(), String> {
    if window.label() != "main" || token.is_empty() || token.len() > 80 {
        return Err("Shortcut recording unavailable".into());
    }
    let sender = window.app_handle().state::<Runtime>().hotkeys.clone();
    if !active {
        return sender
            .send(HotkeyCommand::Release(Some(token)))
            .map_err(|_| "Shortcut recording unavailable".into());
    }
    if !window.is_focused().unwrap_or(false) {
        return Err("Focus the shortcut field first".into());
    }
    let (ready, received) = mpsc::channel();
    sender
        .send(HotkeyCommand::Record {
            token: token.clone(),
            ready,
        })
        .map_err(|_| "Shortcut recording unavailable")?;
    let result =
        tauri::async_runtime::spawn_blocking(move || received.recv_timeout(Duration::from_secs(1)))
            .await;
    if matches!(result, Ok(Ok(()))) {
        Ok(())
    } else {
        let _ = sender.send(HotkeyCommand::Release(Some(token)));
        Err("Shortcut recording unavailable".into())
    }
}
#[tauri::command]
pub fn fit_capture_notice(window: tauri::WebviewWindow, height: f64) -> Result<(), String> {
    if window.label() != "toast" || !height.is_finite() || !(48. ..=360.).contains(&height) {
        return Err("Invalid notification size".into());
    }
    let scale = window
        .scale_factor()
        .map_err(|_| "Notification unavailable")?;
    let hwnd = window.hwnd().map_err(|_| "Notification unavailable")?.0 as usize;
    platform::resize_noactivate(
        hwnd,
        (300. * scale).ceil() as u32,
        (height * scale).ceil() as u32,
    );
    let anchor = *window
        .app_handle()
        .state::<Runtime>()
        .notice_anchor
        .lock()
        .map_err(|_| "Notification unavailable")?;
    position_notice(&window, anchor);
    Ok(())
}
fn position_notice(window: &tauri::WebviewWindow, anchor: Option<(i32, i32)>) {
    let monitor = anchor
        .and_then(|(x, y)| {
            window.available_monitors().ok().and_then(|monitors| {
                monitors.into_iter().find(|m| {
                    let p = m.position();
                    let s = m.size();
                    x >= p.x
                        && y >= p.y
                        && (x as i64) < p.x as i64 + s.width as i64
                        && (y as i64) < p.y as i64 + s.height as i64
                })
            })
        })
        .or_else(|| window.current_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let area = monitor.work_area();
        let scale = monitor.scale_factor();
        let size = window.inner_size().unwrap_or(tauri::PhysicalSize::new(
            (300. * scale) as u32,
            (76. * scale) as u32,
        ));
        let max_x =
            (area.position.x + area.size.width as i32 - size.width as i32).max(area.position.x);
        let max_y =
            (area.position.y + area.size.height as i32 - size.height as i32).max(area.position.y);
        let (x, y) = anchor
            .map(|(x, y)| (x.saturating_add(14), y.saturating_add(18)))
            .unwrap_or((max_x - (16. * scale) as i32, max_y - (16. * scale) as i32));
        let _ = window.set_position(tauri::PhysicalPosition::new(
            x.clamp(area.position.x, max_x),
            y.clamp(area.position.y, max_y),
        ));
    }
}
pub fn notice(app: &tauri::AppHandle, key: &str, item: Option<&Item>) {
    notice_at(app, key, item, None);
}
#[derive(Default)]
struct NoticeState {
    generation: u64,
    current: Option<Notice>,
}
impl NoticeState {
    fn publish(&mut self, key: &str, item: Option<&Item>) -> Option<Notice> {
        // A manual-dismiss message remains until its own Close action. Neither
        // repeated shortcuts nor a later transient notice may replace it.
        if self
            .current
            .as_ref()
            .is_some_and(|n| n.key == "no_selection")
        {
            return None;
        }
        self.generation += 1;
        let notice = Notice {
            generation: self.generation,
            key: key.into(),
            item_id: item.map(|i| i.id.clone()),
            topic: item.map(|i| i.topic.clone()).unwrap_or_default(),
        };
        self.current = Some(notice.clone());
        Some(notice)
    }
    fn dismiss(&mut self, generation: u64, manual: bool) -> bool {
        if self
            .current
            .as_ref()
            .is_some_and(|n| n.generation == generation && (n.key == "no_selection") == manual)
        {
            self.current = None;
            true
        } else {
            false
        }
    }
}
fn notice_at(app: &tauri::AppHandle, key: &str, item: Option<&Item>, anchor: Option<(i32, i32)>) {
    let Some(toast) = app.get_webview_window("toast") else {
        return;
    };
    let runtime = app.state::<Runtime>();
    let Ok(mut state) = runtime.notice_state.lock() else {
        return;
    };
    let Some(payload) = state.publish(key, item) else {
        return;
    };
    let generation = payload.generation;
    if let Ok(mut position) = runtime.notice_anchor.lock() {
        *position = anchor;
    }
    position_notice(&toast, anchor);
    let _ = toast.emit("capture-notice", &payload);
    if let Ok(hwnd) = toast.hwnd() {
        platform::show_noactivate(hwnd.0 as usize)
    }
    if key == "no_selection" {
        return;
    }
    let handle = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(1500));
        let runtime = handle.state::<Runtime>();
        if let Ok(mut state) = runtime.notice_state.lock() {
            if state.dismiss(generation, false) {
                if let Some(window) = handle.get_webview_window("toast") {
                    platform::hide_window(&window);
                }
            }
        }
    });
}
#[tauri::command]
pub fn get_capture_notice(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<Notice>, String> {
    if window.label() != "toast" {
        return Err("Notification window only".into());
    }
    app.state::<Runtime>()
        .notice_state
        .lock()
        .map(|state| state.current.clone())
        .map_err(|_| "Notification unavailable".into())
}
#[tauri::command]
pub fn dismiss_capture_notice(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    generation: u64,
) -> Result<(), String> {
    if window.label() != "toast" {
        return Err("Notification window only".into());
    }
    let runtime = app.state::<Runtime>();
    let mut state = runtime
        .notice_state
        .lock()
        .map_err(|_| "Notification unavailable")?;
    if state.dismiss(generation, true) {
        platform::hide_window(&window);
    }
    Ok(())
}
#[tauri::command]
pub fn stage_capture_notice_fixture(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    key: String,
) -> Result<(), String> {
    if !cfg!(debug_assertions) {
        return Err("Fixture disabled".into());
    }
    let expected = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../artifacts/notice234-data")
        .canonicalize()
        .map_err(|_| "Fixture disabled")?;
    if window.label() != "main"
        || app.state::<AppState>().data_dir != expected
        || !matches!(key.as_str(), "saved" | "no_selection" | "copy_failed")
    {
        return Err("Use the dedicated notification fixture directory".into());
    }
    notice(&app, &key, None);
    Ok(())
}

pub fn show_quick(app: &tauri::AppHandle, item: Option<Item>, fg: platform::Foreground) {
    if let Some(window) = app.get_webview_window("quicknote") {
        if window.is_visible().unwrap_or(false) {
            let _ = window.set_focus();
            return;
        }
    }
    let (previous_id, topic) = app.state::<AppState>().store.lock().map(|store| {
        let previous = store.inbox_items().ok().and_then(|list| list.into_iter().next()).map(|i| i.id);
        let topic = item.as_ref().map(|item| item.topic.clone())
            .or_else(|| store.settings().ok().map(|settings| settings.current_topic))
            .unwrap_or_default();
        (previous, topic)
    }).unwrap_or_default();
    let source = item.as_ref().map(|i| i.source.clone()).unwrap_or(fg.source);
    if let Ok(mut context) = app.state::<Runtime>().quick.lock() {
        *context = QuickContext {
            item,
            source,
            previous_id,
            topic,
            return_window: fg.hwnd,
        };
    }
    if let Some(window) = app.get_webview_window("quicknote") {
        let (x, y) = platform::cursor();
        let monitor = window.available_monitors().ok().and_then(|monitors| {
            monitors.into_iter().find(|m| {
                let a = m.work_area();
                x >= a.position.x
                    && y >= a.position.y
                    && x < a.position.x + a.size.width as i32
                    && y < a.position.y + a.size.height as i32
            })
        });
        if let Some(monitor) = monitor {
            let a = monitor.work_area();
            let scale = monitor.scale_factor();
            let width = (440. * scale) as i32;
            let height = (460. * scale) as i32;
            let px = x.clamp(
                a.position.x,
                (a.position.x + a.size.width as i32 - width).max(a.position.x),
            );
            let py = y.clamp(
                a.position.y,
                (a.position.y + a.size.height as i32 - height).max(a.position.y),
            );
            let _ = window.set_position(tauri::PhysicalPosition::new(px, py));
        }
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("quicknote-opened", ());
    }
}
pub fn close_quick(app: &tauri::AppHandle) {
    let handle = app.clone();
    // Hide and restore focus on the window thread, in that order.
    let _ = app.run_on_main_thread(move || {
        let Some(window) = handle.get_webview_window("quicknote") else { return };
        let target = handle
            .state::<Runtime>()
            .quick
            .lock()
            .map(|mut context| std::mem::take(&mut *context).return_window)
            .unwrap_or_default();
        platform::hide_window(&window);
        if window.hwnd().ok().is_some_and(|hwnd| hwnd.0 as usize != target) {
            platform::restore_focus(target);
        }
    });
}
#[derive(Clone, Copy)]
pub(crate) enum CaptureTopicIntent {
    Suggested,
    Select,
    Create,
}

impl CaptureTopicIntent {
    fn check(self, store: &reservoir_core::Store, topic: &str) -> Result<bool, &'static str> {
        if topic.is_empty() || matches!(self, Self::Create) {
            return Ok(true);
        }
        let available = store.has_capture_topic(topic).map_err(|_| "save_failed")?;
        if !available && matches!(self, Self::Select) {
            return Err("topic_unavailable");
        }
        Ok(available)
    }
}

pub(crate) fn persist_capture(
    app: &tauri::AppHandle,
    mut capture: Capture,
    topic_intent: CaptureTopicIntent,
) -> Result<Item, &'static str> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().map_err(|_| "save_failed")?;
    if !topic_intent.check(&store, &capture.topic)? {
        capture.topic.clear();
    }
    store
        .add_capture_with_topic(
            &state.data_dir,
            capture,
            !matches!(topic_intent, CaptureTopicIntent::Suggested),
        )
        .map_err(|_| "save_failed")
}

pub(crate) fn captures_saved(app: &tauri::AppHandle, items: &[Item], expected_window: usize) {
    if !items.is_empty() {
        let _ = app.emit("items-changed", ());
        for item in items {
            enrich(app, item, expected_window);
        }
    }
}
fn file_capture(file: std::path::PathBuf, topic: &str, source: &Source) -> Capture {
    Capture {
        kind: Kind::File,
        text: String::new(),
        html: None,
        png: None,
        source: Source {
            file: file.to_string_lossy().into(),
            title: file.file_name().unwrap_or_default().to_string_lossy().into(),
            ..source.clone()
        },
        file: Some(file),
        note: String::new(),
        topic: topic.to_owned(),
        related_item_id: None,
    }
}

fn review_files(
    app: &tauri::AppHandle,
    files: Vec<std::path::PathBuf>,
    foreground: platform::Foreground,
) -> Result<usize, &'static str> {
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "save_failed")?
        .settings()
        .map_err(|_| "save_failed")?;
    let count = files.len();
    if count == 0 {
        return Ok(0);
    }
    let source = Source::default();
    let captures = files
        .into_iter()
        .map(|file| file_capture(file, &settings.current_topic, &source))
        .collect();
    if crate::review::passive(app) {
        crate::review::dismiss(app, false);
    }
    crate::review::stage(app, captures, foreground, false, "confirm")?;
    Ok(count)
}
fn run(app: &tauri::AppHandle, action: i32, fg: platform::Foreground) -> Result<(), &'static str> {
    if crate::review::has_pending(app) {
        if (action == 1 || action == 2) && crate::review::passive(app) {
            crate::review::dismiss(app, false);
        } else {
            return Err("review_open");
        }
    }
    let started = Instant::now();
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "save_failed")?
        .settings()
        .map_err(|_| "save_failed")?;
    if settings.paused {
        return Err("paused");
    }
    if fg.hwnd == 0 || fg.source.app.is_empty() {
        return Err("source_unavailable");
    }
    if excluded_process(&fg.source.app, &settings.excluded_apps) {
        return Err("excluded");
    }
    if action == 4 {
        show_quick(app, None, fg);
        return Ok(());
    }
    if action == 3 {
        return crate::screenshot::begin(app, fg);
    }
    let old = if settings.restore_clipboard {
        platform::read_restore_clipboard().ok().map(|mut c| {
            c.files.clear();
            c.html = None;
            c.source_url = None;
            c
        })
    } else {
        None
    };
    let copied_sequence = platform::copy(&fg)?;
    let _restore = ClipboardRestore {
        app,
        old,
        sequence: copied_sequence,
    };
    let clipboard = platform::read_selected_clipboard(&fg, copied_sequence)?;
    // Text collection must not silently become file/image ingestion.
    if clipboard.text.trim().is_empty() {
        return Err("no_selection");
    }
    let clipboard = platform::Clipboard {
        files: Vec::new(),
        png: None,
        dib: None,
        ..clipboard
    };
    save_clipboard(app, action, fg, clipboard, started)
}
struct ClipboardRestore<'a> {
    app: &'a tauri::AppHandle,
    old: Option<platform::Clipboard>,
    sequence: u32,
}
impl Drop for ClipboardRestore<'_> {
    fn drop(&mut self) {
        if let Some(old) = self.old.take() {
            if let Some(hwnd) = self
                .app
                .get_webview_window("main")
                .and_then(|w| w.hwnd().ok())
            {
                match platform::restore_clipboard(hwnd.0 as usize, &old, self.sequence) {
                    Ok(_) => (),
                    Err(_) => tracing::warn!("clipboard restore failed"),
                }
            }
        }
    }
}
fn save_clipboard(
    app: &tauri::AppHandle,
    action: i32,
    fg: platform::Foreground,
    clip: platform::Clipboard,
    started: Instant,
) -> Result<(), &'static str> {
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "save_failed")?
        .settings()
        .map_err(|_| "save_failed")?;
    if settings.paused {
        return Err("paused");
    }
    let html = clip.html.as_ref().and_then(|bytes| parse_cf_html(bytes));
    let kind = if action == 3 {
        Kind::Image
    } else {
        classify(
            !clip.files.is_empty(),
            clip.png.is_some() || clip.dib.is_some(),
            &clip.text,
            html.is_some(),
        )
        .ok_or("no_selection")?
    };
    let mut source = fg.source.clone();
    source.url = html
        .as_ref()
        .and_then(|h| h.source_url.clone())
        .or_else(|| clip.source_url.clone())
        .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
        .unwrap_or_default();
    let pdf_reader = [
        "acrord32.exe",
        "acrobat.exe",
        "sumatrapdf.exe",
        "foxitpdfreader.exe",
        "foxitreader.exe",
    ]
    .contains(&source.app.to_ascii_lowercase().as_str());
    let pdf_url = source
        .url
        .split(['?', '#'])
        .next()
        .is_some_and(|u| u.to_ascii_lowercase().ends_with(".pdf"));
    if pdf_reader || pdf_url {
        source.file = reservoir_core::capture::pdf_filename(&source.title).unwrap_or_default();
    }
    let captures = if kind == Kind::File {
        clip.files
            .into_iter()
            .map(|file| file_capture(file, &settings.current_topic, &source))
            .collect()
    } else {
        vec![Capture {
            kind,
            text: if kind == Kind::Image {
                String::new()
            } else {
                clip.text.clone()
            },
            html: html.map(|h| h.fragment),
            png: if kind == Kind::Image {
                Some(platform::image_png(&clip)?)
            } else {
                None
            },
            file: None,
            note: String::new(),
            topic: settings.current_topic,
            source,
            related_item_id: None,
        }]
    };
    crate::review::stage(
        app,
        captures,
        fg,
        false,
        if action == 2 { "note" } else { "choice" },
    )?;
    tracing::info!(
        elapsed_ms = started.elapsed().as_millis(),
        "capture ready for confirmation"
    );
    Ok(())
}
fn enrich(app: &tauri::AppHandle, item: &Item, expected_window: usize) {
    if item.enrich_state != "pending" {
        return;
    }
    let app = app.clone();
    let item = item.clone();
    thread::spawn(move || {
        use std::{
            io::Read,
            os::windows::process::CommandExt,
            process::{Command, Stdio},
        };
        let script = if cfg!(debug_assertions) {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("resources/scripts/word_info.ps1")
        } else {
            match app.path().resource_dir() {
                Ok(root) => root.join("resources/scripts/word_info.ps1"),
                Err(_) => return,
            }
        };
        let mut result = None;
        if let Ok(mut child) = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-WindowStyle",
                "Hidden",
                "-File",
            ])
            .arg(script)
            .arg("-Application")
            .arg(if item.source.app.eq_ignore_ascii_case("wps.exe") {
                "WPS"
            } else {
                "Word"
            })
            .arg("-ExpectedWindow")
            .arg(expected_window.to_string())
            .creation_flags(0x08000000)
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
        {
            let start = Instant::now();
            loop {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        if status.success() {
                            let mut out = String::new();
                            if let Some(mut stdout) = child.stdout.take() {
                                let _ = stdout.read_to_string(&mut out);
                            }
                            result =
                                serde_json::from_str::<Source>(out.trim_start_matches('\u{feff}'))
                                    .ok();
                        }
                        break;
                    }
                    Ok(None) if start.elapsed() < Duration::from_secs(3) => {
                        thread::sleep(Duration::from_millis(20))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        break;
                    }
                }
            }
        }
        if let Ok(mut store) = app.state::<AppState>().store.lock() {
            let _ = store.enrich_source(&item.id, result.as_ref());
        }
        let _ = app.emit("items-changed", ());
    });
}
#[tauri::command]
pub fn get_quick_context(app: tauri::AppHandle) -> Result<QuickContext, String> {
    app.state::<Runtime>()
        .quick
        .lock()
        .map(|c| c.clone())
        .map_err(|_| "Quick note unavailable".into())
}
#[tauri::command]
pub fn list_capture_topics(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Vec<String>, String> {
    if !matches!(window.label(), "main" | "quicknote" | "review") {
        return Err("Capture window only".into());
    }
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .capture_topics()
        .map_err(|_| "Topics unavailable".into())
}

#[tauri::command]
pub fn manage_capture_topic(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    change: reservoir_core::topics::TopicChange,
) -> Result<(), String> {
    use reservoir_core::{Error, topics::TopicChange};

    if window.label() != "main" {
        return Err("Main window only".into());
    }
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .manage_capture_topic(&change)
        .map_err(|err| match err {
            Error::TopicExists => "topic_exists",
            Error::TopicUnavailable => "topic_unavailable",
            _ => "topic_save_failed",
        })?;

    let update = match change {
        TopicChange::Rename { name, replacement } => Some((name, Some(replacement.trim().to_owned()))),
        TopicChange::Delete { name } => Some((name, None)),
        _ => None,
    };
    if let Some((previous, next)) = update {
        let _ = app.emit_to("main", "capture-topic-replaced", serde_json::json!({ "previous": previous, "next": next }));
    }
    let _ = app.emit("items-changed", ());
    Ok(())
}

pub(crate) fn chosen_topic(
    topic: Option<String>,
    create: bool,
) -> Result<(Option<String>, CaptureTopicIntent), String> {
    let Some(name) = topic else {
        return Ok((None, CaptureTopicIntent::Suggested));
    };
    let name = name.trim().to_owned();
    if name.chars().count() > 120 || (create && name.is_empty()) {
        return Err("Invalid topic name".into());
    }
    let intent = if create { CaptureTopicIntent::Create } else { CaptureTopicIntent::Select };
    Ok((Some(name), intent))
}

#[tauri::command]
pub fn dismiss_quick_note(app: tauri::AppHandle) {
    close_quick(&app);
}
#[tauri::command]
pub fn save_quick_note(
    app: tauri::AppHandle,
    text: String,
    page: String,
    section: String,
    relate: bool,
    source: Option<Source>,
    capture_topic: Option<String>,
    create_capture_topic: Option<bool>,
) -> Result<(), String> {
    let (capture_topic, topic_intent) = chosen_topic(capture_topic, create_capture_topic.unwrap_or(false))?;
    let context = app
        .state::<Runtime>()
        .quick
        .lock()
        .map_err(|_| "Quick note unavailable")?
        .clone();
    if let Some(ref item) = context.item {
        {
            let state = app.state::<AppState>();
            let mut store = state.store.lock().map_err(|_| "Storage unavailable")?;
            if let Some(name) = capture_topic.as_deref() {
                topic_intent.check(&store, name)?;
            }
            store.update_annotation_with_topic(
                &item.id, &text, &page, &section, source.as_ref(), capture_topic.as_deref(),
            ).map_err(|_| "Note could not be saved")?;
        }
        let _ = app.emit("items-changed", ());
    } else if !text.trim().is_empty() {
        let item = persist_capture(
            &app,
            Capture {
                kind: Kind::Note,
                text,
                html: None,
                png: None,
                file: None,
                note: String::new(),
                topic: capture_topic.clone().unwrap_or(context.topic),
                source: source.unwrap_or(context.source),
                related_item_id: if relate { context.previous_id } else { None },
            },
            topic_intent,
        )
        .map_err(str::to_string)?;
        captures_saved(&app, &[item], context.return_window);
    }
    close_quick(&app);
    Ok(())
}
#[tauri::command]
pub fn read_capture_html(app: tauri::AppHandle, id: String) -> Result<String, String> {
    let state = app.state::<AppState>();
    let item = state
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .item(&id)
        .map_err(|_| "Item unavailable")?
        .ok_or("Item unavailable")?;
    let expected = format!("assets/{}.html", item.id);
    if item.html_path.as_deref() != Some(expected.as_str()) {
        return Err("HTML unavailable".into());
    }
    let root = state
        .data_dir
        .canonicalize()
        .map_err(|_| "Storage unavailable")?;
    let path = root
        .join(expected)
        .canonicalize()
        .map_err(|_| "HTML unavailable")?;
    if !path.starts_with(&root) {
        return Err("Unexpected asset path".into());
    }
    std::fs::read_to_string(path).map_err(|_| "HTML unavailable".into())
}
#[tauri::command]
pub fn save_capture_markdown(
    app: tauri::AppHandle,
    id: String,
    markdown: String,
    image_source_url: Option<String>,
) -> Result<(), String> {
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .set_markdown(&id, &markdown, image_source_url.as_deref())
        .map_err(|_| "Markdown could not be saved")?;
    let _ = app.emit("items-changed", ());
    Ok(())
}

#[tauri::command]
pub fn begin_quick_note(app: tauri::AppHandle) {
    show_quick(&app, None, platform::Foreground::default());
}
#[tauri::command]
pub fn open_capture_note(app: tauri::AppHandle, id: String) -> Result<(), String> {
    let item = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .item(&id)
        .map_err(|_| "Item unavailable")?
        .ok_or("Item unavailable")?;
    show_quick(&app, Some(item), platform::foreground());
    Ok(())
}
#[tauri::command]
pub fn show_capture(app: tauri::AppHandle, id: String) {
    crate::reveal(&app, "inbox");
    let _ = app.emit("focus-item", id);
}
#[tauri::command]
pub async fn attach_capture_files(app: tauri::AppHandle) -> Result<usize, String> {
    use tauri_plugin_dialog::DialogExt;
    let foreground = platform::foreground();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(files) = app.dialog().file().blocking_pick_files() else {
            return Ok(0);
        };
        let paths = files
            .into_iter()
            .map(|p| p.into_path().map_err(|_| "Unsupported file"))
            .collect::<Result<Vec<_>, _>>()?;
        review_files(&app, paths, foreground).map_err(str::to_string)
    })
    .await
    .map_err(|_| "File picker unavailable".to_string())?
}
#[tauri::command]
pub fn attach_dropped_files(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    paths: Vec<String>,
) -> Result<usize, String> {
    if window.label() != "main" || paths.is_empty() || paths.len() > 100 {
        return Err("Unsupported file drop".into());
    }
    let paths = paths
        .into_iter()
        .map(std::path::PathBuf::from)
        .collect::<Vec<_>>();
    if paths.iter().any(|p| !p.is_absolute() || !p.is_file()) {
        return Err("Unsupported file drop".into());
    }
    review_files(&app, paths, platform::foreground()).map_err(str::to_string)
}
#[tauri::command]
pub fn discard_quick_note(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if window.label() != "quicknote" {
        return Err("Note window only".into());
    }
    let context = get_quick_context(app.clone())?;
    let item = context.item.ok_or("Item unavailable")?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .move_to_recycle_bin(&[item.id])
        .map_err(|_| "Item cannot be discarded")?;
    // Release the database lock before any native UI action.
    close_quick(&app);
    let _ = app.emit("items-changed", ());
    Ok(())
}

#[tauri::command]
pub async fn paste_capture(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Paste is only available in the collection window".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let clip = platform::read_clipboard().map_err(str::to_string)?;
        save_clipboard(
            &app,
            1,
            platform::Foreground::default(),
            clip,
            Instant::now(),
        )
        .map_err(str::to_string)
    })
    .await
    .map_err(|_| "Capture unavailable".to_string())?
}

pub(crate) fn prepare_selection(
    app: &tauri::AppHandle,
    fg: &platform::Foreground,
    selected: &str,
) -> Result<Capture, &'static str> {
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "save_failed")?
        .settings()
        .map_err(|_| "save_failed")?;
    if settings.paused || excluded_process(&fg.source.app, &settings.excluded_apps) {
        return Err("excluded");
    }
    let old = if settings.restore_clipboard {
        platform::read_restore_clipboard().ok()
    } else {
        None
    };
    let seq = platform::copy(fg)?;
    let _restore = ClipboardRestore {
        app,
        old,
        sequence: seq,
    };
    let clip = platform::read_selected_clipboard(fg, seq)?;
    if !clip.text.split_whitespace().eq(selected.split_whitespace()) {
        return Err("selection_changed");
    }
    {
        let html = clip.html.as_ref().and_then(|b| parse_cf_html(b));
        let mut source = fg.source.clone();
        source.url = html
            .as_ref()
            .and_then(|h| h.source_url.clone())
            .filter(|u| u.starts_with("http://") || u.starts_with("https://"))
            .unwrap_or_default();
        Ok(Capture {
            kind: Kind::Text,
            text: selected.into(),
            html: html.map(|h| h.fragment),
            png: None,
            file: None,
            note: String::new(),
            topic: settings.current_topic,
            source,
            related_item_id: None,
        })
    }
}

#[cfg(test)]
mod hotkey_retry_tests {
    use super::{RECORDING_LEASE, RecordingLease, register_pending_hotkeys};
    use std::time::{Duration, Instant};
    #[test]
    fn stale_blur_does_not_release_the_next_focused_recorder() {
        let now = Instant::now();
        let mut lease = RecordingLease::default();
        assert!(lease.renew("first".into(), now));
        assert!(!lease.renew("second".into(), now));
        assert!(!lease.release(Some("first")));
        assert!(lease.active());
        assert!(lease.release(Some("second")));
        assert!(!lease.active());
    }
    #[test]
    fn lost_webview_recovers_after_lease_but_heartbeat_keeps_recording() {
        let now = Instant::now();
        let mut lease = RecordingLease::default();
        lease.renew("field".into(), now);
        assert!(!lease.expire(now + Duration::from_secs(4)));
        lease.renew("field".into(), now + Duration::from_secs(4));
        assert!(!lease.expire(now + RECORDING_LEASE));
        assert!(lease.expire(now + Duration::from_secs(4) + RECORDING_LEASE));
        assert!(!lease.active());
        lease.renew("field".into(), now);
        assert!(lease.release(None)); // Native focus loss bypasses the token.
        assert!(!lease.active());
    }
    #[test]
    fn a_released_key_recovers_without_reregistering_successful_keys() {
        let mut pending = vec![(1, "Alt+Shift+A".into()), (3, "Ctrl+~".into())];
        let mut first_ids = Vec::new();
        let conflicts = register_pending_hotkeys(&mut pending, |id, _| {
            first_ids.push(id);
            id != 1
        });
        assert_eq!(first_ids, vec![1, 3]);
        assert_eq!(conflicts, vec!["Alt+Shift+A"]);
        let mut retry_ids = Vec::new();
        let conflicts = register_pending_hotkeys(&mut pending, |id, _| {
            retry_ids.push(id);
            true
        });
        assert_eq!(retry_ids, vec![1]);
        assert!(conflicts.is_empty());
        register_pending_hotkeys(&mut pending, |_, _| {
            panic!("No retry after all keys recover")
        });
    }
    #[test]
    fn repeated_failure_retains_the_correct_action_id_until_recovery() {
        let mut pending = vec![(4, "Alt+Shift+N".into())];
        for _ in 0..2 {
            let conflicts = register_pending_hotkeys(&mut pending, |id, key| {
                assert_eq!(id, 4);
                assert_eq!(key.key, 78);
                false
            });
            assert_eq!(conflicts, vec!["Alt+Shift+N"]);
        }
        assert_eq!(pending.len(), 1);
        assert!(register_pending_hotkeys(&mut pending, |id, _| id == 4).is_empty());
    }
}

#[cfg(test)]
mod notice_tests {
    use super::NoticeState;
    #[test]
    fn manual_notice_survives_old_timer_and_later_transient_notices() {
        let mut state = NoticeState::default();
        let saved = state.publish("saved", None).unwrap();
        let sticky = state.publish("no_selection", None).unwrap();
        assert!(!state.dismiss(saved.generation, false));
        assert!(!state.dismiss(sticky.generation, false));
        assert!(state.publish("saved", None).is_none());
        assert!(state.publish("no_selection", None).is_none());
        assert_eq!(
            state.current.as_ref().unwrap().generation,
            sticky.generation
        );
        assert!(state.dismiss(sticky.generation, true));
        let newer = state.publish("no_selection", None).unwrap();
        assert!(!state.dismiss(sticky.generation, true));
        assert!(state.current.is_some());
        assert!(state.dismiss(newer.generation, true));
    }
    #[test]
    fn success_notice_keeps_its_original_timed_lifetime() {
        let mut state = NoticeState::default();
        let saved = state.publish("saved", None).unwrap();
        assert!(!state.dismiss(saved.generation, true));
        assert!(state.dismiss(saved.generation, false));
        assert!(state.current.is_none());
        let failure = state.publish("copy_failed", None).unwrap();
        assert!(state.dismiss(failure.generation, false));
    }
}
