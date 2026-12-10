use crate::{AppState, platform};
use reservoir_core::{
    batches::{Batch, BatchDeleteTarget, BatchDetail, SealRequest},
    items::Item,
    library,
    templates::Template,
};
use tauri::{Emitter, Manager};
fn main_only(w: &tauri::WebviewWindow) -> Result<(), String> {
    if w.label() == "main" {
        Ok(())
    } else {
        Err("Main window only".into())
    }
}
#[tauri::command]
pub fn selected_batch_items(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    ids: Vec<String>,
) -> Result<Vec<Item>, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .selected_inbox_items(&ids)
        .map_err(|error| match error { reservoir_core::Error::InvalidBatch => "seal_selection_changed".into(), _ => "seal_unavailable".into() })
}
fn seal_error(error: reservoir_core::Error) -> &'static str {
    match error {
        reservoir_core::Error::BatchSelectionChanged => "seal_selection_changed",
        reservoir_core::Error::BatchFilesUnavailable => "seal_files_unavailable",
        reservoir_core::Error::InvalidBatch => "seal_invalid_request",
        _ => "seal_unavailable",
    }
}
#[tauri::command]
pub async fn seal_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    request: SealRequest,
) -> Result<BatchDetail, String> {
    main_only(&window)?;
    if ["quicknote", "review"].iter().any(|label| {
        app.get_webview_window(label)
            .is_some_and(|w| w.is_visible().unwrap_or(false))
    }) {
        return Err("seal_capture_pending".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let result = state
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .seal_batch(&state.data_dir, &request)
            .map_err(seal_error)?;
        let _ = app.emit("items-changed", ());
        Ok(result)
    })
    .await
    .map_err(|_| "Sealing unavailable".to_string())?
}
#[tauri::command]
pub fn list_batches(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Vec<Batch>, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .batches()
        .map_err(|_| "Batches unavailable".into())
}
#[tauri::command]
pub fn get_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<BatchDetail, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .batch_detail(&id)
        .map_err(|_| "Batch unavailable".into())
}
#[tauri::command]
pub fn unseal_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    confirm_handed_off: bool,
) -> Result<(), String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .unseal_batch(&id, confirm_handed_off)
        .map_err(|_| "Batch cannot be unsealed")?;
    let _ = app.emit("items-changed", ());
    Ok(())
}
#[tauri::command]
pub fn delete_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    expected_state: String,
) -> Result<(), String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .delete_batch(&id, &expected_state)
        .map_err(|_| "Batch cannot be deleted")?;
    let _ = app.emit("items-changed", ());
    Ok(())
}
#[tauri::command]
pub async fn delete_batches(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    targets: Vec<BatchDeleteTarget>,
) -> Result<(), String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .delete_batches(&targets)
            .map_err(|_| "Batches cannot be deleted")?;
        let _ = app.emit("items-changed", ());
        Ok(())
    })
    .await
    .map_err(|_| "Batches cannot be deleted".to_string())?
}

