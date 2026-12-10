//! Disposable M0 experiment; not production capture code.

#[derive(Debug, PartialEq)]
pub struct Fragment<'a> {
    pub html: &'a str,
    pub source_url: Option<&'a str>,
}

/// CF_HTML positions count UTF-8 bytes, not characters. SourceURL belongs to
/// the header only; accepting a similarly named line in HTML is unsafe.
pub fn parse_cf_html(bytes: &[u8]) -> Result<Fragment<'_>, &'static str> {
    fn offset(bytes: &[u8], label: &str) -> Result<usize, &'static str> {
        // Fields occur in the small protocol header. Never search the body.
        let preamble = std::str::from_utf8(&bytes[..bytes.len().min(105)])
            .map_err(|_| "invalid header")?;
        let value = preamble.lines().find_map(|line| line.strip_prefix(label))
            .ok_or("missing offset")?;
        value.trim().parse().map_err(|_| "invalid offset")
    }
    let start_html = offset(bytes, "StartHTML:")?;
    let end_html = offset(bytes, "EndHTML:")?;
    let start_fragment = offset(bytes, "StartFragment:")?;
    let end_fragment = offset(bytes, "EndFragment:")?;
    if !(start_html <= start_fragment && start_fragment <= end_fragment
        && end_fragment <= end_html && end_html <= bytes.len()) {
        return Err("invalid bounds");
    }
    let header = std::str::from_utf8(&bytes[..start_html]).map_err(|_| "invalid header")?;
    let html = std::str::from_utf8(&bytes[start_fragment..end_fragment])
        .map_err(|_| "fragment splits UTF-8")?;
    let source_url = header.lines().find_map(|line| line.strip_prefix("SourceURL:"));
    Ok(Fragment { html, source_url: source_url.filter(|s| !s.is_empty()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cf_html(fragment: &str, source: Option<&str>) -> Vec<u8> {
        let source = source.map(|s| format!("SourceURL:{s}\r\n")).unwrap_or_default();
        let prefix = "<html><body><!--StartFragment-->";
        let suffix = "<!--EndFragment--></body></html>";
        let blank = format!("Version:1.0\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{source}", 0, 0, 0, 0);
        let start = blank.len();
        let begin = start + prefix.len();
        let end = begin + fragment.len();
        let header = format!("Version:1.0\r\nStartHTML:{start:010}\r\nEndHTML:{:010}\r\nStartFragment:{begin:010}\r\nEndFragment:{end:010}\r\n{source}", end + suffix.len());
        format!("{header}{prefix}{fragment}{suffix}").into_bytes()
    }

    #[test]
    fn multibyte_offsets_and_source_survive() {
        let data = cf_html("<p>中文摘录 — café</p>", Some("https://example.invalid/article"));
        let parsed = parse_cf_html(&data).unwrap();
        assert_eq!(parsed.html, "<p>中文摘录 — café</p>");
        assert_eq!(parsed.source_url, Some("https://example.invalid/article"));
    }

    #[test]
    fn body_cannot_forge_source() {
        let data = cf_html("<p>Excerpt</p>\r\nSourceURL:https://fake.invalid/", None);
        assert_eq!(parse_cf_html(&data).unwrap().source_url, None);
    }

    #[test]
    fn truncated_data_is_rejected() {
        let mut data = cf_html("<p>Hello</p>", None);
        data.truncate(data.len() - 10);
        assert!(parse_cf_html(&data).is_err());
    }

    #[test]
    fn negative_offsets_are_rejected() {
        let data = cf_html("<p>Hello</p>", None);
        let broken = String::from_utf8(data).unwrap().replacen("StartFragment:", "StartFragment:-", 1);
        assert!(parse_cf_html(broken.as_bytes()).is_err());
    }

    #[test]
    fn reversed_fragment_bounds_are_rejected() {
        let data = cf_html("<p>Hello</p>", None);
        let broken = String::from_utf8(data).unwrap();
        let key = "EndFragment:";
        let index = broken.find(key).unwrap() + key.len();
        let mut bytes = broken.into_bytes();
        bytes[index..index + 10].copy_from_slice(b"0000000001");
        assert!(parse_cf_html(&bytes).is_err());
    }

    #[test]
    fn plain_unicode_without_header_is_rejected_without_panicking() {
        assert!(parse_cf_html("中".repeat(40).as_bytes()).is_err());
    }

    #[test]
    fn gfm_table_conversion() {
        let md = htmd::convert(include_str!("../fixtures/table.html")).unwrap();
        let rows: Vec<Vec<&str>> = md.lines().filter(|line| line.starts_with('|'))
            .map(|line| line.trim_matches('|').split('|').map(str::trim).collect()).collect();
        assert!(rows.contains(&vec!["Feature", "Status"]), "{md}");
        assert!(rows.contains(&vec!["Clipboard", "Ready"]), "{md}");
        assert!(rows.contains(&vec!["截图", "Pending"]), "{md}");
        assert!(md.lines().any(|line| line.contains("---") && line.contains('|')), "{md}");
    }

    #[test]
    fn list_link_and_image_are_preserved() {
        let md = htmd::convert(include_str!("../fixtures/list.html")).unwrap();
        assert!(md.contains("[Source](https://example.invalid/source)"), "{md}");
        assert!(md.contains("![Diagram](https://example.invalid/diagram.png)"), "{md}");
        assert!(md.lines().any(|line| line.contains("First item") && (line.starts_with('-') || line.starts_with('*'))), "{md}");
    }

    #[test]
    fn mixed_unicode_and_code_survive() {
        let md = htmd::convert(include_str!("../fixtures/mixed.html")).unwrap();
        assert!(md.contains("中文备注"), "{md}");
        assert!(md.contains("`capture()`"), "{md}");
        assert!(md.contains("**Keep original**"), "{md}");
    }
}
