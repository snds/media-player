-- Profile PINs and time windows (SRV-037). Same rules as 0001: SQL both databases accept.

-- A profile's PIN, as an Argon2id hash like a password's, never the digits. On a child's profile it's
-- the PIN to leave it; on anyone else's, the PIN to switch into it. NULL means no PIN.
ALTER TABLE profiles ADD COLUMN pin_hash TEXT;

-- When the profile may be used, as JSON in mp-auth's `time_windows` form, read on the server's clock
-- in its time zone. NULL means no limit; an empty list means never.
ALTER TABLE profiles ADD COLUMN time_windows TEXT;