#[tauri::command]
pub fn list_templates(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Vec<Template>, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .templates()
        .map_err(|_| "Templates unavailable".into())
}
#[tauri::command]
pub fn save_batch_template(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: Option<String>,
    name: String,
    body: String,
) -> Result<String, String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .save_template(id.as_deref(), &name, &body)
        .map_err(|_| "Template could not be saved".into())
}
#[tauri::command]
pub fn delete_batch_template(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<(), String> {
    main_only(&window)?;
    app.state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .delete_template(&id)
        .map_err(|_| "Template could not be removed".into())
}
#[tauri::command]
pub async fn handoff_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    action: String,
    purpose: Option<String>,
) -> Result<(), String> {
    main_only(&window)?;
    let owner = window.hwnd().map_err(|_| "Window unavailable")?.0 as usize;
    tauri::async_runtime::spawn_blocking(move||{
        let state=app.state::<AppState>();let mut store=state.store.lock().map_err(|_|"Storage unavailable")?;let b=store.batch(&id).map_err(|_|"Batch unavailable")?;
        if !matches!(b.state.as_str(),"sealed"|"copied"|"handed_off"|"receipt_applied"){return Err("Handoff unavailable".to_string())}
        let dir=store.batch_pack_directory(&state.data_dir,&id).map_err(|_|"Pack unavailable")?;
        if matches!(action.as_str(),"markdown"|"instruction") {
            if let Some(purpose)=purpose.as_deref(){store.save_handoff_purpose(&id,purpose).map_err(|_|"Purpose could not be saved")?;}
        }
        match action.as_str(){
            "markdown"=>{let (text,files)=store.chat_handoff_bundle(&state.data_dir,&id).map_err(|_|"Pack or attachments unavailable; nothing was copied")?;platform::write_handoff_chat(owner,&text,&files)?;},
            "instruction"=>{let path=b.export_dir.as_ref().map(std::path::PathBuf::from).unwrap_or(dir.clone()).join("context.md");let actual=String::from_utf8(reservoir_core::pack::read_bounded(&path,256*1024*1024).map_err(|_|"Exported pack is missing; export again before copying the instruction")?).map_err(|_|"Invalid exported pack")?;
                if actual!=store.read_batch_context(&state.data_dir,&id,false).map_err(|_|"Pack unavailable")?{return Err("Exported pack changed; export again".into())}
                let purpose = store.handoff_purpose(&id).map_err(|_| "Purpose unavailable")?;
                let instruction = reservoir_core::pack::local_handoff_instruction(
                    &path.to_string_lossy(),
                    &purpose,
                    &b.instruction,
                    b.language == "zh-CN",
                );
                let library_directory = store.library_directory().map_err(|_| "Settings unavailable")?;
                let parent = library_parent(&state.data_dir, &library_directory);
                let detail = store.batch_detail(&id).map_err(|_| "Batch unavailable")?;
                let library_root = library::archive_batch(parent, &dir, &detail)
                    .map_err(|_| "library_unavailable")?;
                let lookup = library::lookup_instruction(&library_root, b.language == "zh-CN");
                platform::write_handoff_text(owner, &format!("{instruction}\n\n{lookup}"))?;
            },
            "files"=>platform::write_handoff_files(owner,&store.handoff_files(&state.data_dir,&id).map_err(|_|"Some attachments are missing. Open the pack folder and check the originals.")?)?,
            "folder"=>{let path=b.export_dir.as_ref().map(std::path::PathBuf::from).unwrap_or(dir);let path=path.canonicalize().map_err(|_|"Folder unavailable")?;if !path.is_dir(){return Err("Folder unavailable".into())}platform::open_pack_folder(&path)?;},
            "manual"=>{},_=>return Err("Unsupported action".into())
        }
        store.mark_handed_off(&id,&action).map_err(|_|"Action finished but batch status could not be saved. Check before retrying.")?;let _=app.emit("items-changed",());Ok(())
    }).await.map_err(|_|"Handoff unavailable".to_string())?
}
#[tauri::command]
pub async fn export_batch(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let preferred = app
            .state::<AppState>()
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .settings()
            .map_err(|_| "Settings unavailable")?
            .export_directory;
        let picker = app.dialog().file();
        let picker = if preferred.is_empty() {
            picker.set_directory(&app.state::<AppState>().data_dir)
        } else {
            picker.set_directory(preferred)
        };
        let Some(folder) = picker.blocking_pick_folder() else {
            return Ok(None);
        };
        let destination = folder.into_path().map_err(|_| "Unsupported folder")?;
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "Storage unavailable")?;
        let path = store
            .export_batch(&state.data_dir, &id, &destination)
            .map_err(|_| "Export failed; existing folders are never overwritten")?;
        store
            .mark_handed_off(&id, "export")
            .map_err(|_| "Export saved but status update failed")?;
        let _ = app.emit("items-changed", ());
        Ok(Some(path.to_string_lossy().into_owned()))
    })
    .await
    .map_err(|_| "Export unavailable".to_string())?
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PackInfo {
    path: String,
    tokens: usize,
    attachments: usize,
    purpose: String,
    request_needs_resend: bool,
}
#[tauri::command]
pub fn get_batch_pack_info(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<PackInfo, String> {
    main_only(&window)?;
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "Storage unavailable")?;
    let detail = store.batch_detail(&id).map_err(|_| "Batch unavailable")?;
    if detail.batch.state == "closed" {
        return Ok(PackInfo {
            request_needs_resend: false,
            path: String::new(),
            tokens: 0,
            purpose: String::new(),
            attachments: 0,
        });
    }
    let text = store
        .chat_handoff_preview(&state.data_dir, &id)
        .map_err(|_| "Pack changed or unavailable")?;
    let path = detail
        .batch
        .export_dir
        .as_ref()
        .map(std::path::PathBuf::from)
        .unwrap_or(
            store
                .batch_pack_directory(&state.data_dir, &id)
                .map_err(|_| "Pack unavailable")?,
        );
    Ok(PackInfo {
        request_needs_resend: store
            .request_needs_resend(&id)
            .map_err(|_| "Request unavailable")?,
        path: path.to_string_lossy().into_owned(),
        tokens: reservoir_core::pack::estimate_tokens(&text),
        purpose: store
            .handoff_purpose(&id)
            .map_err(|_| "Purpose unavailable")?,
        attachments: detail
            .items
            .iter()
            .filter(|e| e.item.image_path.is_some() || e.item.file_path.is_some())
            .count(),
    })
}

