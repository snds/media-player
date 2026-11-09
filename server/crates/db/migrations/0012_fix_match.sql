-- Fixing a match by hand (SRV-055). Same rules as 0001: SQL both databases accept, flags as BIGINT
-- 0 or 1, times as BIGINT milliseconds.

-- An ID a person set, or kept when they moved a file into this item. A scan never changes a locked
-- ID, the way it never changes a locked field (SRV-054).
ALTER TABLE item_external_ids ADD COLUMN is_locked BIGINT NOT NULL DEFAULT 0;
