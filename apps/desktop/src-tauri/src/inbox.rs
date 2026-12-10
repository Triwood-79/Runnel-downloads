use crate::AppState;
use reservoir_core::{
    inbox::{InboxPage, ItemEdit},
    items::Item,
};
use tauri::{Emitter, Manager};
fn main_only(window: &tauri::WebviewWindow) -> std::result::Result<(), String> {
    if window.label() != "main" {
        Err("Main window only".into())
    } else {
        Ok(())
    }
}
#[tauri::command]
pub fn query_inbox(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    keyword: String,
    topic: Option<String>,
    offset: u32,
) -> std::result::Result<InboxPage, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .query_inbox(&keyword, topic.as_deref(), offset, 50)
        .map_err(|_| "Inbox unavailable".into())
}
#[tauri::command]
pub fn matching_inbox_ids(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    keyword: String,
    topic: Option<String>,
) -> std::result::Result<Vec<String>, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .matching_inbox_ids(&keyword, topic.as_deref())
        .map_err(|_| "Selection unavailable".into())
}
#[tauri::command]
pub fn get_inbox_item(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> std::result::Result<Item, String> {
    main_only(&window)?;
    let state = app.state::<AppState>();
    let s = state.store.lock().map_err(|_| "Storage unavailable")?;
    if !s.is_inbox(&id).map_err(|_| "Item unavailable")? {
        return Err("Item unavailable".into());
    }
    s.item(&id)
        .map_err(|_| "Item unavailable")?
        .ok_or("Item unavailable".into())
}
#[tauri::command]
pub fn edit_inbox_item(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    edit: ItemEdit,
) -> std::result::Result<Item, String> {
    main_only(&window)?;
    let item = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .edit_inbox_item(&edit)
        .map_err(|_| "Item changed or invalid; reopen before saving")?;
    let _ = app.emit("items-changed", ());
    Ok(item)
}
#[tauri::command]
pub fn query_recycle_bin(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    keyword: String,
    offset: u32,
) -> std::result::Result<InboxPage, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .query_recycle_bin(&keyword, offset, 50)
        .map_err(|_| "Recycle bin unavailable".into())
}
#[tauri::command]
pub fn move_to_recycle_bin(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    ids: Vec<String>,
) -> std::result::Result<(), String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .move_to_recycle_bin(&ids)
        .map_err(|_| "Move unavailable")?;
    close_trashed_note(&app, &ids);
    let _ = app.emit("items-changed", ());
    Ok(())
}
#[tauri::command]
pub fn restore_from_recycle_bin(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    ids: Vec<String>,
) -> std::result::Result<(), String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .restore_from_recycle_bin(&ids)
        .map_err(|_| "Restore unavailable")?;
    let _ = app.emit("items-changed", ());
    Ok(())
}
fn close_trashed_note(app: &tauri::AppHandle, ids: &[String]) {
    if app
        .get_webview_window("quicknote")
        .is_some_and(|w| w.is_visible().unwrap_or(false))
        && crate::capture_runtime::get_quick_context(app.clone())
            .ok()
            .and_then(|c| c.item)
            .is_some_and(|i| ids.contains(&i.id))
    {
        crate::capture_runtime::close_quick(app);
    }
}
#[tauri::command]
pub fn related_inbox_choices(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> std::result::Result<Vec<reservoir_core::inbox::RelatedChoice>, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .related_inbox_choices()
        .map_err(|_| "Related items unavailable".into())
}
