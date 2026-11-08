-- Passkeys (SRV-031). A person may have several, each with a name and when it was last used.
--
-- `passkey_users` gives each account one random user handle, which an authenticator keeps with the
-- passkey and hands back at sign-in, so a sign-in with no username finds the account. It holds no name
-- or account ID, as WebAuthn asks.
--
-- In `passkeys`, `credential_id` is the authenticator's own ID for the passkey, in hex, unique across the
-- server. `public_key` is the library's encoding of the public key and the extensions fixed at
-- registration. `sign_state` is what changes at each sign-in: the signature counter, the backup flags and
-- whether the person was verified. `transports` is the authenticator's hint of how to reach it. None of
-- them is a secret: a passkey's private key never leaves the person's device.
CREATE TABLE passkey_users (
    user_id     TEXT PRIMARY KEY REFERENCES users (id) ON DELETE CASCADE,
    user_handle TEXT NOT NULL UNIQUE
);

CREATE TABLE passkeys (
    id              TEXT PRIMARY KEY,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    credential_id   TEXT NOT NULL UNIQUE,
    public_key      TEXT NOT NULL,
    sign_state      TEXT NOT NULL,
    transports      BIGINT NOT NULL,
    name            TEXT NOT NULL,
    created_at_ms   BIGINT NOT NULL,
    last_used_at_ms BIGINT
);
CREATE INDEX passkeys_user_idx ON passkeys (user_id, id);
