ALTER TABLE items ADD COLUMN trashed_at TEXT;
CREATE INDEX items_trash_order ON items(status,trashed_at DESC,id DESC);
-- Preserve unfinished legacy deletions in the application bin, including assets.
UPDATE items SET status='trashed',trashed_at=strftime('%Y-%m-%dT%H:%M:%fZ','now')
WHERE status='inbox' AND EXISTS(SELECT 1 FROM pending_deletions p WHERE p.item_id=items.id);
DELETE FROM pending_deletions;
