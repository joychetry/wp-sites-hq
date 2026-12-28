-- When a site is backed up by itself (backup/plan.rs). Only the window writes a row's first three.
CREATE TABLE backup_plans (
    site_id  INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    every    TEXT NOT NULL DEFAULT 'off' CHECK (every IN ('off', 'day', 'week')),
    hour     INTEGER NOT NULL DEFAULT 2 CHECK (hour BETWEEN 0 AND 23), -- in this computer's time zone
    weekday  INTEGER NOT NULL DEFAULT 1 CHECK (weekday BETWEEN 1 AND 7), -- 1 is Monday; for 'week'
    -- Turned on, or changed, at this time.
    since    INTEGER NOT NULL,
    -- The last time it should have run that was dealt with: a backup was begun for it.
    slot     INTEGER NOT NULL,
    -- That one failed once and is tried again then.
    retry_at INTEGER,
    -- Backups in a row that didn't end complete.
    fails    INTEGER NOT NULL DEFAULT 0
) STRICT;

-- A person marked it: never deleted by itself.
ALTER TABLE backups ADD COLUMN keep INTEGER NOT NULL DEFAULT 0;
-- This computer's clock and the site's were more than a day apart, so nobody knows how old it is.
ALTER TABLE backups ADD COLUMN odd_clock INTEGER NOT NULL DEFAULT 0;

-- Back a site up before this job updates it: 'day' without a complete backup of the last 24 hours, 'always', 'never'.
-- NULL: an agent's plan nobody confirmed yet. A person decides, here or in Settings.
ALTER TABLE jobs ADD COLUMN backup TEXT CHECK (backup IN ('day', 'always', 'never'));
-- Not run because the backup before it failed: a person may run it without one.
ALTER TABLE job_items ADD COLUMN no_backup INTEGER NOT NULL DEFAULT 0;
