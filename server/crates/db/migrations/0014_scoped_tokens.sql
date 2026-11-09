-- Scoped tokens for scripts, tools and plugins (SRV-221). Same rules as 0001: SQL both databases
-- accept, times as BIGINT milliseconds.

-- One named token that acts for one account, bound to one of its profiles, and only within its scopes.
-- The secret itself is never stored: `token_hash` is its SHA-256, as for device tokens (threat model
-- T-6). `scopes` is the scope names joined by single spaces, such as `library_read library_scan`.
-- A revoked token keeps its row, so the list can still show it; it never works again.
CREATE TABLE scoped_tokens (
    id              TEXT PRIMARY KEY,
    token_hash      TEXT NOT NULL UNIQUE,
    name            TEXT NOT NULL,
    scopes          TEXT NOT NULL,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    profile_id      TEXT NOT NULL REFERENCES profiles (id) ON DELETE CASCADE,
    created_at_ms   BIGINT NOT NULL,
    expires_at_ms   BIGINT NOT NULL,
    last_used_at_ms BIGINT,
    revoked_at_ms   BIGINT
);
CREATE INDEX scoped_tokens_user_idx ON scoped_tokens (user_id, id);
