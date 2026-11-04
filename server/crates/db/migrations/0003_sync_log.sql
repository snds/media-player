-- The sync event log (SRV-090, SRV-091). The rules live in core-sync. This only stores.

-- One row per profile: the next arrival number, and the clock used when re-timing events.
CREATE TABLE sync_heads (
    profile_sync_id BIGINT PRIMARY KEY,
    next_seq        BIGINT NOT NULL,
    clock_wall_ms   BIGINT NOT NULL,
    clock_counter   BIGINT NOT NULL
);

-- The log. `seq` is the arrival number and the pull cursor, never a timestamp.
CREATE TABLE sync_log (
    profile_sync_id BIGINT NOT NULL,
    seq             BIGINT NOT NULL,
    arrived_at_ms   BIGINT NOT NULL,
    event_json      TEXT NOT NULL,
    PRIMARY KEY (profile_sync_id, seq)
);

-- The idempotency table: every event id ever accepted, and the time stored for it. Compaction
-- doesn't touch this, because clearing it would let a late retry count a play twice.
CREATE TABLE sync_known (
    profile_sync_id BIGINT NOT NULL,
    device_sync_id  BIGINT NOT NULL,
    event_seq       BIGINT NOT NULL,
    wall_ms         BIGINT NOT NULL,
    counter         BIGINT NOT NULL,
    PRIMARY KEY (profile_sync_id, device_sync_id, event_seq)
);
