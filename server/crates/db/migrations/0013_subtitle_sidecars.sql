-- Subtitle files beside a film (SRV-100). Same rules as 0001: SQL both databases accept, flags as
-- BIGINT 0 or 1, times as BIGINT milliseconds.

-- One text subtitle file a scan found beside a media file, such as `Film.en.forced.srt` beside
-- `Film.mkv`. The path is relative to the media file's library folder, its parts joined with `/`, like
-- `media_files.relative_path`. Every scan of the media file rewrites its rows from what is on disk, so
-- one that's gone goes, and a media file that moves takes the files beside its new path. The language
-- and flags come from the file's name. The row goes with its media file.
CREATE TABLE subtitle_sidecars (
    file_id           TEXT NOT NULL REFERENCES media_files (id) ON DELETE CASCADE,
    relative_path     TEXT NOT NULL,
    format            TEXT NOT NULL CHECK (format IN ('srt', 'ass', 'webvtt')),
    language          TEXT,
    is_forced         BIGINT NOT NULL,
    is_hearing_impaired BIGINT NOT NULL,
    size_bytes        BIGINT NOT NULL,
    modified_at_ms    BIGINT NOT NULL,
    PRIMARY KEY (file_id, relative_path)
);
