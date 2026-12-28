-- A restore through a file that a person puts on the site. It waits for that person, and says what for.
-- SQLite can't change a CHECK, so the table is made anew. Nothing refers to it.
ALTER TABLE restores RENAME TO restores_old;
DROP INDEX restores_open;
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
    -- ready: restored, waits for Keep or Undo. waiting: for what waits says. The last four are its ends.
    state       TEXT NOT NULL DEFAULT 'running'
                CHECK (state IN ('running', 'stopped', 'waiting', 'ready', 'kept', 'undone', 'discarded', 'failed')),
    address     TEXT NOT NULL DEFAULT '',    -- of its file on the site
    expires_at  INTEGER NOT NULL DEFAULT 0,  -- when that file ends by itself
    started_at  INTEGER NOT NULL,
    switched_at INTEGER,
    ended_at    INTEGER,
    well        INTEGER NOT NULL DEFAULT 0,  -- the check after the switch was good, and the site knows: it may be kept by itself
    reach       INTEGER NOT NULL DEFAULT 1,  -- its file answered after the switch, so it can be undone
    message     TEXT NOT NULL DEFAULT '',
    -- upload: the file. confirm: what it found. login: the password of a database that was typed in, which is never saved.
    waits       TEXT NOT NULL DEFAULT '' CHECK (waits IN ('', 'upload', 'confirm', 'login')),
    -- '': the plugin puts the file there. Otherwise JSON: where it goes, the copy on this computer, the database that was chosen.
    hand        TEXT NOT NULL DEFAULT ''
) STRICT;
INSERT INTO restores (id, backup_id, backup_at, site_id, what, config, work, step, state, address, expires_at, started_at,
                      switched_at, ended_at, well, reach, message)
SELECT id, backup_id, backup_at, site_id, what, config, work, step, state, address, expires_at, started_at,
       switched_at, ended_at, well, reach, message FROM restores_old;
DROP TABLE restores_old;
-- One at a time for a site.
CREATE UNIQUE INDEX restores_open ON restores (site_id) WHERE ended_at IS NULL;
