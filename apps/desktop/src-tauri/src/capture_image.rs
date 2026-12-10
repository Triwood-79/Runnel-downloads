//! Local saved-image previews; callers supply an item ID, never a filesystem path.
use crate::AppState;
use std::{
    io::{Cursor, Read},
    path::Path,
};
use tauri::Manager;

#[tauri::command]
pub async fn read_capture_image(
    app: tauri::AppHandle,
    id: String,
    expanded: bool,
) -> Result<String, String> {
    let (root, stored) = {
        let state = app.state::<AppState>();
        let item = state
            .store
            .lock()
            .map_err(|_| "Storage unavailable")?
            .item(&id)
            .map_err(|_| "Image unavailable")?
            .ok_or("Image unavailable")?;
        (state.data_dir.clone(), item.image_path)
    };
    tauri::async_runtime::spawn_blocking(move || preview(&root, &id, stored.as_deref(), expanded))
        .await
        .map_err(|_| "Image unavailable".to_string())?
}
fn preview(root: &Path, id: &str, stored: Option<&str>, expanded: bool) -> Result<String, String> {
    use base64::Engine;
    if id.len() != 26 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("Image unavailable".into());
    }
    let expected = format!("assets/{id}.png");
    if stored != Some(expected.as_str()) {
        return Err("Image unavailable".into());
    }
    let root = root.canonicalize().map_err(|_| "Storage unavailable")?;
    // Windows AppData virtualization can redirect a regular file to package storage
    // while its parent directory still canonicalizes to the original location.
    // Open only this fixed asset name and reject links at both controlled components.
    let assets = root.join("assets");
    let directory = std::fs::symlink_metadata(&assets).map_err(|_| "Image unavailable")?;
    if !directory.is_dir() || redirected(&directory) {
        return Err("Unexpected asset path".into());
    }
    #[cfg(windows)]
    let _directory_guard = {
        use std::os::windows::fs::OpenOptionsExt;
        // Pin the checked directory while resolving its fixed child filename.
        let guard = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0x1) // FILE_SHARE_READ; prevent replacement during this read
            .custom_flags(0x0220_0000) // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
            .open(&assets)
            .map_err(|_| "Image unavailable")?;
        let opened = guard.metadata().map_err(|_| "Image unavailable")?;
        if !opened.is_dir() || redirected(&opened) {
            return Err("Unexpected asset path".into());
        }
        guard
    };
    let file = assets.join(format!("{id}.png"));
    let metadata = std::fs::symlink_metadata(&file).map_err(|_| "Image unavailable")?;
    if !metadata.is_file() || redirected(&metadata) {
        return Err("Unexpected asset path".into());
    }
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // Do not follow a file reparse point introduced after the metadata check.
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    const MAX_BYTES: u64 = 64 * 1024 * 1024;
    let handle = options.open(file).map_err(|_| "Image unavailable")?;
    let opened = handle.metadata().map_err(|_| "Image unavailable")?;
    if !opened.is_file() || redirected(&opened) {
        return Err("Unexpected asset path".into());
    }
    if handle.metadata().map_err(|_| "Image unavailable")?.len() > MAX_BYTES {
        return Err("Image unavailable".into());
    }
    let mut bytes = Vec::new();
    handle
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Image unavailable")?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("Image unavailable".into());
    }
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(16000);
    limits.max_image_height = Some(16000);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().map_err(|_| "Image unavailable")?;
    let (width, height) = if expanded { (2000, 1400) } else { (640, 400) };
    let image = if image.width() > width || image.height() > height {
        image.thumbnail(width, height)
    } else {
        image
    };
    let mut out = Cursor::new(Vec::new());
    image
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|_| "Image unavailable")?;
    Ok(format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    ))
}

fn redirected(metadata: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    fn fixture() -> tempfile::TempDir {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir(root.path().join("assets")).unwrap();
        let image = image::RgbaImage::from_pixel(1200, 800, image::Rgba([34, 93, 77, 255]));
        image
            .save(root.path().join(format!("assets/{ID}.png")))
            .unwrap();
        root
    }

    #[test]
    fn regular_owned_png_previews_keep_pixels_and_bounded_dimensions() {
        use base64::Engine;
        let root = fixture();
        for expanded in [false, true] {
            let url =
                preview(root.path(), ID, Some(&format!("assets/{ID}.png")), expanded).unwrap();
            let data = base64::engine::general_purpose::STANDARD
                .decode(url.strip_prefix("data:image/png;base64,").unwrap())
                .unwrap();
            let image = image::load_from_memory(&data).unwrap().to_rgba8();
            assert_eq!(
                image.dimensions(),
                if expanded { (1200, 800) } else { (600, 400) }
            );
            assert_eq!(*image.get_pixel(0, 0), image::Rgba([34, 93, 77, 255]));
        }
    }

    #[test]
    fn invalid_ids_paths_missing_and_corrupt_assets_are_rejected() {
        let root = fixture();
        let stored = format!("assets/{ID}.png");
        assert!(preview(root.path(), "../../outside", Some(&stored), false).is_err());
        for invalid in [None, Some("../outside.png"), Some("assets/other.png")] {
            assert!(preview(root.path(), ID, invalid, false).is_err());
        }
        std::fs::write(root.path().join(&stored), b"invalid PNG").unwrap();
        assert!(preview(root.path(), ID, Some(&stored), false).is_err());
        std::fs::remove_file(root.path().join(&stored)).unwrap();
        assert!(preview(root.path(), ID, Some(&stored), false).is_err());
    }

    #[cfg(windows)]
    #[test]
    fn junction_asset_directory_cannot_expose_another_directory() {
        let outside = fixture();
        let root = tempfile::tempdir().unwrap();
        let result = std::process::Command::new("cmd")
            .args(["/C", "mklink", "/J"])
            .arg(root.path().join("assets"))
            .arg(outside.path().join("assets"))
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "Owned junction fixture must be created"
        );
        assert!(preview(root.path(), ID, Some(&format!("assets/{ID}.png")), false).is_err());
        assert!(outside.path().join(format!("assets/{ID}.png")).is_file());
    }
}
