-- Fingerprints let a scan tell a moved or renamed file from a new one (SRV-043). The text is
-- versioned, such as `fp1:` and a hash, so a later way of fingerprinting can sit beside it.
-- Empty for files scanned before this migration, until a scan fills it in.
ALTER TABLE media_files ADD COLUMN fingerprint TEXT;
CREATE INDEX media_files_fingerprint_idx ON media_files (library_id, fingerprint);
