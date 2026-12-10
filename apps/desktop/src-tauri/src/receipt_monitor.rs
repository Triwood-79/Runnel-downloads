//! Application-lifetime receipt polling; no automatic parsing, applying or cleanup.
use crate::AppState;
use reservoir_core::receipt_files::{ReceiptMonitor, ReceiptNotice};
use std::sync::Mutex;
use tauri::{Emitter, Manager};
#[derive(Default)]
struct View {
    notices: Vec<ReceiptNotice>,
    acknowledgements: Vec<(String, String)>,
}
#[derive(Default)]
pub struct Runtime(Mutex<View>);
fn main_only(window: &tauri::WebviewWindow) -> Result<(), String> {
    if window.label() == "main" {
        Ok(())
    } else {
        Err("Main window only".into())
    }
}
pub fn initialize(app: &tauri::AppHandle) {
    app.manage(Runtime::default());
    if !reservoir_core::RESULT_RETURN_ENABLED { return; }
    let app = app.clone();
    std::thread::spawn(move || {
        let mut monitor = ReceiptMonitor::default();
        loop {
            {
                let state = app.state::<AppState>();
                let sources = state
                    .store
                    .lock()
                    .ok()
                    .and_then(|store| store.receipt_sources(&state.data_dir).ok());
                if let Some(sources) = sources {
                    monitor.scan(&sources);
                    let changed = if let Ok(mut view) = app.state::<Runtime>().0.lock() {
                        for (id, fingerprint) in view.acknowledgements.drain(..) {
                            monitor.acknowledge(&id, &fingerprint);
                        }
                        let next = monitor.notices();
                        let changed = view.notices != next;
                        view.notices = next;
                        changed
                    } else {
                        false
                    };
                    if changed {
                        let _ = app.emit_to("main", "receipt-files-changed", ());
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
    });
}
#[tauri::command]
pub fn list_receipt_files(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Vec<ReceiptNotice>, String> {
    main_only(&window)?;
    app.try_state::<Runtime>().ok_or("unavailable")?
        .0
        .lock()
        .map(|m| m.notices.clone())
        .map_err(|_| "unavailable".into())
}
#[tauri::command]
pub fn acknowledge_receipt_file(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    fingerprint: String,
) -> Result<(), String> {
    main_only(&window)?;
    {
        let runtime = app.try_state::<Runtime>().ok_or("unavailable")?;
        let mut view = runtime.0.lock().map_err(|_| "unavailable")?;
        if view
            .notices
            .iter()
            .any(|n| n.id == id && n.fingerprint == fingerprint)
        {
            view.notices.retain(|n| n.id != id);
            view.acknowledgements.push((id, fingerprint));
        }
    }
    let _ = app.emit_to("main", "receipt-files-changed", ());
    Ok(())
}
