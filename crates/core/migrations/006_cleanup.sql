ALTER TABLE items ADD COLUMN return_context TEXT;
CREATE TABLE cleanup_jobs (
 id TEXT PRIMARY KEY,
 batch_id TEXT NOT NULL,
 files TEXT NOT NULL,
 directories TEXT NOT NULL,
 created_at TEXT NOT NULL,
 state TEXT NOT NULL DEFAULT 'pending'
);
CREATE UNIQUE INDEX one_pending_cleanup ON cleanup_jobs(batch_id) WHERE state='pending';
CREATE TABLE cleanup_reports (
 id TEXT PRIMARY KEY,
 batch_id TEXT NOT NULL,
 content TEXT NOT NULL,
 updated_at TEXT NOT NULL
);