#[tauri::command]
pub async fn edit_batch_request(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    expected_instruction: String,
    instruction: String,
    unified: Option<bool>,
) -> Result<BatchDetail, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "Storage unavailable")?;
        let result = if unified.unwrap_or(false) {
            store.edit_batch_brief(&state.data_dir, &id, &expected_instruction, &instruction)
        } else {
            store.edit_batch_request(&state.data_dir, &id, &expected_instruction, &instruction)
        }
        .map_err(|_| "Request changed or batch no longer editable")?;
        let _ = app.emit("items-changed", ());
        Ok(result)
    })
    .await
    .map_err(|_| "Request unavailable".to_string())?
}

#[tauri::command]
pub async fn choose_pack_export_directory(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    for_library: Option<bool>,
) -> Result<Option<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move||{
        let Some(folder)=app.dialog().file().blocking_pick_folder() else {return Ok(None)};
        let path=folder.into_path().map_err(|_|"Unsupported directory")?;
        use std::path::{Component,Prefix};
        if !matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_))){return Err("Choose a local directory".to_string())}
        let state=app.state::<AppState>();let mut store=state.store.lock().map_err(|_|"Storage unavailable")?;let mut settings=store.settings().map_err(|_|"Settings unavailable")?;
        let chosen = path.to_string_lossy().into_owned();
        if for_library == Some(true) {
            store.save_library_directory(&path).map_err(|_|"Directory could not be saved")?;
        } else {
            settings.export_directory = chosen.clone();
            store.save_settings(&settings).map_err(|_|"Settings could not be saved")?;
        }
        let _=app.emit("preferences-changed",());
        Ok(Some(chosen))
    }).await.map_err(|_|"Directory picker unavailable".to_string())?
}

fn library_parent<'a>(data_dir: &'a std::path::Path, directory: &'a str) -> &'a std::path::Path {
    if directory.is_empty() {
        data_dir
    } else {
        std::path::Path::new(directory)
    }
}

#[tauri::command]
pub fn copy_library_entry(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    zh: bool,
) -> Result<(), String> {
    main_only(&window)?;
    let owner = window.hwnd().map_err(|_| "Window unavailable")?.0 as usize;
    let state = app.state::<AppState>();
    let directory = state.store.lock().map_err(|_| "Storage unavailable")?
        .library_directory().map_err(|_| "Settings unavailable")?;
    let parent = library_parent(&state.data_dir, &directory);
    let root = library::library_path(parent).map_err(|_| "library_unavailable")?;
    platform::write_handoff_text(owner, &library::lookup_instruction(&root, zh))
}

