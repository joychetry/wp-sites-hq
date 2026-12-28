-- One row per restore, made before its first request. The secret for its file on the site is in the vault as
-- restore:<id>, never here.
CREATE TABLE restores (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    -- NULL: that backup was deleted after the restore ended.
    backup_id   INTEGER REFERENCES backups (id) ON DELETE SET NULL,
    backup_at   INTEGER NOT NULL,            -- when that backup was begun
    site_id     INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    what        TEXT NOT NULL CHECK (what IN ('everything', 'files', 'database')),
    config      INTEGER NOT NULL DEFAULT 0,  -- also wp-config.php
    work        TEXT NOT NULL,               -- names its folder on the site
    -- Saved before the first request of the step is sent.
    step        TEXT NOT NULL DEFAULT 'begin'
                CHECK (step IN ('begin', 'look', 'compare', 'send', 'load', 'switch', 'check', 'undo', 'keep', 'discard')),
    -- ready: restored, waits for Keep or Undo. The last four are its ends.
    state       TEXT NOT NULL DEFAULT 'running'
                CHECK (state IN ('running', 'stopped', 'ready', 'kept', 'undone', 'discarded', 'failed')),
    address     TEXT NOT NULL DEFAULT '',    -- of its file on the site
    expires_at  INTEGER NOT NULL DEFAULT 0,  -- when that file ends by itself
    started_at  INTEGER NOT NULL,
    switched_at INTEGER,
    ended_at    INTEGER,
    well        INTEGER NOT NULL DEFAULT 0,  -- the check after the switch was good, and the site knows: it may be kept by itself
    reach       INTEGER NOT NULL DEFAULT 1,  -- its file answered after the switch, so it can be undone
    message     TEXT NOT NULL DEFAULT ''
) STRICT;
-- One at a time for a site.
CREATE UNIQUE INDEX restores_open ON restores (site_id) WHERE ended_at IS NULL;
