//! Frozen screenshot session. Only the confirmed crop reaches capture storage.
use crate::{AppState, platform, review};
use image::{
    ImageEncoder, RgbaImage,
    codecs::png::{CompressionType, FilterType, PngEncoder},
    imageops,
};
use reservoir_core::{capture::Kind, items::Capture};
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
const MAX_PIXELS: u64 = 32_000_000;
struct Frame {
    x: i32,
    y: i32,
    pixels: RgbaImage,
}
struct Session {
    id: u64,
    frame: Frame,
    image: String,
    foreground: platform::Foreground,
    review: Option<u64>,
    region: Option<Region>,
    focus_seen: bool,
    adjusting: bool,
    started: Instant,
    source_windows: Option<Vec<platform::CaptureWindow>>,
}
pub struct State {
    session: Mutex<Option<Session>>,
    generation: AtomicU64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Region {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    id: u64,
    image: String,
    width: u32,
    height: u32,
    review_id: Option<u64>,
    region: Option<Region>,
    adjusting: bool,
}
fn png(image: &RgbaImage) -> Result<Vec<u8>, &'static str> {
    let mut out = Vec::new();
    // Keep the full-resolution scene lossless and compact. Fixed filters can
    // inflate IPC payloads; optimize the existing PNG hot paths in development.
    PngEncoder::new_with_quality(&mut out, CompressionType::Fast, FilterType::Adaptive)
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|_| "screenshot_failed")?;
    Ok(out)
}
fn capture_frame() -> Result<Frame, &'static str> {
    let monitors = xcap::Monitor::all().map_err(|_| "screenshot_failed")?;
    let mut bounds = Vec::new();
    for monitor in monitors {
        let (x, y, w, h) = (
            monitor.x().map_err(|_| "screenshot_failed")?,
            monitor.y().map_err(|_| "screenshot_failed")?,
            monitor.width().map_err(|_| "screenshot_failed")?,
            monitor.height().map_err(|_| "screenshot_failed")?,
        );
        bounds.push((monitor, x, y, w, h));
    }
    let left = bounds
        .iter()
        .map(|m| i64::from(m.1))
        .min()
        .ok_or("screenshot_failed")?;
    let top = bounds
        .iter()
        .map(|m| i64::from(m.2))
        .min()
        .ok_or("screenshot_failed")?;
    let right = bounds
        .iter()
        .map(|m| i64::from(m.1) + i64::from(m.3))
        .max()
        .ok_or("screenshot_failed")?;
    let bottom = bounds
        .iter()
        .map(|m| i64::from(m.2) + i64::from(m.4))
        .max()
        .ok_or("screenshot_failed")?;
    let (width, height) = (
        u32::try_from(right - left).map_err(|_| "screenshot_failed")?,
        u32::try_from(bottom - top).map_err(|_| "screenshot_failed")?,
    );
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_PIXELS {
        return Err("screenshot_failed");
    }
    let mut pixels = RgbaImage::new(width, height);
    for (monitor, x, y, w, h) in bounds {
        let image = monitor.capture_image().map_err(|_| "screenshot_failed")?;
        if image.dimensions() != (w, h) {
            return Err("screenshot_failed");
        }
        imageops::replace(&mut pixels, &image, i64::from(x) - left, i64::from(y) - top);
    }
    Ok(Frame {
        x: left as i32,
        y: top as i32,
        pixels,
    })
}
pub fn initialize(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    app.manage(State {
        session: Mutex::new(None),
        generation: AtomicU64::new(0),
    });
    WebviewWindowBuilder::new(
        app,
        "screenshot",
        WebviewUrl::App("index.html?window=screenshot".into()),
    )
    .title("Runnel screenshot")
    .inner_size(400., 300.)
    .min_inner_size(1., 1.)
    .decorations(false)
    .shadow(false)
    .resizable(false)
    .skip_taskbar(true)
    .always_on_top(true)
    .visible(false)
    .build()?;
    Ok(())
}
pub fn awaiting_selection(app: &tauri::AppHandle) -> bool {
    app.state::<State>()
        .session
        .lock()
        .map(|s| s.as_ref().is_some_and(|s| s.review.is_none()))
        .unwrap_or(false)
}
pub fn active(app: &tauri::AppHandle) -> bool {
    app.state::<State>()
        .session
        .lock()
        .map(|s| s.is_some())
        .unwrap_or(true)
}
fn install(
    app: &tauri::AppHandle,
    frame: Frame,
    foreground: platform::Foreground,
    started: Instant,
    source_windows: Option<Vec<platform::CaptureWindow>>,
) -> Result<(), &'static str> {
    use base64::Engine;
    let encoding = Instant::now();
    let image = format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png(&frame.pixels)?)
    );
    tracing::info!(
        encoding_ms = encoding.elapsed().as_millis() as u64,
        "screenshot encoded"
    );
    let state = app.state::<State>();
    let mut slot = state.session.lock().map_err(|_| "save_failed")?;
    if slot.is_some() {
        return Err("review_open");
    }
    let id = state.generation.fetch_add(1, Ordering::SeqCst) + 1;
    *slot = Some(Session {
        id,
        frame,
        image,
        foreground,
        review: None,
        region: None,
        focus_seen: false,
        adjusting: false,
        started,
        source_windows,
    });
    drop(slot);
    let handle = app.clone();
    let posted = app.run_on_main_thread(move || {
        let state = handle.state::<State>();
        let Ok(slot) = state.session.lock() else {
            return;
        };
        let Some(s) = slot.as_ref().filter(|s| s.id == id) else {
            return;
        };
        if let Some(w) = handle.get_webview_window("screenshot") {
            let _ = w.set_position(tauri::PhysicalPosition::new(s.frame.x, s.frame.y));
            if let Ok(hwnd) = w.hwnd() {
                platform::resize_noactivate(
                    hwnd.0 as usize,
                    s.frame.pixels.width(),
                    s.frame.pixels.height(),
                );
            }
            // The window is shown only after its frozen image has decoded in the WebView.
            let _ = w.emit("screenshot-opened", id);
        }
    });
    if posted.is_err() {
        release(app, id);
        return Err("screenshot_failed");
    }
    let timeout = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(60));
        release_if(&timeout, id, true);
    });
    Ok(())
}
pub fn begin(app: &tauri::AppHandle, foreground: platform::Foreground) -> Result<(), &'static str> {
    if active(app) {
        return Err("review_open");
    }
    let started = Instant::now();
    let source_windows = platform::capture_windows();
    let frame = capture_frame()?;
    tracing::info!(
        capture_ms = started.elapsed().as_millis() as u64,
        "screenshot acquired"
    );
    install(app, frame, foreground, started, Some(source_windows))
}
#[tauri::command]
pub fn get_screenshot(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Option<View>, String> {
    if window.label() != "screenshot" {
        return Err("Screenshot window only".into());
    }
    Ok(app
        .state::<State>()
        .session
        .lock()
        .map_err(|_| "Screenshot unavailable")?
        .as_ref()
        .map(|s| View {
            id: s.id,
            image: s.image.clone(),
            width: s.frame.pixels.width(),
            height: s.frame.pixels.height(),
            review_id: s.review,
            region: s.region,
            adjusting: s.adjusting,
        }))
}
#[tauri::command]
pub fn reveal_screenshot(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
) -> Result<(), String> {
    if window.label() != "screenshot" {
        return Err("Screenshot window only".into());
    }
    let state = app.state::<State>();
    let slot = state.session.lock().map_err(|_| "Screenshot unavailable")?;
    if !slot
        .as_ref()
        .is_some_and(|s| s.id == id && s.review.is_none())
    {
        return Err("Screenshot expired".into());
    }
    window.show().map_err(|_| "Screenshot unavailable")?;
    let result = window
        .set_focus()
        .map_err(|_| "Screenshot unavailable".to_string());
    if let Some(s) = slot.as_ref() {
        tracing::info!(
            preparation_ms = s.started.elapsed().as_millis() as u64,
            "screenshot displayed"
        );
    }
    result
}
fn validate(region: Region, width: u32, height: u32) -> Result<(), String> {
    if region.width < 2
        || region.height < 2
        || region.x.checked_add(region.width).is_none_or(|x| x > width)
        || region
            .y
            .checked_add(region.height)
            .is_none_or(|y| y > height)
    {
        return Err("Invalid screenshot region".into());
    }
    Ok(())
}
fn prepare_crop(
    app: &tauri::AppHandle,
    s: &Session,
    region: Region,
) -> Result<(Capture, platform::Foreground, (i32, i32)), String> {
    validate(region, s.frame.pixels.width(), s.frame.pixels.height())?;
    let crop = imageops::crop_imm(
        &s.frame.pixels,
        region.x,
        region.y,
        region.width,
        region.height,
    )
    .to_image();
    let settings = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .settings()
        .map_err(|_| "Settings unavailable")?;
    if settings.paused {
        return Err("Collection is paused".into());
    }
    let source_region = [
        i64::from(s.frame.x) + i64::from(region.x),
        i64::from(s.frame.y) + i64::from(region.y),
        i64::from(s.frame.x) + i64::from(region.x) + i64::from(region.width),
        i64::from(s.frame.y) + i64::from(region.y) + i64::from(region.height),
    ];
    let capture_foreground = match &s.source_windows {
        Some(windows) => {
            platform::screenshot_context(windows, source_region).unwrap_or_else(|| {
                platform::Foreground {
                    hwnd: s.foreground.hwnd,
                    source: Default::default(),
                }
            })
        }
        None => s.foreground.clone(), // Dedicated synthetic fixture only.
    };
    let capture = Capture {
        kind: Kind::Image,
        text: String::new(),
        html: None,
        png: Some(png(&crop).map_err(str::to_string)?),
        file: None,
        note: String::new(),
        topic: settings.current_topic,
        source: capture_foreground.source.clone(),
        related_item_id: None,
    };
    let anchor = (
        s.frame.x + region.x as i32 + region.width as i32 - 1,
        s.frame.y + region.y as i32 + region.height as i32 - 1,
    );
    Ok((capture, capture_foreground, anchor))
}

#[tauri::command]
pub async fn select_screenshot(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
    region: Region,
) -> Result<u64, String> {
    if window.label() != "screenshot" {
        return Err("Screenshot window only".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<State>();
        let mut slot = state.session.lock().map_err(|_| "Screenshot unavailable")?;
        let s = slot
            .as_mut()
            .filter(|s| s.id == id && s.review.is_none())
            .ok_or("Screenshot expired")?;
        let (capture, capture_foreground, anchor) = prepare_crop(&app, s, region)?;
        let review = review::stage_frozen(&app, capture, capture_foreground, anchor, id)
            .map_err(str::to_string)?;
        s.review = Some(review);
        s.region = Some(region);
        Ok(review)
    })
    .await
    .map_err(|_| "Screenshot unavailable".to_string())?
}

/// Suspend confirmation before any drag changes the visible region. Lock order
/// matches review cancellation: pending review, then frozen screenshot session.
#[tauri::command]
pub fn begin_screenshot_adjustment(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
    review_id: u64,
) -> Result<(), String> {
    if window.label() != "screenshot" {
        return Err("Screenshot window only".into());
    }
    let reviews = app.state::<review::ReviewState>();
    let mut pending = reviews.pending.lock().map_err(|_| "Review unavailable")?;
    let p = pending
        .as_mut()
        .filter(|p| p.id == review_id && p.screenshot == Some(id) && !p.adjusting)
        .ok_or("Review expired")?;
    let state = app.state::<State>();
    let mut slot = state.session.lock().map_err(|_| "Screenshot unavailable")?;
    let s = slot
        .as_mut()
        .filter(|s| s.id == id && s.review == Some(review_id) && !s.adjusting)
        .ok_or("Screenshot expired")?;
    p.adjusting = true;
    s.adjusting = true;
    if let Some(w) = app.get_webview_window("review") {
        let _ = w.emit("review-adjusting", review_id);
        platform::hide_window(&w);
    }
    Ok(())
}

/// Commit a changed crop, or pass no region to restore the prior crop after a
/// cancelled pointer gesture. The review identity/mode and its UI note survive.
#[tauri::command]
pub async fn finish_screenshot_adjustment(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: u64,
    review_id: u64,
    region: Option<Region>,
) -> Result<Region, String> {
    if window.label() != "screenshot" {
        return Err("Screenshot window only".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let committed;
        {
            let reviews = app.state::<review::ReviewState>();
            let mut pending = reviews.pending.lock().map_err(|_| "Review unavailable")?;
            let p = pending
                .as_mut()
                .filter(|p| p.id == review_id && p.screenshot == Some(id) && p.adjusting)
                .ok_or("Review expired")?;
            let state = app.state::<State>();
            let mut slot = state.session.lock().map_err(|_| "Screenshot unavailable")?;
            let s = slot
                .as_mut()
                .filter(|s| s.id == id && s.review == Some(review_id) && s.adjusting)
                .ok_or("Screenshot expired")?;
            if let Some(region) = region {
                let (mut capture, foreground, anchor) = prepare_crop(&app, s, region)?;
                // The crop may change its source, but not the user's chosen topic.
                capture.topic = p.captures.first().ok_or("Review expired")?.topic.clone();
                p.captures = vec![capture];
                p.foreground = foreground;
                p.anchor = anchor;
                s.region = Some(region);
            }
            committed = s.region.ok_or("Screenshot expired")?;
            p.adjusting = false;
            p.changed = Instant::now();
            s.adjusting = false;
        }
        review::present(&app).map_err(str::to_string)?;
        Ok(committed)
    })
    .await
    .map_err(|_| "Screenshot unavailable".to_string())?
}

pub fn show_background(app: &tauri::AppHandle, id: u64) {
    let state = app.state::<State>();
    let Ok(slot) = state.session.lock() else {
        return;
    };
    if slot
        .as_ref()
        .is_some_and(|s| s.id == id && s.review.is_some())
    {
        if let Some(w) = app.get_webview_window("screenshot") {
            if let Ok(h) = w.hwnd() {
                platform::show_noactivate(h.0 as usize);
            }
        }
    }
}
pub fn release(app: &tauri::AppHandle, id: u64) {
    release_if(app, id, false);
}
fn release_if(app: &tauri::AppHandle, id: u64, unselected_only: bool) {
    let state = app.state::<State>();
    let Ok(mut slot) = state.session.lock() else {
        return;
    };
    if !slot
        .as_ref()
        .is_some_and(|s| s.id == id && (!unselected_only || s.review.is_none()))
    {
        return;
    }
    *slot = None;
    if let Some(w) = app.get_webview_window("screenshot") {
        platform::hide_window(&w);
        let _ = w.emit("screenshot-closed", id);
    }
}
#[tauri::command]
pub fn cancel_screenshot(app: tauri::AppHandle, id: u64) -> Result<(), String> {
    let state = app.state::<State>();
    let (review, foreground) = {
        let slot = state.session.lock().map_err(|_| "Screenshot unavailable")?;
        let Some(s) = slot.as_ref().filter(|s| s.id == id) else {
            return Ok(());
        };
        (s.review, s.foreground.hwnd)
    };
    if let Some(review) = review {
        review::cancel_review(app.clone(), review)?;
    } else {
        release(&app, id);
        platform::restore_focus(foreground);
    }
    Ok(())
}
pub fn cancel_active(app: &tauri::AppHandle) {
    let id = app
        .state::<State>()
        .session
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| s.id));
    if let Some(id) = id {
        let _ = cancel_screenshot(app.clone(), id);
    }
}
pub fn follow_focus(app: &tauri::AppHandle) {
    let Some(w) = app.get_webview_window("screenshot") else {
        return;
    };
    if !w.is_visible().unwrap_or(false) {
        return;
    }
    let focus = platform::foreground_handle();
    let own = w.hwnd().ok().map(|h| h.0 as usize);
    let review = app
        .get_webview_window("review")
        .and_then(|w| w.hwnd().ok())
        .map(|h| h.0 as usize);
    let state = app.state::<State>();
    let Ok(mut slot) = state.session.lock() else {
        return;
    };
    let Some(s) = slot.as_mut() else { return };
    if Some(focus) == own || Some(focus) == review {
        s.focus_seen = true;
        return;
    }
    // Windows may defer our initial activation. Only treat a later loss of owned focus as a switch-away.
    if !s.focus_seen {
        return;
    }
    let cancel = s.review.is_none();
    let id = s.id;
    drop(slot);
    if cancel {
        release_if(app, id, true);
    } else {
        platform::hide_window(&w);
    }
}
#[tauri::command]
pub fn stage_screenshot_fixture(
    app: tauri::AppHandle,
    source_case: Option<String>,
) -> Result<(), String> {
    if !cfg!(debug_assertions) {
        return Err("Fixture disabled".into());
    }
    let allowed = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../artifacts/m2-frozen-data")
        .canonicalize()
        .map_err(|_| "Fixture disabled")?;
    if app.state::<AppState>().data_dir != allowed {
        return Err("Use the dedicated screenshot fixture data directory".into());
    }
    if review::has_pending(&app) {
        return Err("Capture already pending".into());
    }
    let pixels = RgbaImage::from_fn(1200, 800, |x, y| {
        image::Rgba([(x % 256) as u8, (y % 256) as u8, 173, 255])
    });
    let main = app
        .get_webview_window("main")
        .ok_or("Fixture main window unavailable")?;
    let hwnd = main
        .hwnd()
        .map_err(|_| "Fixture main window unavailable")?
        .0 as usize;
    let source_windows = match source_case.as_deref() {
        None => None,
        Some("selected-window") | Some("mixed-windows") => {
            // The target is a real owned window, with generated snapshot geometry.
            // It may be hidden after another test; its identity is still this process.
            Some(vec![platform::CaptureWindow {
                hwnd,
                pid: std::process::id(),
                rect: if source_case.as_deref() == Some("mixed-windows") {
                    [0, 0, 300, 800]
                } else {
                    [0, 0, 1200, 800]
                },
                source_allowed: true,
            }])
        }
        Some(_) => return Err("Unsupported source fixture".into()),
    };
    let foreground = platform::Foreground {
        hwnd,
        source: reservoir_core::items::Source {
            title: if source_windows.is_some() {
                String::new()
            } else {
                "Synthetic frozen screenshot".into()
            },
            app: if source_windows.is_some() {
                "explorer.exe".into()
            } else {
                "reservoir-desktop.exe".into()
            },
            ..Default::default()
        },
    };
    install(
        &app,
        Frame { x: 0, y: 0, pixels },
        foreground,
        Instant::now(),
        source_windows,
    )
    .map_err(str::to_string)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_png_preserves_every_rgba_pixel() {
        let pixels = RgbaImage::from_fn(127, 79, |x, y| {
            image::Rgba([x as u8, y as u8, (x * y) as u8, (x + y) as u8])
        });
        let encoded = png(&pixels).unwrap();
        let decoded = image::load_from_memory(&encoded).unwrap().to_rgba8();
        assert_eq!(decoded, pixels);
    }
    #[test]
    #[ignore = "Explicit high-DPI screenshot encoding profile; generated pixels only"]
    fn profile_desktop_png_encoding() {
        let pixels = RgbaImage::from_fn(3072, 1920, |x, y| {
            image::Rgba([
                (x % 256) as u8,
                (y % 256) as u8,
                ((x / 40 + y / 30) % 256) as u8,
                255,
            ])
        });
        let started = Instant::now();
        let mut previous = std::io::Cursor::new(Vec::new());
        pixels
            .write_to(&mut previous, image::ImageFormat::Png)
            .unwrap();
        let default_ms = started.elapsed().as_millis();
        let started = Instant::now();
        let current = png(&pixels).unwrap();
        let fast_ms = started.elapsed().as_millis();
        assert_eq!(
            image::load_from_memory(&current).unwrap().to_rgba8(),
            pixels
        );
        println!(
            "{}",
            serde_json::json!({"scope":"Generated 3072x1920 RGBA; default writer and explicit Fast/Adaptive PNG, both with optimized development dependencies","defaultMilliseconds":default_ms,"currentMilliseconds":fast_ms,"defaultBytes":previous.get_ref().len(),"currentBytes":current.len()})
        );
    }
    #[test]
    fn rejects_empty_overflow_and_outside_regions() {
        for r in [
            Region {
                x: 0,
                y: 0,
                width: 0,
                height: 4,
            },
            Region {
                x: u32::MAX,
                y: 0,
                width: 10,
                height: 10,
            },
            Region {
                x: 90,
                y: 0,
                width: 20,
                height: 10,
            },
        ] {
            assert!(validate(r, 100, 100).is_err());
        }
        assert!(
            validate(
                Region {
                    x: 0,
                    y: 0,
                    width: 100,
                    height: 100
                },
                100,
                100
            )
            .is_ok()
        );
    }
}
