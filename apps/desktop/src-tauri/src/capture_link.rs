//! Open only a stored capture's web URL, after an explicit main-window click.
use crate::{AppState, platform};
use tauri::Manager;

fn web_url(value: &str) -> Result<tauri::Url, String> {
    if value.len() > 16384 || value.chars().any(char::is_control) {
        return Err("Unsupported source URL".into());
    }
    let url = tauri::Url::parse(value).map_err(|_| "Unsupported source URL")?;
    if !["http", "https"].contains(&url.scheme())
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Unsupported source URL".into());
    }
    Ok(url)
}

#[tauri::command]
pub fn open_capture_link(
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
    id: String,
    original_image: bool,
) -> Result<(), String> {
    if window.label() != "main" {
        return Err("Main window only".into());
    }
    let item = app
        .state::<AppState>()
        .store
        .lock()
        .map_err(|_| "Storage unavailable")?
        .item(&id)
        .map_err(|_| "Source unavailable")?
        .ok_or("Source unavailable")?;
    let value = if original_image {
        item.image_source_url.ok_or("Source unavailable")?
    } else {
        item.source.url
    };
    let url = web_url(&value)?;
    platform::open_browser(&url)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn web_urls_preserve_query_fragment_and_unicode_path() {
        let url = web_url("https://example.test/中文?a=1&b=two%20words#part").unwrap();
        assert_eq!(url.scheme(), "https");
        assert_eq!(url.host_str(), Some("example.test"));
        assert_eq!(url.query(), Some("a=1&b=two%20words"));
        assert_eq!(url.fragment(), Some("part"));
        assert!(url.path().contains("%E4%B8%AD"));
        assert!(web_url("http://127.0.0.1:8080/page").is_ok());
    }
    #[test]
    fn non_web_schemes_relative_urls_and_credentials_are_rejected() {
        for value in [
            "javascript:alert(1)",
            "file:///C:/test.txt",
            "data:text/html,test",
            "ms-settings:privacy",
            "//example.test",
            "/relative",
            "https://",
            "https://user:password@example.test/",
        ] {
            assert!(web_url(value).is_err(), "unexpected accepted fixture");
        }
    }
    #[test]
    fn control_characters_and_oversized_addresses_are_rejected() {
        for value in [
            "https://example.test/\0suffix",
            "https://example.test/\npath",
            "https://example.test/\tpath",
        ] {
            assert!(web_url(value).is_err());
        }
        assert!(web_url(&format!("https://example.test/{}", "a".repeat(16384))).is_err());
    }
}
