-- A page before and after a job's updates (pictures.rs): one row for each page of a site in a job.
CREATE TABLE pictures (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    job_id      INTEGER NOT NULL REFERENCES jobs (id) ON DELETE CASCADE,
    site_id     INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    path        TEXT NOT NULL,
    before_file TEXT,                       -- names in <data folder>/pictures/<job>/
    after_file  TEXT,
    -- Which parts moved by themselves before the change, a byte for each block.
    moving      BLOB,
    changed     REAL,                       -- percent. NULL: not compared, and `note` says why.
    areas       TEXT NOT NULL DEFAULT '[]', -- JSON: compare::Area
    note        TEXT NOT NULL DEFAULT '',
    before_at   INTEGER,
    taken_at    INTEGER,
    -- Why the files are gone: '' (they aren't), 'age', 'room' or 'person'.
    gone        TEXT NOT NULL DEFAULT '' CHECK (gone IN ('', 'age', 'room', 'person')),
    -- A person looked at the comparison.
    seen        INTEGER NOT NULL DEFAULT 0,
    UNIQUE (job_id, site_id, path)
) STRICT;
CREATE INDEX pictures_site ON pictures (site_id);

-- 1 or 0: what a person chose for this job. NULL: as in Settings.
ALTER TABLE jobs ADD COLUMN pictures INTEGER;