fn receipt_error(error: reservoir_core::Error) -> String {
    use reservoir_core::Error;
    match error {
        Error::InvalidReceipt => "invalid_receipt",
        Error::ReceiptBatchMismatch => "batch_mismatch",
        Error::StaleReceipt => "stale_preview",
        Error::InvalidBatch => "batch_unavailable",
        _ => "unavailable",
    }
    .into()
}
#[tauri::command]
pub async fn preview_batch_receipt(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    input: String,
) -> Result<reservoir_core::receipt::ReceiptPreview, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<AppState>()
            .store
            .lock()
            .map_err(|_| "unavailable".to_string())?
            .preview_receipt(&id, &input)
            .map_err(receipt_error)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub async fn apply_batch_receipt(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    input: String,
    token: String,
    confirm_batch: bool,
) -> Result<BatchDetail, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "unavailable".to_string())?;
        let detail = store
            .apply_receipt(&id, &input, &token, confirm_batch)
            .map_err(receipt_error)?;
        if store.verify_batch_outputs(&state.data_dir, &id).is_err() {
            tracing::warn!("output verification unavailable after receipt application");
        }
        drop(store);
        let _ = app.emit("items-changed", ());
        Ok(detail)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub async fn read_batch_receipt(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    location_id:Option<String>,
) -> Result<String, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| "unavailable".to_string())?;
        if let Some(location_id)=location_id {
            let source=store.receipt_sources(&state.data_dir).map_err(receipt_error)?.into_iter().find(|s|s.batch_id==id&&s.id()==location_id).ok_or("file_missing")?;
            return reservoir_core::receipt_files::read(&source,&mut (16*1024*1024)).map_err(|_|"invalid_receipt".to_string())?.map(|(text,_)|text).ok_or("unavailable".into());
        }
        let batch = store.batch(&id).map_err(receipt_error)?;
        if !["copied", "handed_off", "receipt_applied"].contains(&batch.state.as_str()) {
            return Err("batch_unavailable".into());
        }
        let dir = if let Some(path) = batch.export_dir {
            std::path::PathBuf::from(path)
        } else {
            store
                .batch_pack_directory(&state.data_dir, &id)
                .map_err(receipt_error)?
        };
        let parent = dir.canonicalize().map_err(|_| "file_missing")?;
        let candidate = parent.join("receipt.json");
        let path = candidate.canonicalize().map_err(|_| "file_missing")?;
        if path != candidate {
            return Err("invalid_receipt".into());
        }
        let bytes = reservoir_core::pack::read_bounded(&path, 2 * 1024 * 1024)
            .map_err(|_| "invalid_receipt")?;
        String::from_utf8(bytes).map_err(|_| "invalid_receipt".into())
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}

#[tauri::command]
pub fn confirm_batch_handoff(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<Batch, String> {
    main_only(&window)?;
    let state = app.state::<AppState>();
    let batch = state
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .confirm_handoff(&id)
        .map_err(|_| "Batch changed; refresh and retry")?;
    let _ = app.emit("items-changed", ());
    Ok(batch)
}
#[tauri::command]
pub async fn confirm_batch_handoffs(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    ids: Vec<String>,
) -> Result<Vec<Batch>, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let ids: Vec<_> = ids.iter().map(String::as_str).collect();
        let batches = app
            .state::<AppState>()
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .confirm_handoffs(&ids)
            .map_err(|_| "Batch changed; refresh and retry")?;
        let _ = app.emit("items-changed", ());
        Ok(batches)
    })
    .await
    .map_err(|_| "Batch confirmation unavailable".to_string())?
}

#[tauri::command]
pub fn undo_batch_handoff(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    token: String,
) -> Result<Batch, String> {
    main_only(&window)?;
    let state = app.state::<AppState>();
    let batch = state
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .undo_handoff(&id, &token)
        .map_err(|_| "Batch changed; refresh and retry")?;
    let _ = app.emit("items-changed", ());
    Ok(batch)
}

