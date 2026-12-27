-- Alerts outside the app (channels.rs): the person's own mail server, Slack or Discord.
-- The password, or the whole webhook address, is in `credentials` as `channel:<id>`.
CREATE TABLE channels (
    id         INTEGER PRIMARY KEY AUTOINCREMENT, -- never used again: a late answer is for a channel that is gone
    kind       TEXT NOT NULL CHECK (kind IN ('email', 'slack', 'discord')),
    name       TEXT NOT NULL,
    settings   TEXT NOT NULL DEFAULT '{}',   -- host, port, user, from, to, how the address ends; nothing secret
    kinds      TEXT NOT NULL,                -- JSON list of alert kinds; ["all"]: also those later versions add
    on_since   INTEGER,                      -- NULL: off
    last_ok    INTEGER,
    -- What went wrong last. While it is off: why it stopped by itself.
    error      TEXT NOT NULL DEFAULT '',
    -- The service said to wait until then.
    held_until INTEGER,
    -- Goes up with each change by a person, so an answer to what was sent before it changes nothing.
    rev        INTEGER NOT NULL DEFAULT 0
) STRICT;

-- One step of an alert on one channel, decided once. Written before anything is sent.
CREATE TABLE deliveries (
    alert_id   INTEGER NOT NULL REFERENCES alerts (id) ON DELETE CASCADE,
    channel_id INTEGER NOT NULL REFERENCES channels (id) ON DELETE CASCADE,
    -- The alert's stage. down: 0 down, 1 keeps going down, 2 and 3 back up after those.
    stage      INTEGER NOT NULL,
    -- given_up: tried for a day, or never meant for this channel (old, hidden, another kind).
    state      TEXT NOT NULL CHECK (state IN ('waiting', 'sent', 'given_up')),
    tries      INTEGER NOT NULL DEFAULT 0,
    -- NULL: as soon as possible.
    next_at    INTEGER,
    PRIMARY KEY (alert_id, channel_id, stage)
) STRICT;
CREATE INDEX deliveries_waiting ON deliveries (channel_id) WHERE state = 'waiting';
