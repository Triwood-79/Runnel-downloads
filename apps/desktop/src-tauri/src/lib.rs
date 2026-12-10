mod uninstall;
mod batches;
mod browser_bridge;
mod capture_image;
mod capture_link;
mod capture_runtime;
mod cleanup_recycle;
mod receipt_monitor;
mod inbox;
mod platform;
mod review;
mod screenshot;
mod selection;
use reservoir_core::{Settings, Store};
use serde::Serialize;
use std::{path::PathBuf, sync::Mutex};
use tauri::{
    Emitter, Manager,
    menu::{Menu, MenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use tauri_plugin_autostart::ManagerExt;

struct AppState {
    store: Mutex<Store>,
    data_dir: PathBuf,
    _log_guard: tracing_appender::non_blocking::WorkerGuard,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    settings: Settings,
    inbox: i64,
    batches: i64,
    recycle: i64,
    data_dir: String,
    library_directory: String,
    system_language: String,
    version: String,
    items: Vec<reservoir_core::items::Item>,
    hotkey_conflicts: Vec<String>,
    batch_api_version: u8,
    receipt_monitor_version:u8,
    result_return_enabled:bool,
    onboarding_version:u8,
}
fn system_language() -> String {
    if sys_locale::get_locale()
        .unwrap_or_default()
        .starts_with("zh")
    {
        "zh-CN".into()
    } else {
        "en".into()
    }
}
fn snapshot(app: &tauri::AppHandle) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "Storage is unavailable")?;
    let settings = store
        .settings()
        .map_err(|_| "Settings could not be loaded")?;
    let counts = store
        .counts()
        .map_err(|_| "Collection counts could not be loaded")?;
    Ok(Snapshot {
        onboarding_version: store.onboarding_version().map_err(|_| "Guide status unavailable")?,
        batch_api_version: 1,
        result_return_enabled: reservoir_core::RESULT_RETURN_ENABLED,
        receipt_monitor_version:if app.try_state::<receipt_monitor::Runtime>().is_some(){1}else{0},
        items: store
            .inbox_items()
            .map_err(|_| "Items could not be loaded")?,
        hotkey_conflicts: app
            .try_state::<capture_runtime::Runtime>()
            .and_then(|r| r.conflicts.lock().ok().map(|v| v.clone()))
            .unwrap_or_default(),
        settings,
        inbox: counts.inbox,
        batches: counts.batches,
        recycle: counts.recycle,
        data_dir: state.data_dir.to_string_lossy().into(),
        library_directory: store.library_directory().map_err(|_| "Library location unavailable")?,
        system_language: system_language(),
        version: app.package_info().version.to_string(),
    })
}
#[tauri::command]
fn get_snapshot(app: tauri::AppHandle) -> Result<Snapshot, String> {
    snapshot(&app)
}
fn apply_settings(
    app: &tauri::AppHandle,
    mut settings: Settings,
    preserve_current_topic: bool,
) -> Result<Snapshot, String> {
    let state = app.state::<AppState>();
    let mut store = state.store.lock().map_err(|_| "Storage is unavailable")?;
    let previous = store
        .settings()
        .map_err(|_| "Settings could not be loaded")?;
    if preserve_current_topic {
        settings.current_topic.clone_from(&previous.current_topic);
    }
    settings.validate().map_err(|_| "Unsupported setting value")?;
    let manager = app.autolaunch();
    let before = manager
        .is_enabled()
        .map_err(|_| "Startup setting could not be read")?;
    if settings.autostart != before {
        if settings.autostart {
            manager.enable()
        } else {
            manager.disable()
        }
        .map_err(|_| "Startup setting could not be changed")?;
    }
    if store.save_settings(&settings).is_err() {
        if settings.autostart != before {
            let rollback = if before {
                manager.enable()
            } else {
                manager.disable()
            };
            if rollback.is_err() {
                tracing::error!("startup rollback failed");
            }
        }
        return Err("Settings could not be saved".into());
    }
    drop(store);
    if previous.hotkeys != settings.hotkeys {
        capture_runtime::rebind(app, settings.clone());
    }
    if let Err(error) = refresh_tray(app, &settings) {
        tracing::warn!("tray refresh failed");
        let _ = error;
    }
    let _ = app.emit("preferences-changed", ());
    tracing::info!(
        language_changed = previous.language != settings.language,
        theme_changed = previous.theme != settings.theme,
        "preferences updated"
    );
    snapshot(app)
}
#[tauri::command]
fn set_preferences(
    app: tauri::AppHandle,
    settings: Settings,
    preserve_current_topic: Option<bool>,
) -> Result<Snapshot, String> {
    apply_settings(&app, settings, preserve_current_topic.unwrap_or(false))
}
#[tauri::command]
fn complete_onboarding(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Result<Snapshot,String> {
    if window.label() != "main" { return Err("Main window only".into()); }
    app.state::<AppState>().store.lock().map_err(|_| "Storage unavailable")?.complete_onboarding().map_err(|_| "Guide could not be saved")?;
    snapshot(&app)
}
fn reveal(app: &tauri::AppHandle, page: &str) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        let _ = window.emit("navigate", page);
    }
}
fn tray_menu(app: &tauri::AppHandle, settings: &Settings) -> tauri::Result<Menu<tauri::Wry>> {
    let zh = if settings.language == "system" {
        system_language() == "zh-CN"
    } else {
        settings.language == "zh-CN"
    };
    let open = MenuItem::with_id(
        app,
        "open",
        if zh {
            "打开 Runnel"
        } else {
            "Open Runnel"
        },
        true,
        None::<&str>,
    )?;
    let pause = MenuItem::with_id(
        app,
        "pause",
        match (zh, settings.paused) {
            (true, true) => "恢复收集",
            (true, false) => "暂停收集",
            (false, true) => "Resume collection",
            (false, false) => "Pause collection",
        },
        true,
        None::<&str>,
    )?;
    let topic = MenuItem::with_id(
        app,
        "topic",
        if zh {
            "设置当前话题…"
        } else {
            "Set current topic…"
        },
        true,
        None::<&str>,
    )?;
    let preferences = MenuItem::with_id(
        app,
        "settings",
        if zh { "设置" } else { "Settings" },
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(
        app,
        "quit",
        if zh { "退出" } else { "Quit" },
        true,
        None::<&str>,
    )?;
    Menu::with_items(app, &[&open, &pause, &topic, &preferences, &quit])
}
fn refresh_tray(app: &tauri::AppHandle, settings: &Settings) -> tauri::Result<()> {
    if let Some(tray) = app.tray_by_id("main") {
        tray.set_menu(Some(tray_menu(app, settings)?))?;
    }
    Ok(())
}
fn handle_menu(app: &tauri::AppHandle, id: &str) {
    match id {
        "quit" => app.exit(0),
        "open" => reveal(app, "inbox"),
        "settings" => reveal(app, "settings"),
        "topic" => reveal(app, "topic"),
        "pause" => match snapshot(app) {
            Ok(state) => {
                let mut settings = state.settings;
                settings.paused = !settings.paused;
                if apply_settings(app, settings, true).is_err() {
                    let _ = app.emit("operation-failed", ());
                }
            }
            Err(_) => {
                let _ = app.emit("operation-failed", ());
            }
        },
        _ => {}
    }
}
fn data_directory(app: &tauri::App) -> Result<PathBuf, Box<dyn std::error::Error>> {
    if cfg!(debug_assertions) {
        if let Some(path) = std::env::var_os("RESERVOIR_TEST_DATA_DIR") {
            let directory = PathBuf::from(path);
            let checkout_artifacts = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../../artifacts")
                .canonicalize()?;
            std::fs::create_dir_all(&directory)?;
            let directory = directory.canonicalize()?;
            if !directory.starts_with(checkout_artifacts) {
                return Err("Test data must stay under this checkout's artifacts".into());
            }
            return Ok(directory);
        }
    }
    Ok(app.path().app_data_dir()?)
}
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            reveal(app, "inbox");
            let _ = app.emit("second-instance", ());
        }))
        .plugin(
            tauri_plugin_autostart::Builder::new()
                // Keep the existing Windows Run-entry identity across the display rename.
                .app_name("Reservoir")
                .args(["--autostart"])
                .build(),
        )
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            complete_onboarding,
            batches::selected_batch_items,
            batches::seal_batch,
            batches::list_batches,
            batches::get_batch,
            batches::get_batch_pack_info,
            batches::confirm_batch_handoff,
            batches::confirm_batch_handoffs,
            batches::undo_batch_handoff,
            batches::preview_batch_receipt,
            batches::apply_batch_receipt,
            batches::read_batch_receipt,
            batches::open_result_folder,
            receipt_monitor::list_receipt_files,
            receipt_monitor::acknowledge_receipt_file,
            batches::verify_batch_outputs,
            batches::apply_manual_batch_result,
            batches::get_batch_cleanup,
            batches::preview_batch_cleanup,
            batches::apply_batch_cleanup,
            batches::retry_batch_cleanup,
            batches::copy_cleanup_report,
            batches::edit_batch_request,
            batches::unseal_batch,
            batches::delete_batch,
            batches::delete_batches,
            batches::list_templates,
            batches::save_batch_template,
            batches::delete_batch_template,
            batches::handoff_batch,
            batches::export_batch,
            batches::choose_pack_export_directory,
            batches::copy_library_entry,
            set_preferences,
            capture_runtime::set_hotkey_recording,
            capture_runtime::get_quick_context,
            capture_runtime::list_capture_topics,
            capture_runtime::manage_capture_topic,
            capture_runtime::dismiss_quick_note,
            capture_runtime::save_quick_note,
            capture_runtime::read_capture_html,
            capture_image::read_capture_image,
            capture_link::open_capture_link,
            inbox::query_inbox,
            inbox::matching_inbox_ids,
            inbox::get_inbox_item,
            inbox::related_inbox_choices,
            inbox::edit_inbox_item,
            inbox::query_recycle_bin,
            inbox::move_to_recycle_bin,
            inbox::restore_from_recycle_bin,
            capture_runtime::attach_dropped_files,
            capture_runtime::fit_capture_notice,
            capture_runtime::get_capture_notice,
            capture_runtime::dismiss_capture_notice,
            capture_runtime::stage_capture_notice_fixture,
            capture_runtime::save_capture_markdown,
            capture_runtime::begin_quick_note,
            capture_runtime::open_capture_note,
            capture_runtime::show_capture,
            capture_runtime::attach_capture_files,
            capture_runtime::paste_capture,
            capture_runtime::discard_quick_note,
            review::get_review,
            review::fit_review,
            review::choose_review,
            review::confirm_review,
            review::cancel_review,
            review::stage_review_fixture,
            screenshot::get_screenshot,
            screenshot::reveal_screenshot,
            screenshot::select_screenshot,
            screenshot::begin_screenshot_adjustment,
            screenshot::finish_screenshot_adjustment,
            screenshot::cancel_screenshot,
            screenshot::stage_screenshot_fixture
        ])
        .setup(|app| {
            let data_dir = data_directory(app)?;
            std::fs::create_dir_all(&data_dir)?;
            for child in ["assets", "packs", "reports", "logs"] {
                std::fs::create_dir_all(data_dir.join(child))?;
            }
            let appender = tracing_appender::rolling::Builder::new()
                .rotation(tracing_appender::rolling::Rotation::DAILY)
                .filename_prefix("app")
                .filename_suffix("log")
                .max_log_files(7)
                .build(data_dir.join("logs"))?;
            let (writer, guard) = tracing_appender::non_blocking(appender);
            tracing_subscriber::fmt()
                .with_writer(writer)
                .with_ansi(false)
                .init();
            let mut store = Store::open(&data_dir.join("reservoir.db"))?;
            if reservoir_core::RESULT_RETURN_ENABLED && store.finish_cleanup_jobs(&data_dir,None).is_err(){tracing::warn!("cleanup finalization remains pending");}
            let mut settings = store.settings()?;
            settings.upgrade_capture_ui();
            // Read actual startup state; never enable startup just by opening the app.
            settings.autostart = app.autolaunch().is_enabled()?;
            store.save_settings(&settings)?;
            app.manage(AppState {
                store: Mutex::new(store),
                data_dir,
                _log_guard: guard,
            });
            receipt_monitor::initialize(app.handle());
            let tray = TrayIconBuilder::with_id("main")
                .icon(tauri::include_image!("icons/tray.png"))
                .tooltip("Runnel")
                .menu(&tray_menu(app.handle(), &settings)?)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| handle_menu(app, event.id.as_ref()))
                .on_tray_icon_event(|tray, event| {
                    if matches!(
                        event,
                        TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        }
                    ) {
                        reveal(tray.app_handle(), "inbox");
                    }
                })
                .build(app)?;
            let _ = tray;
            screenshot::initialize(app)?;
            review::initialize(app)?;
            capture_runtime::initialize(app)?;
            selection::initialize(app.handle());
            browser_bridge::initialize(app.handle());
            if !std::env::args().any(|arg| arg == "--autostart" || arg == "--smoke") {
                reveal(app.handle(), "inbox");
            }
            tracing::info!("desktop initialized");
            let _=app.emit_to("main","preferences-changed",());
            if std::env::args().any(|arg| arg == "--smoke") {
                let result = snapshot(app.handle()).map_err(std::io::Error::other)?;
                println!("{}", serde_json::json!({"initialized":true,"inbox":result.inbox,"batches":result.batches,"hotkeyConflictCount":result.hotkey_conflicts.len()}));
                app.handle().exit(0);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" && matches!(event, tauri::WindowEvent::Focused(false) | tauri::WindowEvent::CloseRequested { .. }) {
                capture_runtime::stop_recording(window.app_handle());
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if window.label() == "review" || window.label() == "shade" {
                    review::dismiss(window.app_handle(), true);
                } else if window.label() == "screenshot" {
                    screenshot::cancel_active(window.app_handle());
                } else if window.label() == "quicknote" {
                    capture_runtime::close_quick(window.app_handle());
                } else {
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Desktop initialization failed");
}

pub use browser_bridge::run_native_host_if_requested;

pub use uninstall::run_if_requested as run_uninstall_if_requested;
