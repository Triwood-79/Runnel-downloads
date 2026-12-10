-- Retain audit history; do not interpret legacy copy/export/folder actions as human confirmation.
ALTER TABLE batches ADD COLUMN copied_at TEXT;
ALTER TABLE batches ADD COLUMN handoff_token TEXT;
UPDATE batches SET copied_at=(SELECT MAX(ts) FROM events WHERE type='batch_handed_off' AND json_valid(payload) AND json_extract(payload,'$.batch')=batches.id AND id>COALESCE((SELECT MAX(e.id) FROM events e WHERE e.type='batch_request_changed' AND json_valid(e.payload) AND json_extract(e.payload,'$.batch')=batches.id),0) AND json_extract(payload,'$.action') IN ('markdown','instruction'));
UPDATE batches SET state=CASE
 WHEN EXISTS(SELECT 1 FROM events WHERE type='batch_handed_off' AND json_valid(payload) AND json_extract(payload,'$.batch')=batches.id AND id>COALESCE((SELECT MAX(e.id) FROM events e WHERE e.type='batch_request_changed' AND json_valid(e.payload) AND json_extract(e.payload,'$.batch')=batches.id),0) AND json_extract(payload,'$.action')='manual') THEN 'handed_off'
 WHEN copied_at IS NOT NULL THEN 'copied'
 ELSE 'sealed' END WHERE state='handed_off';
UPDATE batches SET handed_off_at=NULL WHERE state IN ('sealed','copied');
-- Old handoffs do not carry a reversible current confirmation token.
