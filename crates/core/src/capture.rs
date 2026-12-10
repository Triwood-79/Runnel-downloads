//! Pure capture parsing and classification. No clipboard or network access.
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, PartialEq)]
pub struct HtmlFragment {
    pub fragment: String,
    pub source_url: Option<String>,
}
pub fn parse_cf_html(bytes: &[u8]) -> Option<HtmlFragment> {
    // An offset must come from the bounded ASCII header, never from the HTML body.
    let prefix = String::from_utf8_lossy(bytes.get(..bytes.len().min(4096))?);
    let start_html = prefix
        .lines()
        .take_while(|l| !l.starts_with('<'))
        .find_map(|l| l.strip_prefix("StartHTML:"))?
        .trim()
        .parse::<usize>()
        .ok()?;
    if start_html > 4096 {
        return None;
    }
    let header = std::str::from_utf8(bytes.get(..start_html)?).ok()?;
    let offset = |name: &str| {
        header
            .lines()
            .find_map(|l| l.strip_prefix(name))?
            .trim()
            .parse::<usize>()
            .ok()
    };
    let end_html = offset("EndHTML:")?;
    let start = offset("StartFragment:")?;
    let end = offset("EndFragment:")?;
    if start < start_html || start > end || end > end_html || end_html > bytes.len() {
        return None;
    }
    let fragment = std::str::from_utf8(bytes.get(start..end)?).ok()?.to_owned();
    let source_url = header
        .lines()
        .find_map(|l| l.strip_prefix("SourceURL:"))
        .map(str::trim)
        .filter(|s| s.starts_with("https://") || s.starts_with("http://"))
        .map(str::to_owned);
    Some(HtmlFragment {
        fragment,
        source_url,
    })
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Text,
    Image,
    File,
    Note,
}
pub fn classify(has_files: bool, has_image: bool, text: &str, has_html: bool) -> Option<Kind> {
    if has_files {
        Some(Kind::File)
    } else if has_image && text.trim().is_empty() {
        Some(Kind::Image)
    } else if !text.trim().is_empty() || has_html {
        Some(Kind::Text)
    } else {
        None
    }
}
// Only recognized browser processes may lose window-title decoration.
fn browser_name(app: &str) -> Option<&'static str> {
    match app
        .trim()
        .rsplit(['\\', '/'])
        .next()?
        .to_ascii_lowercase()
        .as_str()
    {
        "chrome.exe" => Some("Google Chrome"),
        "msedge.exe" => Some("Microsoft Edge"),
        "firefox.exe" => Some("Mozilla Firefox"),
        "brave.exe" => Some("Brave"),
        "vivaldi.exe" => Some("Vivaldi"),
        "opera.exe" => Some("Opera"),
        "arc.exe" => Some("Arc"),
        _ => None,
    }
}
fn is_tab_count(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c))
}
fn without_tab_count(value: &str) -> &str {
    for marker in [
        "以及另外",
        "以及其他",
        "與另外",
        "與其他",
        "和另外",
        "和其他",
        "及另外",
        "及其他",
    ] {
        if let Some(at) = value.rfind(marker) {
            let suffix = value[at + marker.len()..].trim();
            if [
                "个页面",
                "個頁面",
                "个标签页",
                "個分頁",
                "個索引標籤",
                "个分页",
            ]
            .iter()
            .any(|unit| suffix.strip_suffix(unit).is_some_and(is_tab_count))
            {
                return value[..at].trim_end();
            }
        }
    }
    let lower = value.to_ascii_lowercase();
    if let Some(at) = lower.rfind(" and") {
        let parts = lower[at + 4..].split_whitespace().collect::<Vec<_>>();
        if parts.len() == 3
            && is_tab_count(parts[0])
            && parts[1] == "more"
            && ["page", "pages", "tab", "tabs"].contains(&parts[2])
        {
            return value[..at].trim_end();
        }
    }
    value
}
pub fn clean_title(title: &str, app: &str) -> String {
    let Some(browser) = browser_name(app) else {
        return title.trim().into();
    };
    let mut value = title.replace('\u{200b}', "").trim().to_string();
    let mut removed_browser = false;
    // Bounded, idempotent stripping handles profile/browser/count suffix orderings.
    for _ in 0..8 {
        let previous = value.clone();
        for separator in [" - ", " — ", " – "] {
            if let Some(prefix) = value.strip_suffix(&format!("{separator}{browser}")) {
                value = prefix.trim_end().into();
                removed_browser = true;
                break;
            }
        }
        if browser == "Microsoft Edge" {
            for profile in [" - Personal", " - Work", " - 个人", " - 工作"] {
                if let Some(prefix) = value.strip_suffix(profile) {
                    let followed_browser = [" - ", " — ", " – "]
                        .iter()
                        .any(|sep| prefix.ends_with(&format!("{sep}{browser}")));
                    if removed_browser || followed_browser {
                        value = prefix.trim_end().into();
                        break;
                    }
                }
            }
        }
        value = without_tab_count(&value).trim().into();
        if value == previous {
            break;
        }
    }
    value
}
// Exact source-title rendering for already frozen v6 context files.
pub(crate) fn clean_title_before_source_audit(title: &str, app: &str) -> String {
    let normalized = title.replace('\u{200b}', "");
    let browser = match app.to_ascii_lowercase().as_str() {
        "chrome.exe" => "Google Chrome",
        "msedge.exe" => "Microsoft Edge",
        "firefox.exe" => "Mozilla Firefox",
        "brave.exe" => "Brave",
        "vivaldi.exe" => "Vivaldi",
        "opera.exe" => "Opera",
        "arc.exe" => "Arc",
        _ => return title.trim().into(),
    };
    let mut value = normalized.trim().to_string();
    for separator in [" - ", " — ", " – "] {
        if let Some(prefix) = value.strip_suffix(&format!("{separator}{browser}")) {
            value = prefix.into();
            break;
        }
    }
    // Edge adds known profile names. Do not strip arbitrary final title segments.
    if app.eq_ignore_ascii_case("msedge.exe") {
        for profile in [" - Personal", " - Work", " - 个人", " - 工作"] {
            if let Some(prefix) = value.strip_suffix(profile) {
                value = prefix.into();
                break;
            }
        }
    }
    if let Some(at) = value.rfind(" and ") {
        let suffix = &value[at + 5..];
        if suffix
            .strip_suffix(" more pages")
            .is_some_and(|s| s.parse::<u32>().is_ok())
        {
            value.truncate(at);
        }
    }
    // Localized Chromium window decoration, not additional captured pages.
    for marker in ["和另外", "和其他", "及另外", "及其他"] {
        if let Some(at) = value.rfind(marker) {
            if value[at + marker.len()..]
                .trim()
                .strip_suffix("个页面")
                .is_some_and(|n| {
                    !n.trim().is_empty() && n.trim().bytes().all(|b| b.is_ascii_digit())
                })
            {
                value.truncate(at);
                break;
            }
        }
    }
    value.trim().into()
}

