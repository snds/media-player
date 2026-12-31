-- Passkeys (SRV-031). A person may have several, each with a name and when it was last used.
--
-- `passkey_users` gives each account one random user handle, which an authenticator keeps with the
-- passkey and hands back at sign-in, so a sign-in with no username finds the account. It holds no name
-- or account ID, as WebAuthn asks.
--
-- In `passkeys`, `credential_id` is the authenticator's own ID for the passkey, in hex, unique across the
-- server. `credential` is the passkey library's own record, as JSON: the public key, the signature counter,
-- and whether the passkey is backed up. It's rewritten at a sign-in that changes it. None of it is a secret:
-- a passkey's private key never leaves the person's device.
CREATE TABLE passkey_users (
    user_id     TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    user_handle TEXT NOT NULL UNIQUE
);

CREATE TABLE passkeys (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    credential_id   TEXT NOT NULL UNIQUE,
    credential      TEXT NOT NULL,
    name            TEXT NOT NULL,
    created_at_ms   BIGINT NOT NULL,
    last_used_at_ms BIGINT
);
CREATE INDEX passkeys_user_idx ON passkeys (user_id, id);
