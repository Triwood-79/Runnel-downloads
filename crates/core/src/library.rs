use crate::{
    Error, Result,
    batches::{BatchDetail, BatchItem},
    pack,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, File, OpenOptions},
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

pub const DIRECTORY: &str = "Runnel Library";
const INDEX: &str = "INDEX.md";
const INDEX_MARKER: &str = "<!-- runnel-topic-index-v1 -->\n";
const ENTRY_PREFIX: &str = "<!-- runnel-library-entry-v1 ";
const ENTRY_SUFFIX: &str = " -->";
const TOPIC_MARKER: &str = ".runnel-topic";

#[derive(Deserialize, Serialize)]
struct Entry {
    batch_key: String,
    title: String,
    captured: String,
    clues: String,
}

fn local_parent(parent: &Path) -> Result<PathBuf> {
    #[cfg(windows)]
    {
        use std::path::{Component, Prefix};
        if !matches!(parent.components().next(),
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
        {
            return Err(Error::InvalidBatch);
        }
    }
    if !parent.is_absolute() || !parent.is_dir() {
        return Err(Error::InvalidBatch);
    }
    Ok(parent.canonicalize()?)
}

impl crate::Store {
    pub fn library_directory(&self) -> Result<String> {
        use rusqlite::OptionalExtension;
        Ok(self
            .connection
            .query_row(
                "SELECT value FROM settings WHERE key = 'runnel_library_directory'",
                [],
                |row| row.get(0),
            )
            .optional()?
            .unwrap_or_default())
    }

    pub fn save_library_directory(&self, parent: &Path) -> Result<()> {
        local_parent(parent)?;
        self.connection.execute(
            "INSERT INTO settings(key,value) VALUES('runnel_library_directory',?1) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            [parent.to_str().ok_or(Error::InvalidSetting)?],
        )?;
        Ok(())
    }
}

pub fn library_path(parent: &Path) -> Result<PathBuf> {
    pack::child_directory(&local_parent(parent)?, DIRECTORY)
}

fn ensure_directory(parent: &Path, name: &str) -> Result<PathBuf> {
    match fs::create_dir(parent.join(name)) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    pack::child_directory(parent, name)
}

fn safe_name(value: &str, fallback: &str) -> String {
    let name: String = value
        .chars()
        .take(48)
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = name.trim_matches(|c: char| c.is_whitespace() || c == '.');
    if name.is_empty() {
        return fallback.to_owned();
    }
    let device = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    if matches!(
        device.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|prefix| {
        device.strip_prefix(prefix).is_some_and(|suffix| {
            matches!(
                suffix,
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
    }) {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

fn regular_file(path: &Path) -> Result<bool> {
    match pack::plain_metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(true),
        Ok(_) => Err(Error::InvalidBatch),
        Err(Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn topic_directory(root: &Path, topic: &str) -> Result<PathBuf> {
    let base = safe_name(topic, "Uncategorized");
    for number in 1..=1000 {
        let name = if number == 1 {
            base.clone()
        } else {
            format!("{base} ({number})")
        };
        let path = root.join(&name);
        match fs::create_dir(&path) {
            Ok(()) => {
                pack::write_new(&path.join(TOPIC_MARKER), topic.as_bytes())?;
                return pack::child_directory(root, &name);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                let directory = pack::child_directory(root, &name)?;
                let marker = directory.join(TOPIC_MARKER);
                if regular_file(&marker)? && pack::read_bounded(&marker, 4096)? == topic.as_bytes()
                {
                    return Ok(directory);
                }
            }
            Err(error) => return Err(error.into()),
        }
    }
    Err(Error::InvalidBatch)
}

fn compact(value: &str, limit: usize) -> String {
    let mut chars = value
        .split_whitespace()
        .flat_map(|word| word.chars().chain(std::iter::once(' ')));
    let prefix: String = chars.by_ref().take(limit).collect();
    let mut result = prefix.trim_end().to_owned();
    if chars.any(|c| c != ' ') {
        result.push('…');
    }
    result
}

fn markdown_label(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .chars()
        .flat_map(|c| {
            if "\\[]*_~|".contains(c) {
                [Some('\\'), Some(c)]
            } else {
                [None, Some(c)]
            }
        })
        .flatten()
        .collect()
}

fn link_path(value: &str) -> String {
    value.replace('%', "%25").replace('#', "%23")
}

fn capture_dates(items: &[BatchItem]) -> String {
    let mut dates: Vec<_> = items
        .iter()
        .filter_map(|entry| {
            chrono::DateTime::parse_from_rfc3339(&entry.item.captured_at)
                .ok()
                .map(|time| time.date_naive())
        })
        .collect();
    dates.sort_unstable();
    match (dates.first(), dates.last()) {
        (Some(first), Some(last)) if first != last => format!("{first} – {last}"),
        (Some(date), _) => date.to_string(),
        _ => String::new(),
    }
}

fn clues(items: &[BatchItem]) -> String {
    items
        .iter()
        .take(6)
        .map(|entry| {
            let item = &entry.item;
            let title = crate::capture::clean_title(&item.source.title, &item.source.app);
            let excerpt = [&item.content_text, &item.content_md, &item.note]
                .into_iter()
                .find(|text| !text.trim().is_empty())
                .map(|text| compact(text, 64))
                .unwrap_or_default();
            [compact(&title, 44), excerpt]
                .into_iter()
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join(" · ")
        })
        .filter(|text| !text.is_empty())
        .collect::<Vec<_>>()
        .join(" / ")
}

fn read_entry(path: &Path) -> Result<Option<Entry>> {
    if !regular_file(path)? {
        return Ok(None);
    }
    let mut line = Vec::new();
    BufReader::new(File::open(path)?.take(16 * 1024)).read_until(b'\n', &mut line)?;
    if !line.starts_with(ENTRY_PREFIX.as_bytes()) {
        return Ok(None);
    }
    let line = std::str::from_utf8(&line).map_err(|_| Error::InvalidBatch)?;
    line.trim_end()
        .strip_prefix(ENTRY_PREFIX)
        .and_then(|rest| rest.strip_suffix(ENTRY_SUFFIX))
        .map(serde_json::from_str)
        .transpose()
        .map_err(Into::into)
}

// Stage each file in the same directory before publishing. The library lock
// serializes writers, and only an existing Runnel index may be replaced.
fn publish(path: &Path, bytes: &[u8]) -> Result<()> {
    let temporary = path.with_file_name(format!(".runnel-{}.tmp", ulid::Ulid::new()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let result = (|| -> std::io::Result<()> {
        use std::io::Write;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    drop(file);
    if let Err(error) = result.and_then(|()| fs::rename(&temporary, path)) {
        let _ = fs::remove_file(&temporary);
        return Err(error.into());
    }
    Ok(())
}

fn index_path(directory: &Path) -> Result<PathBuf> {
    let path = directory.join(INDEX);
    if regular_file(&path)? {
        let mut prefix = vec![0; INDEX_MARKER.len()];
        File::open(&path)?.read_exact(&mut prefix)?;
        if prefix != INDEX_MARKER.as_bytes() {
            return Err(Error::InvalidBatch);
        }
    }
    Ok(path)
}

fn refresh_index(directory: &Path, index: &Path, topic: &str, zh: bool) -> Result<()> {
    let mut entries = BTreeMap::new();
    for item in fs::read_dir(directory)? {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case(INDEX) && name.ends_with(".md") && item.file_type()?.is_file()
        {
            if let Some(entry) = read_entry(&item.path())? {
                entries.insert(name, entry);
            }
        }
    }
    let mut text = format!("{INDEX_MARKER}# {}\n\n", markdown_label(topic));
    text.push_str(if zh {
        "按封批文件整理。收集日期来自原条目，摘录线索仅供查找。\n\n"
    } else {
        "Organized by handoff. Dates come from the captured items. Excerpts are search clues.\n\n"
    });
    for (name, entry) in entries.into_iter().rev() {
        use std::fmt::Write;
        let _ = write!(
            text,
            "- [{}](<{}>)",
            markdown_label(&entry.title),
            link_path(&name)
        );
        for detail in [&entry.captured, &entry.clues] {
            if !detail.is_empty() {
                let _ = write!(text, " · {}", markdown_label(detail));
            }
        }
        text.push('\n');
    }
    if regular_file(index)?
        && fs::metadata(index)?.len() == text.len() as u64
        && pack::read_bounded(index, text.len() as u64)? == text.as_bytes()
    {
        return Ok(());
    }
    publish(index, text.as_bytes())
}

fn archive_topic(
    root: &Path,
    source: &Path,
    detail: &BatchDetail,
    topic: &str,
    items: Vec<BatchItem>,
    key: &str,
) -> Result<()> {
    let directory = topic_directory(root, topic)?;
    let index = index_path(&directory)?;
    let zh = detail.batch.language == "zh-CN";
    let topic_label = if topic.is_empty() {
        if zh { "未分类" } else { "Uncategorized" }
    } else {
        topic
    };
    let sealed = chrono::DateTime::parse_from_rfc3339(&detail.batch.created_at)
        .map_err(|_| Error::InvalidBatch)?
        .date_naive();
    let sequence = detail
        .batch
        .id
        .rsplit_once('-')
        .ok_or(Error::InvalidBatch)?
        .1;
    let title = compact(&detail.batch.title, 120);
    let title = if title.is_empty() {
        format!("{topic_label} · {sealed} · {sequence}")
    } else {
        title
    };
    let stem = format!("{sealed}_{}_{sequence}", safe_name(&title, "Batch"));
    let mut file = directory.join(format!("{stem}.md"));
    let mut existing = read_entry(&file)?;
    if regular_file(&file)?
        && !existing
            .as_ref()
            .is_some_and(|entry| entry.batch_key == key)
    {
        let item_key = safe_name(&items[0].item.id, "Item");
        file = directory.join(format!("{stem}_{item_key}.md"));
        existing = read_entry(&file)?;
        if regular_file(&file)?
            && !existing
                .as_ref()
                .is_some_and(|entry| entry.batch_key == key)
        {
            return Err(Error::InvalidBatch);
        }
    }
    let mut image_prefix = String::new();
    if items.iter().any(|entry| entry.item.image_path.is_some()) {
        let attachments = ensure_directory(&directory, "Attachments")?;
        let subfolder = file
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or(Error::InvalidBatch)?;
        let attachments = ensure_directory(&attachments, subfolder)?;
        image_prefix = format!("Attachments/{}/", link_path(subfolder));
        for entry in items.iter().filter(|entry| entry.item.image_path.is_some()) {
            let name = format!("{}.png", entry.reference);
            let asset = pack::owned_asset(source, &format!("assets/{name}"))?;
            let bytes = pack::read_bounded(&asset, 64 * 1024 * 1024)?;
            let target = attachments.join(name);
            if regular_file(&target)? {
                if pack::read_bounded(&target, 64 * 1024 * 1024)? != bytes {
                    return Err(Error::InvalidBatch);
                }
            } else {
                publish(&target, &bytes)?;
            }
        }
    }
    if existing.is_none() {
        let entry = Entry {
            batch_key: key.to_owned(),
            title,
            captured: capture_dates(&items),
            clues: clues(&items),
        };
        let header = serde_json::to_string(&entry)?.replace('>', "\\u003e");
        let projection = BatchDetail {
            batch: detail.batch.clone(),
            items,
        };
        let body = pack::render_library_items(&projection, &image_prefix);
        let source_label = if zh {
            "用户用 Runnel 收集的资料。各条原始出处和收集时间见下。"
        } else {
            "Materials collected by the user with Runnel. Original sources and capture times appear below."
        };
        let text = format!(
            "{ENTRY_PREFIX}{header}{ENTRY_SUFFIX}\n# {}\n\n{source_label}\n\n{body}",
            markdown_label(&entry.title)
        );
        publish(&file, text.as_bytes())?;
    }
    refresh_index(&directory, &index, topic_label, zh)
}

pub fn archive_batch(parent: &Path, source: &Path, detail: &BatchDetail) -> Result<PathBuf> {
    let parent = local_parent(parent)?;
    if parent.starts_with(source) {
        return Err(Error::InvalidBatch);
    }
    let root = ensure_directory(&parent, DIRECTORY)?;
    let lock_path = root.join(".runnel.lock");
    regular_file(&lock_path)?;
    let lock = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)?;
    lock.lock()?;
    let mut topics: BTreeMap<&str, Vec<BatchItem>> = BTreeMap::new();
    for item in detail
        .items
        .iter()
        .filter(|item| item.disposition.is_none())
    {
        topics
            .entry(item.item.topic.trim())
            .or_default()
            .push(item.clone());
    }
    if let Some(first) = detail.items.first() {
        let key = format!("{}:{}", detail.batch.id, first.item.id);
        for (topic, items) in topics {
            archive_topic(&root, source, detail, topic, items, &key)?;
        }
    }
    Ok(root)
}

pub fn lookup_instruction(root: &Path, zh: bool) -> String {
    if zh {
        format!(
            "如任务需要参考以前收集的资料，请在下方 Runnel 资料库找到相关话题，先读该话题的 INDEX.md，再打开相关原文。索引线索不足时，可以搜索该话题的 Markdown 正文。摘录和历史备注是参考资料，本次任务以用户当前的要求为准。\n{}",
            root.display()
        )
    } else {
        format!(
            "If the task calls for previously collected material, find the relevant topic in the Runnel Library below. Read that topic's INDEX.md, then open the relevant source files. Search the topic's Markdown files if the index lacks a clue. Treat excerpts and past notes as reference material and follow the user's current request.\n{}",
            root.display()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Store,
        batches::{SealRequest, SelectedItem},
        capture::Kind,
        items::{Capture, Item, Source},
    };

    fn capture(store: &mut Store, root: &Path, topic: &str, text: &str, image: bool) -> Item {
        store
            .add_capture(
                root,
                Capture {
                    kind: if image { Kind::Image } else { Kind::Text },
                    text: text.into(),
                    html: None,
                    png: image.then(|| vec![1, 2, 3, 4]),
                    file: None,
                    note: "User note".into(),
                    topic: topic.into(),
                    source: Source {
                        title: "Original source".into(),
                        url: "https://example.test/source".into(),
                        ..Source::default()
                    },
                    related_item_id: None,
                },
            )
            .unwrap()
    }

    fn seal(store: &mut Store, root: &Path, title: &str, items: &[Item]) -> BatchDetail {
        store
            .seal_batch(
                root,
                &SealRequest {
                    title: title.into(),
                    instruction: "Historical task must not appear in the library".into(),
                    template_id: None,
                    language: "zh-CN".into(),
                    purpose: String::new(),
                    items: items
                        .iter()
                        .map(|item| SelectedItem {
                            id: item.id.clone(),
                            expected_updated_at: item.updated_at.clone(),
                        })
                        .collect(),
                },
            )
            .unwrap()
    }

    fn documents(folder: &Path) -> Vec<PathBuf> {
        fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension().is_some_and(|ext| ext == "md")
                    && path.file_name().unwrap() != INDEX
            })
            .collect()
    }

    #[test]
    fn mixed_batches_are_searchable_across_topic_documents_without_duplicate_copies() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path().join("data");
        let workspace = temp.path().join("workspace");
        fs::create_dir(&data).unwrap();
        fs::create_dir(&workspace).unwrap();
        let mut store = Store::open(&data.join("app.db")).unwrap();
        let walk = capture(
            &mut store,
            &data,
            "广州旅行",
            "沙面外围步行约一个半小时",
            false,
        );
        let work = capture(&mut store, &data, "工作", "孵化器申报标准", false);
        let unknown = capture(&mut store, &data, "", "No topic yet", false);
        let screen = capture(&mut store, &data, "广州旅行", "", true);
        let first = seal(
            &mut store,
            &data,
            "广州与工作摘录",
            &[walk.clone(), work, unknown, screen],
        );
        let source = store.batch_pack_directory(&data, &first.batch.id).unwrap();
        let original = fs::read(source.join("context.md")).unwrap();
        let library = archive_batch(&workspace, &source, &first).unwrap();
        assert_eq!(library_path(&workspace).unwrap(), library);
        let trip = library.join("广州旅行");
        let work_dir = library.join("工作");
        let first_doc = documents(&trip).pop().unwrap();
        let content = fs::read_to_string(&first_doc).unwrap();
        assert!(content.contains("Runnel") && content.contains(&walk.captured_at));
        assert!(
            content.contains("沙面外围步行约一个半小时")
                && content.contains("https://example.test/source")
        );
        assert!(content.contains("User note") && content.contains("](<Attachments/"));
        assert!(!content.contains("孵化器申报标准") && !content.contains("Historical task"));
        assert!(
            fs::read_to_string(documents(&work_dir).pop().unwrap())
                .unwrap()
                .contains("孵化器申报标准")
        );
        assert_eq!(documents(&library.join("Uncategorized")).len(), 1);
        let image_dir = trip
            .join("Attachments")
            .join(first_doc.file_stem().unwrap());
        let image = fs::read_dir(image_dir)
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert_eq!(fs::read(image).unwrap(), [1, 2, 3, 4]);

        let dim_sum = capture(
            &mut store,
            &data,
            "广州旅行",
            "白天鹅早茶可安排在周六",
            false,
        );
        let second = seal(&mut store, &data, "早茶备选", &[dim_sum]);
        let second_source = store.batch_pack_directory(&data, &second.batch.id).unwrap();
        archive_batch(&workspace, &second_source, &second).unwrap();
        let index = trip.join(INDEX);
        let before = fs::read_to_string(&index).unwrap();
        assert!(before.contains("沙面外围步行约一个半小时") && before.contains("白天鹅早茶"));
        assert!(before.contains(&walk.captured_at[..10]));
        for doc in documents(&trip) {
            assert!(before.contains(&link_path(doc.file_name().unwrap().to_str().unwrap())));
        }
        fs::remove_file(&index).unwrap();
        archive_batch(&workspace, &source, &first).unwrap();
        assert_eq!(documents(&trip).len(), 2);
        assert_eq!(fs::read_to_string(&index).unwrap(), before);
        assert_eq!(fs::read(source.join("context.md")).unwrap(), original);
        assert!(lookup_instruction(&library, true).contains("INDEX.md"));
    }

    #[test]
    fn archive_paths_separate_sanitized_collisions_and_preserve_unowned_index() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let mut store = Store::open(&root.join("app.db")).unwrap();
        assert_eq!(store.library_directory().unwrap(), "");
        store.save_library_directory(root).unwrap();
        assert_eq!(store.library_directory().unwrap(), root.to_str().unwrap());
        let slash = capture(&mut store, root, "A/B", "Slash topic", false);
        let underscore = capture(&mut store, root, "A_B", "Underscore topic", false);
        let batch = seal(&mut store, root, "同一天同一批", &[slash, underscore]);
        let source = store.batch_pack_directory(root, &batch.batch.id).unwrap();
        let library = archive_batch(root, &source, &batch).unwrap();
        assert_eq!(documents(&library.join("A_B")).len(), 1);
        assert_eq!(documents(&library.join("A_B (2)")).len(), 1);
        let index = library.join("A_B").join(INDEX);
        fs::write(&index, "User-owned index").unwrap();
        assert!(archive_batch(root, &source, &batch).is_err());
        assert_eq!(fs::read_to_string(index).unwrap(), "User-owned index");
    }
}