pub fn excluded_process(process: &str, exclusions: &[String]) -> bool {
    exclusions.iter().any(|p| p.eq_ignore_ascii_case(process))
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}
pub fn parse_hotkey(value: &str) -> Option<Hotkey> {
    let parts: Vec<_> = value.split('+').map(str::trim).collect();
    let (last, modifiers) = parts.split_last()?;
    let mut flags = 0u32;
    for modifier in modifiers {
        let flag = match modifier.to_ascii_lowercase().as_str() {
            "alt" => 1,
            "ctrl" | "control" => 2,
            "shift" => 4,
            _ => return None,
        };
        if flags & flag != 0 {
            return None;
        }
        flags |= flag;
    }
    let key = last.to_ascii_uppercase();
    if flags == 0 {
        return None;
    }
    let key = match key.as_str() {
        "~" | "`" | "BACKQUOTE" => 0xc0, // Windows VK_OEM_3; Shift must be explicit.
        _ if key.len() == 1 && key.as_bytes()[0].is_ascii_alphanumeric() => {
            u32::from(key.as_bytes()[0])
        }
        _ => return None,
    };
    Some(Hotkey {
        modifiers: flags,
        key,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn html(body: &str, source: &str) -> Vec<u8> {
        let template = format!(
            "Version:1.0\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\nSourceURL:{source}\r\n"
        );
        let start = template.len();
        let mut head = template
            .replace("StartHTML:0000000000", &format!("StartHTML:{start:010}"))
            .replace(
                "EndHTML:0000000000",
                &format!("EndHTML:{:010}", start + body.len()),
            )
            .replace(
                "StartFragment:0000000000",
                &format!("StartFragment:{start:010}"),
            )
            .replace(
                "EndFragment:0000000000",
                &format!("EndFragment:{:010}", start + body.len()),
            );
        head.push_str(body);
        head.into_bytes()
    }
    #[test]
    fn offsets_are_utf8_bytes_and_body_cannot_spoof_source() {
        let input = html(
            "<p>中文 café</p>\nSourceURL:https://spoof.invalid",
            "https://fixture.invalid",
        );
        let parsed = parse_cf_html(&input).unwrap();
        assert!(parsed.fragment.starts_with("<p>中文"));
        assert_eq!(
            parsed.source_url.as_deref(),
            Some("https://fixture.invalid")
        );
        assert!(parse_cf_html(b"StartHTML:9999999999\n<p>bad</p>").is_none());
        let broken = String::from_utf8(input)
            .unwrap()
            .replace("StartFragment:", "StartFragment:-");
        assert!(parse_cf_html(broken.as_bytes()).is_none());
    }
    #[test]
    fn classification_precedence_preserves_text_with_images() {
        assert_eq!(classify(true, true, "caption", true), Some(Kind::File));
        assert_eq!(classify(false, true, " \n", true), Some(Kind::Image));
        assert_eq!(
            classify(false, true, "selected caption", true),
            Some(Kind::Text)
        );
        assert_eq!(classify(false, false, "", false), None);
    }
    #[test]
    fn browser_suffix_variants_and_unicode() {
        // Generated variants, NOT thirty observed compatibility samples.
        for (app, suffix) in [
            ("chrome.exe", "Google Chrome"),
            ("msedge.exe", "Microsoft\u{200b} Edge"),
            ("firefox.exe", "Mozilla Firefox"),
            ("brave.exe", "Brave"),
            ("vivaldi.exe", "Vivaldi"),
            ("opera.exe", "Opera"),
        ] {
            for title in [
                "中文 café",
                "Example - part two",
                "2026 guide",
                "A | B",
                "One and two",
            ] {
                assert_eq!(clean_title(&format!("{title} - {suffix}"), app), title);
            }
        }
        assert_eq!(
            clean_title("Page - Personal - Microsoft Edge", "msedge.exe"),
            "Page"
        );
        assert_eq!(
            clean_title("Page and 3 more pages - Google Chrome", "chrome.exe"),
            "Page"
        );
        assert_eq!(
            clean_title("not a browser - Google Chrome", "notes.exe"),
            "not a browser - Google Chrome"
        );
    }
    #[test]
    fn localized_page_counts_do_not_become_source_titles() {
        for title in [
            "页面标题 和另外 2 个页面",
            "页面标题和另外21个页面",
            "页面标题 和其他 3 个页面",
            "页面标题 及其他 1 个页面",
        ] {
            assert_eq!(
                clean_title(&format!("{title} - Microsoft Edge"), "msedge.exe"),
                "页面标题"
            );
        }
        for title in [
            "页面标题 和另外几个页面",
            "页面标题 和另外 2 个页面的说明",
            "页面标题 和另外 2 个页面",
        ] {
            assert_eq!(clean_title(title, "notes.exe"), title);
        }
        assert_eq!(
            clean_title(
                "页面标题 和另外 2 个页面的说明 - Microsoft Edge",
                "msedge.exe"
            ),
            "页面标题 和另外 2 个页面的说明"
        );
    }
    #[test]
    fn shared_browser_title_cases_are_idempotent_and_preserve_real_title_text() {
        let cases: serde_json::Value =
            serde_json::from_str(include_str!("../tests/fixtures/browser-title-cases.json"))
                .unwrap();
        for case in cases.as_array().unwrap() {
            let title = case["title"].as_str().unwrap();
            let app = case["app"].as_str().unwrap();
            let expected = case["expected"].as_str().unwrap();
            let cleaned = clean_title(title, app);
            assert_eq!(cleaned, expected, "{app}: {title}");
            assert_eq!(clean_title(&cleaned, app), cleaned);
        }
    }

    #[test]
    fn hotkeys_and_exclusions_are_unambiguous() {
        assert_eq!(
            parse_hotkey("Alt+Shift+C").unwrap(),
            Hotkey {
                modifiers: 5,
                key: 67
            }
        );
        assert_eq!(
            parse_hotkey("Ctrl+~"),
            Some(Hotkey {
                modifiers: 2,
                key: 0xc0
            })
        );
        assert_eq!(parse_hotkey("Ctrl+~"), parse_hotkey("control+`"));
        assert_eq!(parse_hotkey("Ctrl+Backquote"), parse_hotkey("Ctrl+~"));
        assert_ne!(parse_hotkey("Ctrl+Shift+~"), parse_hotkey("Ctrl+~"));
        for invalid in ["C", "Alt+Alt+C", "Alt+Shift+CC", "Win+N", "Ctrl++"] {
            assert!(parse_hotkey(invalid).is_none());
        }
        assert!(excluded_process("BITWARDEN.EXE", &["Bitwarden.exe".into()]));
    }
}

pub fn pdf_filename(title: &str) -> Option<String> {
    let end = title.to_ascii_lowercase().rfind(".pdf")? + 4;
    let name = title.get(..end)?.trim().trim_start_matches('*').trim();
    (!name.is_empty() && name.chars().count() <= 1000).then(|| name.to_owned())
}
