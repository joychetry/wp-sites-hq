-- What a person decided about updates: leave one out, or let one version through before
-- its wait is over (rules.rs). Only the app window adds or removes a row.
CREATE TABLE update_rules (
    id         INTEGER PRIMARY KEY,
    -- NULL: every site.
    site_id    INTEGER REFERENCES sites (id) ON DELETE CASCADE,
    kind       TEXT NOT NULL CHECK (kind IN ('plugin', 'theme', 'core')),
    -- Plugin file, theme folder, or 'wordpress'.
    package    TEXT NOT NULL,
    rule       TEXT NOT NULL CHECK (rule IN ('ignore', 'no_wait')),
    -- NULL: every version.
    version    TEXT,
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (unixepoch()),
    CHECK (rule = 'ignore' OR version IS NOT NULL),
    CHECK (kind != 'core' OR version IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX one_rule ON update_rules (ifnull(site_id, 0), kind, package, rule, ifnull(version, ''));

-- When each offered version was first seen on any site: a wait counts from there.
CREATE TABLE offers (
    kind       TEXT NOT NULL,
    package    TEXT NOT NULL,
    version    TEXT NOT NULL,
    first_seen INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Not seen for 180 days: deleted.
    last_seen  INTEGER NOT NULL DEFAULT (unixepoch()),
    PRIMARY KEY (kind, package, version)
) STRICT;

ALTER TABLE sites ADD COLUMN update_wait INTEGER;   -- days; NULL: as in Settings
ALTER TABLE sites ADD COLUMN update_window TEXT;    -- JSON `rules::Window`; NULL: as in Settings

-- A person chose the time themselves: the window doesn't hold this job.
ALTER TABLE jobs ADD COLUMN run_now INTEGER NOT NULL DEFAULT 0;
-- The first window it was meant to run in and didn't.
ALTER TABLE jobs ADD COLUMN missed_at INTEGER;
-- When the window this change waits for opens. Kept once it runs: it started by itself.
ALTER TABLE job_items ADD COLUMN queued_for INTEGER;
-- The change left the site broken.
ALTER TABLE job_items ADD COLUMN broke INTEGER NOT NULL DEFAULT 0;
