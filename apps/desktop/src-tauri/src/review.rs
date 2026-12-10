//! In-memory capture review. No asset or database write precedes explicit confirmation.
use crate::{AppState, capture_runtime, platform};
use reservoir_core::{
    capture::Kind,
    items::{Capture, Source},
};
use serde::Serialize;
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
pub struct Pending {
    pub id: u64,
    pub captures: Vec<Capture>,
    pub foreground: platform::Foreground,
    pub passive: bool,
    pub mode: String,
    pub anchor: (i32, i32),
    pub changed: std::time::Instant,
    pub screenshot: Option<u64>,
    pub adjusting: bool,
}
pub struct ReviewState {
    pub pending: Mutex<Option<Pending>>,
    generation: AtomicU64,
}
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewView {
    pub id: u64,
    pub kind: Kind,
    pub preview: String,
    pub image: Option<String>,
    pub source: Source,
    pub topic: String,
    pub mode: String,
    pub count: usize,
    pub adjusting: bool,
}
pub fn initialize(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(ReviewState {
        pending: Mutex::new(None),
        generation: AtomicU64::new(0),
    });
    for (label, url, width, height) in [
        ("shade", "index.html?window=shade", 400., 300.),
        ("review", "index.html?window=review", 300., 100.),
    ] {
        let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(url.into()))
            .title(if label == "review" {
                "Runnel capture"
            } else {
                "Runnel focus"
            })
            .inner_size(width, height)
            .decorations(false)
            .shadow(false)
            .min_inner_size(1., 1.)
            .resizable(false)
            .transparent(true)
            .focused(false)
            .skip_taskbar(true)
            .always_on_top(true)
            .visible(false)
            .build()?;
        if !platform::noactivate(w.hwnd()?.0 as usize) {
            return Err("Review focus styles unavailable".into());
        }
    }
    Ok(())
}
fn thumbnail(bytes: &[u8]) -> Option<String> {
    use base64::Engine;
    use std::io::Cursor;
    let image = image::load_from_memory(bytes).ok()?;
    let image = if image.width() > 600 || image.height() > 220 {
        image.thumbnail(600, 220)
    } else {
        image
    };
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}
fn view(p: &Pending) -> Option<ReviewView> {
    let c = p.captures.first()?;
    Some(ReviewView {
        id: p.id,
        kind: c.kind,
        preview: c.text.chars().take(1400).collect(),
        image: c.png.as_deref().and_then(thumbnail),
        source: c.source.clone(),
        topic: c.topic.clone(),
        mode: p.mode.clone(),
        count: p.captures.len(),
        adjusting: p.adjusting,
    })
}
pub fn stage(
    app: &tauri::AppHandle,
    captures: Vec<Capture>,
    fg: platform::Foreground,
    passive: bool,
    mode: &str,
) -> Result<(), &'static str> {
    stage_at(app, captures, fg, passive, mode, platform::cursor(), None).map(|_| ())
}
pub fn stage_frozen(
    app: &tauri::AppHandle,
    capture: Capture,
    fg: platform::Foreground,
    anchor: (i32, i32),
    screenshot: u64,
) -> Result<u64, &'static str> {
    stage_at(
        app,
        vec![capture],
        fg,
        false,
        "choice",
        anchor,
        Some(screenshot),
    )
}
fn stage_at(
    app: &tauri::AppHandle,
    captures: Vec<Capture>,
    fg: platform::Foreground,
    passive: bool,
    mode: &str,
    anchor: (i32, i32),
    screenshot: Option<u64>,
) -> Result<u64, &'static str> {
    if captures.is_empty() {
        return Err("no_selection");
    }
    let state = app.state::<ReviewState>();
    let id;
    {
        let mut slot = state.pending.lock().map_err(|_| "save_failed")?;
        if slot.as_ref().is_some_and(|p| !p.passive) {
            return Err("review_open");
        }
        id = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
        *slot = Some(Pending {
            id,
            captures,
            foreground: fg,
            passive,
            mode: mode.into(),
            anchor,
            changed: std::time::Instant::now(),
            screenshot,
            adjusting: false,
        });
    }
    present(app)?;
    Ok(id)
}
pub(crate) fn present(app: &tauri::AppHandle) -> Result<(), &'static str> {
    let handle = app.clone();
    app.run_on_main_thread(move || {
        if let Err(key) = present_now(&handle) {
            capture_runtime::notice(&handle, key, None);
        }
    })
    .map_err(|_| "save_failed")
}
fn present_now(app: &tauri::AppHandle) -> Result<(), &'static str> {
    let (view, fg, anchor, screenshot) = {
        let state = app.state::<ReviewState>();
        let slot = state.pending.lock().map_err(|_| "save_failed")?;
        let p = slot.as_ref().ok_or("no_selection")?;
        if p.adjusting {
            return Ok(());
        }
        (
            view(p).ok_or("no_selection")?,
            p.foreground.clone(),
            p.anchor,
            p.screenshot,
        )
    };
    if let Some(id) = screenshot {
        crate::screenshot::show_background(app, id);
    }
    let note = view.mode == "note";
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "save_failed")?
        .settings()
        .map_err(|_| "save_failed")?;
    let state = app.state::<ReviewState>();
    let live = state.pending.lock().map_err(|_| "save_failed")?;
    if !live
        .as_ref()
        .is_some_and(|p| p.id == view.id && !p.adjusting)
    {
        return Err("no_selection");
    }
    if let Some(shade) = app.get_webview_window("shade") {
        if screenshot.is_none() && note && settings.dim_background {
            if let Some((x, y, width, height)) = platform::window_rect(fg.hwnd) {
                let _ = shade.set_position(tauri::PhysicalPosition::new(x, y));
                let _ = shade.set_size(tauri::PhysicalSize::new(width, height));
                platform::show_noactivate(shade.hwnd().map_err(|_| "save_failed")?.0 as usize);
            }
        } else {
            platform::hide_window(&shade);
        }
    }
    let w = app.get_webview_window("review").ok_or("save_failed")?;
    let (width, height) = if note {
        (450., 430.)
    } else if view.mode == "confirm" {
        (390., 240.)
    } else {
        (300., 102.)
    };
    w.set_size(tauri::LogicalSize::new(width, height))
        .map_err(|_| "save_failed")?;
    let (x, y) = anchor;
    if let Ok(monitors) = w.available_monitors() {
        if let Some(m) = monitors.into_iter().find(|m| {
            let position = m.position();
            let size = m.size();
            x >= position.x
                && y >= position.y
                && x < position.x + size.width as i32
                && y < position.y + size.height as i32
        }) {
            let a = m.work_area();
            let scale = m.scale_factor();
            let width = (width * scale) as i32;
            let height = (height * scale) as i32;
            let px = (x + 14).clamp(
                a.position.x,
                (a.position.x + a.size.width as i32 - width).max(a.position.x),
            );
            let py = (y + 18).clamp(
                a.position.y,
                (a.position.y + a.size.height as i32 - height).max(a.position.y),
            );
            let _ = w.set_position(tauri::PhysicalPosition::new(px, py));
        }
    }
    let _ = w.emit("review-opened", &view);
    let hwnd = w.hwnd().map_err(|_| "save_failed")?.0 as usize;
    let active = view.mode != "choice";
    platform::set_activation(hwnd, active);
    if active {
        let _ = w.show();
        let _ = w.set_focus();
    } else {
        platform::show_noactivate(hwnd);
        if platform::foreground_handle() == hwnd {
            let target = screenshot
                .and_then(|_| app.get_webview_window("screenshot"))
                .and_then(|w| w.hwnd().ok())
                .map(|h| h.0 as usize)
                .unwrap_or(fg.hwnd);
            platform::restore_focus(target);
        }
    }
    // Activating the screenshot can place that topmost full-screen window above this
    // non-activating toolbar. Reassert the controls' order after all focus changes.
    if screenshot.is_some() {
        platform::raise_noactivate(hwnd);
    }
    Ok(())
}
pub fn dismiss(app: &tauri::AppHandle, restore: bool) {
    let _ = dismiss_if(app, restore, None);
}
fn dismiss_if(app: &tauri::AppHandle, restore: bool, expected: Option<u64>) -> Result<(), String> {
    let state = app.state::<ReviewState>();
    let mut slot = state.pending.lock().map_err(|_| "Review unavailable")?;
    if expected.is_some_and(|id| slot.as_ref().is_some_and(|p| p.id != id)) {
        return Err("Review expired".into());
    }
    let removed = slot.take();
    let id = removed
        .as_ref()
        .map(|p| p.id)
        .unwrap_or_else(|| state.generation.load(Ordering::SeqCst));
    let target = removed.as_ref().map(|p| p.foreground.hwnd);
    if let Some(id) = removed.and_then(|p| p.screenshot) {
        crate::screenshot::release(app, id);
    }
    let _ = app.emit("review-closed", id);
    // Keep state and window teardown serialized with a new stage or in-flight fit.
    for label in ["review", "shade"] {
        if let Some(w) = app.get_webview_window(label) {
            platform::hide_window(&w);
        }
    }
    if restore {
        if let Some(target) = target {
            platform::restore_focus(target);
        }
    }
    Ok(())
}
pub fn has_pending(app: &tauri::AppHandle) -> bool {
    if crate::screenshot::active(app) {
        return true;
    }
    app.state::<ReviewState>()
        .pending
        .lock()
        .map(|p| p.is_some())
        .unwrap_or(true)
}
pub fn choice_ready(app: &tauri::AppHandle) -> bool {
    app.state::<ReviewState>()
        .pending
        .lock()
        .map(|p| {
            p.as_ref().is_some_and(|p| {
                p.mode == "choice" && p.changed.elapsed() > std::time::Duration::from_millis(200)
            })
        })
        .unwrap_or(false)
}
pub fn follow_focus(app: &tauri::AppHandle) {
    let focus = platform::foreground_handle();
    let owner = app
        .state::<ReviewState>()
        .pending
        .lock()
        .ok()
        .and_then(|p| p.as_ref().map(|p| p.foreground.hwnd));
    let own = app
        .get_webview_window("review")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as usize);
    if owner.is_some() && Some(focus) != owner && Some(focus) != own {
        if let Some(shade) = app.get_webview_window("shade") {
            platform::hide_window(&shade);
        }
        if passive(app) {
            dismiss(app, false);
        }
    }
}
pub fn passive(app: &tauri::AppHandle) -> bool {
    app.state::<ReviewState>()
        .pending
        .lock()
        .map(|p| p.as_ref().is_some_and(|p| p.passive))
        .unwrap_or(false)
}
#[tauri::command]
pub fn get_review(app: tauri::AppHandle) -> Result<Option<ReviewView>, String> {
    Ok(app
        .state::<ReviewState>()
        .pending
        .lock()
        .map_err(|_| "Review unavailable")?
        .as_ref()
        .and_then(view))
}
#[tauri::command]
pub async fn choose_review(app: tauri::AppHandle, id: u64, mode: String) -> Result<(), String> {
    if mode != "note" && mode != "confirm" && mode != "choice" {
        return Err("Unsupported review mode".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        // The toolbar does not activate. Capture original formats only after an explicit choice.
        let upgrade = {
            let state = app.state::<ReviewState>();
            let slot = state.pending.lock().map_err(|_| "Review unavailable")?;
            let p = slot
                .as_ref()
                .filter(|p| p.id == id && !p.adjusting)
                .ok_or("Review expired")?;
            p.passive
                .then(|| (p.foreground.clone(), p.captures[0].text.clone()))
        };
        let prepared = if let Some((fg, text)) = upgrade {
            Some(capture_runtime::prepare_selection(&app, &fg, &text).map_err(str::to_string)?)
        } else {
            None
        };
        {
            let state = app.state::<ReviewState>();
            let mut slot = state.pending.lock().map_err(|_| "Review unavailable")?;
            let p = slot
                .as_mut()
                .filter(|p| p.id == id && !p.adjusting)
                .ok_or("Review expired")?;
            if let Some(capture) = prepared {
                p.captures = vec![capture];
            }
            p.passive = false;
            p.mode = mode;
            p.changed = std::time::Instant::now();
        }
        present(&app).map_err(str::to_string)
    })
    .await
    .map_err(|_| "Review unavailable".to_string())?
}
#[tauri::command]
pub async fn confirm_review(
    app: tauri::AppHandle,
    id: u64,
    note: String,
    capture_topic: Option<String>,
    create_capture_topic: Option<bool>,
) -> Result<(), String> {
    let (capture_topic, topic_intent) =
        capture_runtime::chosen_topic(capture_topic, create_capture_topic.unwrap_or(false))?;
    if note.len() > 1024 * 1024 {
        return Err("Note too long".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ReviewState>();
        let mut slot = state.pending.lock().map_err(|_| "Review unavailable")?;
        let p = slot
            .as_mut()
            .filter(|p| p.id == id && p.mode != "choice" && !p.adjusting)
            .ok_or("Confirm the collection action first")?;
        let settings = app
            .state::<AppState>()
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .settings()
            .map_err(|_| "Settings unavailable")?;
        if settings.paused && p.captures.iter().any(|capture| capture.kind != Kind::File) {
            return Err("Collection is paused".into());
        }
        // Serialize confirmations; remove successes immediately so a retry never duplicates them.
        let mut saved = Vec::new();
        let mut failure = None;
        while let Some(c) = p.captures.first() {
            let mut capture = c.clone();
            capture.note = note.clone();
            if let Some(topic) = &capture_topic {
                capture.topic.clone_from(topic);
            }
            match capture_runtime::persist_capture(&app, capture, topic_intent) {
                Ok(item) => {
                    saved.push(item);
                    p.captures.remove(0);
                }
                Err(error) => {
                    failure = Some(error);
                    break;
                }
            }
        }
        let target = p.foreground.hwnd;
        let screenshot = p.screenshot;
        if failure.is_none() {
            *slot = None;
        }
        drop(slot);

        // Window IPC and events can wait for the UI thread, which also handles fit_review.
        capture_runtime::captures_saved(&app, &saved, target);
        if let Some(error) = failure {
            return Err(error.into());
        }
        let _ = app.emit("review-closed", id);
        let handle = app.clone();
        // Keep native visibility changes ordered with the next review presentation.
        let _ = app.run_on_main_thread(move || {
            let no_pending = handle.state::<ReviewState>().pending.lock()
                .is_ok_and(|pending| pending.is_none());
            if no_pending {
                for label in ["review", "shade"] {
                    if let Some(window) = handle.get_webview_window(label) {
                        platform::hide_window(&window);
                    }
                }
            }
            if let Some(id) = screenshot {
                crate::screenshot::release(&handle, id);
            }
            if no_pending {
                platform::restore_focus(target);
            }
            capture_runtime::notice(&handle, "saved", saved.last());
        });
        Ok(())
    })
    .await
    .map_err(|_| "Collection unavailable".to_string())?
}
#[tauri::command]
pub fn cancel_review(app: tauri::AppHandle, id: u64) -> Result<(), String> {
    // Idempotent when already expired; an old X must never cancel a newer draft.
    dismiss_if(&app, true, Some(id))
}
#[tauri::command]
pub fn stage_review_fixture(app: tauri::AppHandle, kind: String) -> Result<(), String> {
    if !cfg!(debug_assertions) {
        return Err("Test fixture disabled".into());
    }
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../artifacts")
        .canonicalize()
        .map_err(|_| "Test fixture disabled")?;
    if !app.state::<AppState>().data_dir.starts_with(root) {
        return Err("Use an isolated test data directory".into());
    }
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .settings()
        .map_err(|_| "Settings unavailable")?;
    let source = Source {
        title: "Reservoir interaction fixture".into(),
        app: "reservoir-desktop.exe".into(),
        ..Default::default()
    };
    let fg = platform::Foreground {
        hwnd: app
            .get_webview_window("main")
            .and_then(|w| w.hwnd().ok())
            .map(|h| h.0 as usize)
            .unwrap_or(0),
        source: source.clone(),
    };
    let mut capture = Capture {
        kind: Kind::Text,
        text: "Reservoir synthetic selection — confirm before saving.".into(),
        html: Some(
            "<p>Reservoir <strong>synthetic selection</strong> — confirm before saving.</p>".into(),
        ),
        png: None,
        file: None,
        note: String::new(),
        topic: settings.current_topic,
        source,
        related_item_id: None,
    };
    if kind == "image" {
        let mut out = std::io::Cursor::new(Vec::new());
        let pixels = image::RgbaImage::from_fn(2, 2, |x, y| match (x, y) {
            (0, 0) => image::Rgba([255, 0, 0, 255]),
            (1, 0) => image::Rgba([0, 255, 0, 255]),
            (0, 1) => image::Rgba([0, 0, 255, 255]),
            _ => image::Rgba([255, 255, 255, 255]),
        });
        pixels
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|_| "Fixture image unavailable")?;
        capture.kind = Kind::Image;
        capture.text.clear();
        capture.html = None;
        capture.png = Some(out.into_inner());
    } else if kind != "text" {
        return Err("Unsupported fixture".into());
    }
    stage(&app, vec![capture], fg, false, "choice").map_err(str::to_string)
}

