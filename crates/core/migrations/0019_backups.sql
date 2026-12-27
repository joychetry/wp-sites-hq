-- One row per backup, made before its first request. The files themselves say everything about a finished one; this is
-- what the window lists.
CREATE TABLE backups (
    id         INTEGER PRIMARY KEY AUTOINCREMENT, -- never used again: a late answer is for a backup that is gone
    -- NULL: the site was removed, its backups stay.
    site_id    INTEGER REFERENCES sites (id) ON DELETE SET NULL,
    site_name  TEXT NOT NULL,
    site_url   TEXT NOT NULL,
    folder     TEXT NOT NULL DEFAULT '',     -- the site's own folder; '' until it is made
    list       TEXT NOT NULL UNIQUE,         -- the name of its list and of its notes while it runs
    why        TEXT NOT NULL CHECK (why IN ('you', 'schedule', 'update')),
    -- running also when the app was closed: it goes on at the next start.
    state      TEXT NOT NULL CHECK (state IN ('running', 'stopped', 'failed', 'complete', 'incomplete')),
    files      INTEGER NOT NULL DEFAULT 0,
    tables     INTEGER NOT NULL DEFAULT 0,
    rows       INTEGER NOT NULL DEFAULT 0,
    bytes      INTEGER NOT NULL DEFAULT 0,   -- of the site
    new_bytes  INTEGER NOT NULL DEFAULT 0,   -- added to the folder
    started_at INTEGER NOT NULL,
    ended_at   INTEGER,
    -- Everything in it was read back at this time or later.
    checked_at INTEGER,
    -- Parts of it didn't read back.
    damaged    INTEGER NOT NULL DEFAULT 0,
    notes      TEXT NOT NULL DEFAULT '[]',   -- JSON: what isn't in it and why, in words
    message    TEXT NOT NULL DEFAULT ''      -- why it failed
) STRICT;
CREATE INDEX backups_site ON backups (site_id);
