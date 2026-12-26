-- Client reports. What a report says about a month has to outlive the raw checks (62
-- days) and the last security scan, so each is kept here in short, 25 months.

-- One row per site and day, in the person's own time zone, written once the day is over
-- (history.rs). A day nothing was checked has no row.
CREATE TABLE site_days (
    site_id  INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    day      TEXT NOT NULL,
    checks   INTEGER NOT NULL,
    up       INTEGER NOT NULL,
    -- The response times of the checks that found it up, added together.
    ms       INTEGER NOT NULL,
    first_at INTEGER NOT NULL,
    last_at  INTEGER NOT NULL,
    PRIMARY KEY (site_id, day)
) STRICT;

-- Each time a site was down, from the first failed try to the check that found it up.
CREATE TABLE downtime (
    id        INTEGER PRIMARY KEY,
    site_id   INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    started   INTEGER NOT NULL,
    last_down INTEGER NOT NULL,
    -- NULL while it is down.
    ended     INTEGER,
    -- Nobody checked for a while after `last_down`: it may have been down for longer.
    cut       INTEGER NOT NULL DEFAULT 0,
    reason    TEXT NOT NULL
) STRICT;
CREATE INDEX downtime_by_site ON downtime (site_id, started);

-- The checks already here become spans the same way `history::checked` makes them:
-- 1200 seconds without a check is a gap.
INSERT INTO downtime (site_id, started, last_down, ended, cut, reason)
WITH near AS (
    SELECT site_id, at, up, error, failed_at,
           lag(at)  OVER w AS before_at, lag(up)  OVER w AS before_up,
           lead(at) OVER w AS next_at,
           row_number() OVER w AS n
    FROM uptime WINDOW w AS (PARTITION BY site_id ORDER BY at, rowid)
), down AS (
    SELECT *, sum(before_up IS NULL OR before_up = 1 OR at - before_at > 1200)
              OVER (PARTITION BY site_id ORDER BY n) AS span
    FROM near WHERE up = 0
), last AS (
    SELECT *, row_number() OVER (PARTITION BY site_id, span ORDER BY n DESC) AS back
    FROM down
)
SELECT l.site_id,
       (SELECT coalesce(d.failed_at, d.at) FROM down d
        WHERE d.site_id = l.site_id AND d.span = l.span ORDER BY d.n LIMIT 1),
       l.at,
       CASE WHEN l.next_at IS NULL THEN NULL
            WHEN l.next_at - l.at > 1200 THEN l.at ELSE l.next_at END,
       coalesce(l.next_at - l.at > 1200, 0),
       (SELECT d.error FROM down d
        WHERE d.site_id = l.site_id AND d.span = l.span ORDER BY d.n LIMIT 1)
FROM last l WHERE l.back = 1 ORDER BY l.site_id, l.at;

-- When each change ended. A job's items can end days apart from when it was planned.
ALTER TABLE job_items ADD COLUMN done_at INTEGER;
UPDATE job_items SET done_at = (SELECT finished_at FROM jobs WHERE jobs.id = job_id)
WHERE state IN ('done', 'failed', 'rolled_back');

-- Each security scan, so "none found" is only said of a month that was looked at.
CREATE TABLE security_scans (
    site_id INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    at      INTEGER NOT NULL,
    -- Things the site runs that nobody could answer for.
    missed  INTEGER NOT NULL,
    -- JSON list of what differs from WordPress.org's copy; NULL: not compared.
    changed TEXT
) STRICT;
CREATE INDEX security_scans_by_site ON security_scans (site_id, at);

-- Each known vulnerability from the scan that found it to the scan that didn't.
CREATE TABLE security_found (
    id        INTEGER PRIMARY KEY,
    site_id   INTEGER NOT NULL REFERENCES sites (id) ON DELETE CASCADE,
    kind      TEXT NOT NULL,
    item      TEXT NOT NULL,
    name      TEXT NOT NULL,
    title     TEXT NOT NULL,
    severity  TEXT,
    installed TEXT NOT NULL,
    fixed_in  TEXT,
    found_at  INTEGER NOT NULL,
    -- 0: it was already there when this history began.
    is_new    INTEGER NOT NULL DEFAULT 1,
    gone_at   INTEGER,
    -- The version without it; NULL when the plugin or theme was removed.
    gone_to   TEXT
) STRICT;
CREATE INDEX security_found_by_site ON security_found (site_id, found_at);

INSERT INTO security_found
    (site_id, kind, item, name, title, severity, installed, fixed_in, found_at, is_new)
SELECT s.site_id, v.value ->> 'kind', v.value ->> 'id', v.value ->> 'name', v.value ->> 'title',
       v.value ->> 'severity', v.value ->> 'installed', v.value ->> 'fixed_in', s.checked_at, 0
FROM security s,
     json_each(iif(json_valid(s.report), s.report, '{}'), '$.vulnerabilities') v
WHERE v.value ->> 'title' IS NOT NULL
  AND v.value ->> 'kind' IS NOT NULL AND v.value ->> 'id' IS NOT NULL
  AND v.value ->> 'name' IS NOT NULL AND v.value ->> 'installed' IS NOT NULL;

-- What was chosen for a client's last report, with their own branding: JSON
-- `reports::Choices`. The logo is JSON {ext, data}; NULL: everyone's.
ALTER TABLE clients ADD COLUMN report TEXT NOT NULL DEFAULT '{}';
ALTER TABLE clients ADD COLUMN report_logo TEXT;

-- Finished reports, with the figures they gave, so making one again can say what changed.
CREATE TABLE reports (
    id          INTEGER PRIMARY KEY,
    client_id   INTEGER REFERENCES clients (id) ON DELETE SET NULL,
    client_name TEXT NOT NULL,
    month       TEXT NOT NULL,
    made_at     INTEGER NOT NULL DEFAULT (unixepoch()),
    -- Where the files were saved. They may have been moved since.
    pdf         TEXT NOT NULL,
    html        TEXT NOT NULL,
    ask         TEXT NOT NULL,
    figures     TEXT NOT NULL
) STRICT;