#[tauri::command]
pub fn fit_review(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
    height: f64,
) -> Result<(), String> {
    if window.label() != "review" || !height.is_finite() {
        return Err("Invalid review size".into());
    }
    let state = app.state::<ReviewState>();
    let slot = state.pending.lock().map_err(|_| "Review unavailable")?;
    if !slot.as_ref().is_some_and(|p| p.id == id) {
        return Err("Review expired".into());
    }
    let size = window.inner_size().map_err(|_| "Review unavailable")?;
    let scale = window.scale_factor().map_err(|_| "Review unavailable")?;
    let max_height = window
        .current_monitor()
        .ok()
        .flatten()
        .map(|m| m.work_area().size.height as f64 / scale - 24.)
        .unwrap_or(700.);
    let height = height.ceil().clamp(56., max_height.clamp(56., 700.));
    let hwnd = window.hwnd().map_err(|_| "Review unavailable")?.0 as usize;
    // A late framework resize can re-show a dismissed window. Resize without SWP_SHOWWINDOW,
    // keeping the draft lock until the native size operation completes.
    platform::resize_noactivate(hwnd, size.width, (height * scale).ceil() as u32);
    if let (Ok(position), Ok(Some(monitor))) = (window.outer_position(), window.current_monitor()) {
        let a = monitor.work_area();
        let max_y = (a.position.y + a.size.height as i32 - (height * scale).ceil() as i32)
            .max(a.position.y);
        let y = position.y.clamp(a.position.y, max_y);
        if y != position.y {
            let _ = window.set_position(tauri::PhysicalPosition::new(position.x, y));
        }
    }
    Ok(())
}