#[tauri::command]
pub async fn verify_batch_outputs(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<reservoir_core::verification::Verification, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "unavailable")?;
        store
            .verify_batch_outputs(&state.data_dir, &id)
            .map_err(receipt_error)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}

#[tauri::command]
pub async fn apply_manual_batch_result(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    input: String,
    token: String,
) -> Result<BatchDetail, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "unavailable")?;
        let detail = store
            .apply_manual_result(&id, &input, &token)
            .map_err(receipt_error)?;
        if store.verify_batch_outputs(&state.data_dir, &id).is_err() {
            tracing::warn!("output verification unavailable after manual result");
        }
        drop(store);
        let _ = app.emit("items-changed", ());
        Ok(detail)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}

fn cleanup_error(e: reservoir_core::Error) -> String {
    match e {
        reservoir_core::Error::CleanupBlocked(code) => code,
        reservoir_core::Error::StaleReceipt => "stale_preview".into(),
        _ => "unavailable".into(),
    }
}
#[tauri::command]
pub async fn get_batch_cleanup(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<reservoir_core::cleanup::CleanupState, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| "unavailable")?;
        store
            .cleanup_state(&state.data_dir, &id)
            .map_err(cleanup_error)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub async fn preview_batch_cleanup(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    selection: reservoir_core::cleanup::CleanupSelection,
) -> Result<reservoir_core::cleanup::CleanupPreview, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let store = state.store.lock().map_err(|_| "unavailable")?;
        store
            .preview_cleanup(&state.data_dir, &id, &selection)
            .map_err(cleanup_error)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub async fn apply_batch_cleanup(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    selection: reservoir_core::cleanup::CleanupSelection,
    token: String,
    confirm: bool,
) -> Result<reservoir_core::cleanup::CleanupOutcome, String> {
    main_only(&window)?;
    if !confirm {
        return Err("confirmation_required".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "unavailable")?;
        let out = store
            .apply_cleanup(&state.data_dir, &id, &selection, &token, |p| {
                crate::cleanup_recycle::recycle_envelope(&state.data_dir, p)
                    .map_err(|_| reservoir_core::Error::CleanupBlocked("recycle_failed".into()))
            })
            .map_err(cleanup_error)?;
        drop(store);
        let _ = app.emit("items-changed", ());
        Ok(out)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub async fn retry_batch_cleanup(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
) -> Result<reservoir_core::cleanup::CleanupState, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let mut store = state.store.lock().map_err(|_| "unavailable")?;
        store
            .finish_cleanup_jobs(&state.data_dir, Some(&id))
            .map_err(cleanup_error)?;
        let out = store
            .cleanup_state(&state.data_dir, &id)
            .map_err(cleanup_error)?;
        drop(store);
        let _ = app.emit("items-changed", ());
        Ok(out)
    })
    .await
    .map_err(|_| "unavailable".to_string())?
}
#[tauri::command]
pub fn copy_cleanup_report(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    report_id: String,
) -> Result<(), String> {
    main_only(&window)?;
    let state = app.state::<AppState>();
    let store = state.store.lock().map_err(|_| "unavailable")?;
    let report = store
        .cleanup_reports(&id)
        .map_err(cleanup_error)?
        .into_iter()
        .find(|r| r.id == report_id)
        .ok_or("unavailable")?;
    let owner = window.hwnd().map_err(|_| "unavailable")?.0 as usize;
    platform::write_handoff_text(owner, &report.content)?;
    let _ = store.note_report_copied(&id, &report_id);
    Ok(())
}

#[tauri::command]
pub async fn open_result_folder(app:tauri::AppHandle,window:tauri::WebviewWindow,id:String,reference:String,index:usize,input:Option<String>,token:Option<String>)->Result<(),String>{
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(move||{
        let state=app.state::<AppState>();
        let directory=state.store.lock().map_err(|_|"unavailable".to_string())?.result_folder(&id,&reference,index,input.as_deref(),token.as_deref()).map_err(receipt_error)?;
        platform::open_pack_folder(&directory)
    }).await.map_err(|_|"unavailable".to_string())?
}
