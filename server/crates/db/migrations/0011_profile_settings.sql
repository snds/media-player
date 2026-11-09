-- A profile's personal settings (SRV-294). Same rules as 0001: SQL both databases accept.

-- The settings document as JSON text: how subtitles look, a quality ceiling, preferred languages, and
-- any fields a newer app wrote that this server doesn't know, kept as they came. NULL means never
-- saved, so the defaults apply. The API checks it and caps its size before it gets here.
ALTER TABLE profiles ADD COLUMN settings_json TEXT;
