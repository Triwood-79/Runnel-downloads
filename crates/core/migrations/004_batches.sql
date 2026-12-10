ALTER TABLE batches ADD COLUMN language TEXT NOT NULL DEFAULT 'en';
ALTER TABLE batches ADD COLUMN standing_instructions TEXT NOT NULL DEFAULT '';
ALTER TABLE batch_items ADD COLUMN frozen_item TEXT;
ALTER TABLE templates ADD COLUMN name_zh TEXT NOT NULL DEFAULT '';
ALTER TABLE templates ADD COLUMN body_zh TEXT NOT NULL DEFAULT '';
CREATE INDEX batch_item_membership ON batch_items(item_id);
