-- Managing libraries after they're made: renaming, changing the type, adding and removing folders,
-- deleting (SRV-040). Same rules as 0001: SQL both databases accept, flags as BIGINT 0 or 1, times
-- as BIGINT milliseconds.

-- A folder taken out of its library. Its row stays, with its files flagged missing as if they'd
-- been deleted, so their items keep their watch history and a file moved into another folder of
-- the library is still recognised. Scans and the watcher skip it. Adding the same path to the same
-- library brings it back; adding it to another library clears it out first.
ALTER TABLE library_folders ADD COLUMN removed_at_ms BIGINT;

-- What a deleted library's files held, by fingerprint. Watch history is kept by item ID and never
-- deleted with a library, so when a file with the same fingerprint and size is found again, in any
-- library, its film or episode is made again under the old ID, and the history is there. A row goes
-- once it's used.
CREATE TABLE retired_files (
    fingerprint   TEXT NOT NULL,
    size_bytes    BIGINT NOT NULL,
    item_id       TEXT NOT NULL,
    -- `movie` or `episode`: an ID only comes back as the same kind of item.
    item_kind     TEXT NOT NULL,
    retired_at_ms BIGINT NOT NULL,
    PRIMARY KEY (fingerprint, size_bytes, item_id)
);

-- A library's latest scan, for `last_scan`.
CREATE INDEX jobs_dedup_created_idx ON jobs (dedup_key, created_at_ms);
