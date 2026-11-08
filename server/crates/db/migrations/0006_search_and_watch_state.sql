-- Search (SRV-046) and home rails (SRV-047). Same rules as 0001: SQL both databases accept, flags
-- as BIGINT 0 or 1, times as BIGINT milliseconds. The full-text index itself differs by database,
-- so `Db::migrate` makes it after these run: an FTS5 table on SQLite, a GIN index on Postgres.

-- One search document per film, show and episode: its words, and each word of 4 or more letters
-- with one letter left out, so a search with one typo per word still finds it. Written by mp-db,
-- never by hand. `doc_id` is the FTS5 row on SQLite and stays empty on Postgres.
CREATE TABLE item_search (
    item_id TEXT PRIMARY KEY REFERENCES items (id) ON DELETE CASCADE,
    doc_id  BIGINT UNIQUE,
    terms   TEXT NOT NULL
);

-- When an item last gained something new: a film when it was found, a show or season when it last
-- got a new episode. The recently added rail sorts by it.
ALTER TABLE items ADD COLUMN added_at_ms BIGINT NOT NULL DEFAULT 0;
UPDATE items SET added_at_ms = created_at_ms;
CREATE INDEX items_added_idx ON items (parent_id, added_at_ms);

-- Which item each sync event is about, so one item's state can be worked out again from its own
-- events. Empty for a playlist event. NULL only for rows stored before this, which the next push or
-- compaction for that profile fills in.
ALTER TABLE sync_log ADD COLUMN item_id TEXT;
CREATE INDEX sync_log_item_idx ON sync_log (profile_sync_id, item_id);

-- Each profile's watch state per item, as core-sync's merge rules give it from the log. Kept up to
-- date by every push, so the home rails read it without replaying events. `item_id` isn't checked
-- against items: the log is free text, and an item may be matched after its events arrive.
CREATE TABLE watch_states (
    profile_sync_id  BIGINT NOT NULL,
    item_id          TEXT NOT NULL,
    position_secs    BIGINT NOT NULL,
    is_watched       BIGINT NOT NULL,
    in_continue      BIGINT NOT NULL,
    plays            BIGINT NOT NULL,
    -- The time of the newest progress that counts, and of the newest event of any kind.
    last_progress_ms BIGINT,
    last_activity_ms BIGINT NOT NULL,
    PRIMARY KEY (profile_sync_id, item_id)
);
CREATE INDEX watch_states_activity_idx ON watch_states (profile_sync_id, last_activity_ms);
