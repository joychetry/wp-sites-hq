-- What needs a person, once each (alerts.rs). A row is one problem from when it opened
-- to when it was over; rows over for 90 days are deleted.
CREATE TABLE alerts (
    id          INTEGER PRIMARY KEY,
    -- The problem, not the row: `cert:<site>:<end>`. One open row each.
    key         TEXT NOT NULL,
    -- down, vulnerability, certificate, domain, sign_in. Later versions add more.
    kind        TEXT NOT NULL,
    site_id     INTEGER REFERENCES sites (id) ON DELETE CASCADE,
    severity    TEXT NOT NULL CHECK (severity IN ('danger', 'warning', 'info')),
    title       TEXT NOT NULL,
    body        TEXT NOT NULL DEFAULT '',
    -- certificate, domain: how close the end is. down: times it went down again soon after.
    stage       INTEGER NOT NULL DEFAULT 0,
    opened_at   INTEGER NOT NULL DEFAULT (unixepoch()),
    -- When this stage was told, or decided to be only listed. NULL: a window still has to.
    told_at     INTEGER,
    hidden_at   INTEGER,
    seen_at     INTEGER,
    resolved_at INTEGER
) STRICT;
CREATE UNIQUE INDEX one_open_alert ON alerts (key) WHERE resolved_at IS NULL;
CREATE INDEX alerts_by_key ON alerts (key, id);
CREATE INDEX alerts_by_site ON alerts (site_id);

-- The newest check of a site, whatever the clock said when it was written.
CREATE INDEX uptime_newest ON uptime (site_id);

-- The end dates say nothing new while nobody answers: when each was last read.
ALTER TABLE monitors ADD COLUMN cert_seen_at INTEGER;
-- When a certificate that ends sooner followed a later one: the host serves more than one.
ALTER TABLE monitors ADD COLUMN cert_mixed_at INTEGER;
ALTER TABLE monitors ADD COLUMN domain_seen_at INTEGER;
UPDATE monitors SET
    cert_seen_at = (SELECT max(at) FROM uptime WHERE uptime.site_id = monitors.site_id AND up = 1),
    domain_seen_at = CASE WHEN domain_note = '' THEN domain_at END;

-- `security_found` is what the app shows as open, so it carries the link too.
ALTER TABLE security_found ADD COLUMN link TEXT;
UPDATE security_found SET link = (
    SELECT v.value ->> 'link'
    FROM security s, json_each(iif(json_valid(s.report), s.report, '{}'), '$.vulnerabilities') v
    WHERE s.site_id = security_found.site_id AND v.value ->> 'kind' = security_found.kind
      AND v.value ->> 'id' = item AND v.value ->> 'title' = security_found.title)
WHERE gone_at IS NULL;
-- The first scan whose list no longer had it, while the site still runs the same version.
ALTER TABLE security_found ADD COLUMN missing_since INTEGER;
