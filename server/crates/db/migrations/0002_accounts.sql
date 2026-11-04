-- Users, profiles, devices, tokens and pairing (SRV-030, SRV-032, SRV-033, SRV-035).
-- The same rules as 0001: SQL that both SQLite and Postgres accept.

-- Numbers the sync log uses for profiles and devices. core-sync identifies both with an integer,
-- and sequential values stay well under 2^53, so JavaScript can hold them.
CREATE TABLE sync_id_counters (
    name       TEXT PRIMARY KEY,
    next_value BIGINT NOT NULL
);
INSERT INTO sync_id_counters (name, next_value) VALUES ('profile', 1);
INSERT INTO sync_id_counters (name, next_value) VALUES ('device', 1);

-- One account. Roles R1 to R8 are listed in docs/01-user-roles-and-personas.md.
-- Usernames are stored lowercased. No password means the account can't sign in by password.
CREATE TABLE users (
    id             TEXT PRIMARY KEY,
    username       TEXT NOT NULL UNIQUE,
    display_name   TEXT NOT NULL,
    role           TEXT NOT NULL CHECK (role IN
        ('owner', 'admin', 'curator', 'member', 'guest', 'child', 'device', 'automation')),
    password_hash  TEXT,
    parent_user_id TEXT REFERENCES users (id),
    disabled_at_ms BIGINT,
    created_at_ms  BIGINT NOT NULL
);
-- One owner per server, enforced by the database, so two racing setups can't both win.
CREATE UNIQUE INDEX users_one_owner_idx ON users (role) WHERE role = 'owner';

-- A profile holds watch state and limits. A NULL limit means the role's default applies.
CREATE TABLE profiles (
    id                 TEXT PRIMARY KEY,
    sync_id            BIGINT NOT NULL UNIQUE,
    user_id            TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    name               TEXT NOT NULL,
    is_primary         BIGINT NOT NULL,
    is_child           BIGINT NOT NULL,
    rating_ceiling_age BIGINT,
    max_bitrate_kbps   BIGINT,
    max_streams        BIGINT,
    can_download       BIGINT,
    is_remote_allowed  BIGINT,
    all_libraries      BIGINT NOT NULL,
    created_at_ms      BIGINT NOT NULL,
    -- A child profile always has a ceiling (docs/01 R6).
    CHECK (is_child = 0 OR rating_ceiling_age IS NOT NULL)
);
CREATE INDEX profiles_user_idx ON profiles (user_id, id);
CREATE UNIQUE INDEX profiles_one_primary_idx ON profiles (user_id) WHERE is_primary = 1;

CREATE TABLE profile_library_access (
    profile_id TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    library_id TEXT NOT NULL REFERENCES libraries (id) ON DELETE CASCADE,
    PRIMARY KEY (profile_id, library_id)
);
CREATE INDEX profile_library_access_library_idx ON profile_library_access (library_id);

-- A signed-in device, bound to one profile. Revoking this row ends all its tokens at once.
-- `scope` caps what the role may do on this device: 'full', 'viewing' or 'unattended'.
CREATE TABLE devices (
    id               TEXT PRIMARY KEY,
    user_id          TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    profile_id       TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    name             TEXT NOT NULL,
    platform         TEXT NOT NULL,
    scope            TEXT NOT NULL CHECK (scope IN ('full', 'viewing', 'unattended')),
    fresh_auth_at_ms BIGINT,
    last_seen_at_ms  BIGINT NOT NULL,
    revoked_at_ms    BIGINT,
    created_at_ms    BIGINT NOT NULL
);
CREATE INDEX devices_user_idx ON devices (user_id, id);

-- The integers a device may write sync events under. More than one if it lost its clock state
-- and had to take a new one (core/docs/sync-rules.md section 2).
CREATE TABLE device_sync_ids (
    sync_id   BIGINT PRIMARY KEY,
    device_id TEXT NOT NULL REFERENCES devices (id) ON DELETE CASCADE
);
CREATE INDEX device_sync_ids_device_idx ON device_sync_ids (device_id);

-- Opaque tokens, stored only as hashes and looked up on each request (threat model T-6).
-- `used_at_ms` marks a refresh token already swapped, so a replay can be spotted (TOK-3).
CREATE TABLE device_tokens (
    token_hash    TEXT PRIMARY KEY,
    device_id     TEXT NOT NULL REFERENCES devices (id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK (kind IN ('access', 'refresh')),
    expires_at_ms BIGINT NOT NULL,
    used_at_ms    BIGINT,
    created_at_ms BIGINT NOT NULL
);
CREATE INDEX device_tokens_device_idx ON device_tokens (device_id, kind);
CREATE INDEX device_tokens_expiry_idx ON device_tokens (expires_at_ms);

-- RFC 8628 device authorization. The long code is stored only as a hash.
CREATE TABLE device_codes (
    device_code_hash    TEXT PRIMARY KEY,
    user_code           TEXT NOT NULL,
    device_name         TEXT NOT NULL,
    platform            TEXT NOT NULL,
    state               TEXT NOT NULL CHECK (state IN ('pending', 'approved', 'denied', 'consumed')),
    poll_interval_secs  BIGINT NOT NULL,
    last_poll_at_ms     BIGINT,
    approved_by_user_id TEXT REFERENCES users (id),
    profile_id          TEXT REFERENCES profiles (id) ON DELETE CASCADE,
    scope               TEXT,
    created_at_ms       BIGINT NOT NULL,
    expires_at_ms       BIGINT NOT NULL
);
CREATE UNIQUE INDEX device_codes_pending_idx ON device_codes (user_code) WHERE state = 'pending';
CREATE INDEX device_codes_expiry_idx ON device_codes (expires_at_ms);

-- Failed-attempt counters, kept in the database so a restart doesn't reset them.
CREATE TABLE auth_throttle (
    scope_key         TEXT PRIMARY KEY,
    failures          BIGINT NOT NULL,
    window_started_ms BIGINT NOT NULL,
    locked_until_ms   BIGINT NOT NULL
);

-- What was done and by whom (the start of SRV-038). Never holds secrets.
CREATE TABLE audit_events (
    id              TEXT PRIMARY KEY,
    at_ms           BIGINT NOT NULL,
    actor_user_id   TEXT,
    actor_device_id TEXT,
    action          TEXT NOT NULL,
    target_id       TEXT,
    detail_json     TEXT NOT NULL
);
