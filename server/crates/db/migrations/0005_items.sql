-- Items: films, shows, seasons and episodes, matched from local sources (SRV-050). A file points
-- at one item, and an item can hold several files, its versions (SRV-045). Same rules as 0001:
-- SQL both databases accept, flags as BIGINT 0 or 1, times as BIGINT milliseconds.

CREATE TABLE items (
    id                   TEXT PRIMARY KEY,
    library_id           TEXT NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    kind                 TEXT NOT NULL CHECK (kind IN ('movie', 'show', 'season', 'episode')),
    -- A season's show, or an episode's season. Empty for films and shows.
    parent_id            TEXT REFERENCES items (id) ON DELETE CASCADE,
    title                TEXT NOT NULL,
    sort_title           TEXT NOT NULL,
    original_title       TEXT,
    year                 BIGINT,
    overview             TEXT,
    season_number        BIGINT,
    episode_number       BIGINT,
    -- The rating as found, such as `PG-13` or `gb:15`, and the youngest age it allows, which is
    -- what a profile's `rating_ceiling_age` is checked against. Empty age: not known.
    content_rating       TEXT,
    rating_min_age       BIGINT CHECK (rating_min_age IS NULL OR (rating_min_age >= 0 AND rating_min_age <= 21)),
    match_source         TEXT NOT NULL,
    match_confidence_pct BIGINT NOT NULL,
    created_at_ms        BIGINT NOT NULL,
    updated_at_ms        BIGINT NOT NULL
);
CREATE INDEX items_library_idx ON items (library_id, parent_id, id);
CREATE INDEX items_parent_idx ON items (parent_id, id);

-- Every key a scan has found an item by: a title and year, or an ID such as a TMDB number. A file
-- that gives any of them joins that item, so a second version finds the first.
CREATE TABLE item_keys (
    library_id TEXT NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    match_key  TEXT NOT NULL,
    item_id    TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    PRIMARY KEY (library_id, match_key)
);
CREATE INDEX item_keys_item_idx ON item_keys (item_id);

-- Where each field's value came from, and whether it is locked (SRV-054). A scan never changes a
-- locked field, and never replaces a value with one from a weaker source.
CREATE TABLE item_fields (
    item_id       TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    field         TEXT NOT NULL,
    source        TEXT NOT NULL,
    is_locked     BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL,
    PRIMARY KEY (item_id, field)
);

-- IDs from other catalogues, found in NFO files and names. Nothing here calls those catalogues.
CREATE TABLE item_external_ids (
    item_id  TEXT NOT NULL REFERENCES items (id) ON DELETE CASCADE,
    provider TEXT NOT NULL,
    value    TEXT NOT NULL,
    PRIMARY KEY (item_id, provider)
);

ALTER TABLE media_files ADD COLUMN item_id TEXT REFERENCES items (id) ON DELETE SET NULL;
-- Such as `Director's Cut`, from `{edition-...}` in the name.
ALTER TABLE media_files ADD COLUMN edition TEXT;
-- The few tags matching reads, as JSON, kept so a rescan can match again without probing.
ALTER TABLE media_files ADD COLUMN embedded_tags_json TEXT;
-- What the last match read: the sidecar files and their sizes and times. Unchanged means the
-- match is still good, so a rescan skips it.
ALTER TABLE media_files ADD COLUMN match_signature TEXT;
CREATE INDEX media_files_item_idx ON media_files (item_id, id);
