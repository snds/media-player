-- Daily shows and files that hold several episodes (SRV-050, match version m3). Same rules as
-- 0001: SQL both databases accept, flags as BIGINT 0 or 1, times as BIGINT milliseconds.

-- The day an episode first aired, as `YYYY-MM-DD`. A daily show named by date has this and no
-- episode number of its own, unless an NFO file or tags give one. Next up orders such a show by
-- it. Before this, a date was stored as season = year and episode = month x 100 + day; `Db::migrate`
-- moves those rows over (see `items.rs`).
ALTER TABLE items ADD COLUMN air_date TEXT;
-- For an episode held in a file with others, the first and last episode numbers that file holds,
-- so a client can say "Episodes 3-4". Empty for an episode with a file of its own.
ALTER TABLE items ADD COLUMN file_episode_first BIGINT;
ALTER TABLE items ADD COLUMN file_episode_last BIGINT;
CREATE INDEX items_air_date_idx ON items (parent_id, air_date);

-- Every episode a file holds, when it holds more than one. The file's own `item_id` is the first,
-- where its playback starts; the others reach the file through here. A file holding one episode
-- has no rows.
CREATE TABLE file_episodes (
    file_id TEXT NOT NULL REFERENCES media_files (id) ON DELETE CASCADE,
    item_id TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    PRIMARY KEY (file_id, item_id)
);
CREATE INDEX file_episodes_item_idx ON file_episodes (item_id, file_id);
