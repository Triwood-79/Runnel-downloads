CREATE TABLE items (
  id              TEXT PRIMARY KEY,          -- ULID
  kind            TEXT NOT NULL,             -- text | image | note | file
  status          TEXT NOT NULL,             -- inbox | batched
  batch_id        TEXT,                      -- 状态为 batched 时非空
  content_text    TEXT,                      -- 纯文本摘录
  content_md      TEXT,                      -- Markdown 摘录（来自 HTML 转换）
  html_path       TEXT,                      -- assets/ 下的 HTML 片段
  image_path      TEXT,                      -- assets/ 下的图片
  file_path       TEXT,                      -- file 类型：用户原文件路径（只引用）
  file_meta       TEXT,                      -- JSON：size、mtime
  note            TEXT,                      -- 用户备注（与原文严格分离）
  source_app      TEXT,                      -- 进程名
  source_window   TEXT,                      -- 原始窗口标题
  source_title    TEXT,                      -- 清洗后的标题
  source_url      TEXT,
  source_file     TEXT,                      -- 文档路径或文件名
  loc_page        TEXT,
  loc_section     TEXT,
  loc_extra       TEXT,                      -- JSON，预留（如视频时间点）
  topic           TEXT,
  related_item_id TEXT,                      -- 闪念关联的条目
  enrich_state    TEXT NOT NULL DEFAULT 'none', -- none | pending | done | failed
  captured_at     TEXT NOT NULL,             -- ISO 8601，带时区
  updated_at      TEXT NOT NULL
);

CREATE TABLE batches (
  id            TEXT PRIMARY KEY,            -- B-YYYYMMDD-NN
  title         TEXT,
  instruction   TEXT,
  template_id   TEXT,
  state         TEXT NOT NULL,               -- sealed | handed_off | receipt_applied | closed
  pack_dir      TEXT NOT NULL,
  export_dir    TEXT,                        -- 若导出到外部目录
  created_at    TEXT NOT NULL,
  handed_off_at TEXT,
  closed_at     TEXT
);

CREATE TABLE batch_items (
  batch_id      TEXT NOT NULL,
  ref           TEXT NOT NULL,               -- I01..
  item_id       TEXT,                        -- 清理后置空
  result        TEXT NOT NULL DEFAULT 'pending', -- pending | done | failed | needs_user
  result_note   TEXT,
  outputs       TEXT,                        -- JSON 数组
  verify        TEXT,                        -- ok | unverified | blocked | null
  disposition   TEXT,                        -- null | cleaned | returned
  tomb_kind     TEXT,                        -- 墓碑：类型
  tomb_title    TEXT,                        -- 墓碑：来源标题（不存原文）
  PRIMARY KEY (batch_id, ref)
);

CREATE TABLE templates (id TEXT PRIMARY KEY, name TEXT, body TEXT, builtin INTEGER, sort INTEGER);
CREATE TABLE settings  (key TEXT PRIMARY KEY, value TEXT);
CREATE TABLE events    (id INTEGER PRIMARY KEY, ts TEXT, type TEXT, payload TEXT); -- 审计：封批、交接、回执、清理
