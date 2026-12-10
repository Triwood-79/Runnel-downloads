ALTER TABLE items ADD COLUMN content_edited INTEGER NOT NULL DEFAULT 0;
CREATE TABLE pending_deletions (
    item_id TEXT PRIMARY KEY REFERENCES items(id) ON DELETE CASCADE,
    token TEXT NOT NULL,
    expires_at INTEGER NOT NULL
);
CREATE INDEX pending_deletions_token ON pending_deletions(token);
CREATE INDEX items_inbox_date ON items(status, captured_at DESC, id DESC);
CREATE INDEX items_inbox_topic ON items(status, topic);
