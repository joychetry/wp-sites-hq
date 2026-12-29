-- Client reports made each month, and what became of each (report_schedule.rs).
CREATE TABLE report_schedules (
    client_id  INTEGER PRIMARY KEY REFERENCES clients (id) ON DELETE CASCADE,
    -- NULL: off. Otherwise since when it is on for this day and hour: nothing due before that is made by itself.
    on_since   INTEGER,
    day        INTEGER NOT NULL DEFAULT 1 CHECK (day BETWEEN 1 AND 28),
    hour       INTEGER NOT NULL DEFAULT 9 CHECK (hour BETWEEN 0 AND 23),
    -- 1: sent without a person. Only while `reviewed` still fits.
    send       INTEGER NOT NULL DEFAULT 0,
    channel_id INTEGER REFERENCES channels (id) ON DELETE SET NULL,
    mail       TEXT NOT NULL DEFAULT '{}',   -- to, copy to me, subject, message
    -- '': none yet. Otherwise JSON: from which account and to whom the last report went that a person
    -- had looked at, and the sites that were in it.
    reviewed   TEXT NOT NULL DEFAULT ''
) STRICT;

-- A client's report for a month: one row, so it is made once and sent once.
CREATE TABLE report_runs (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    client_id INTEGER NOT NULL REFERENCES clients (id) ON DELETE CASCADE,
    month     TEXT NOT NULL,
    state     TEXT NOT NULL CHECK (state IN ('making', 'ready', 'sending', 'sent', 'unsure', 'failed', 'dismissed')),
    -- 0: waits for a person. 1: goes out by the schedule. 2: a person pressed Send, and it is tried again.
    goes      INTEGER NOT NULL DEFAULT 0,
    -- The file to send. NULL: not made.
    report_id INTEGER REFERENCES reports (id) ON DELETE SET NULL,
    sha       TEXT NOT NULL DEFAULT '',      -- SHA-256 of its PDF, as it was shown
    sites     TEXT NOT NULL DEFAULT '[]',    -- JSON: the ids of the sites in it
    holes     TEXT NOT NULL DEFAULT '[]',    -- JSON: sentences
    mail      TEXT NOT NULL DEFAULT '',      -- JSON: as a person sent it
    message   TEXT NOT NULL DEFAULT '',
    tries     INTEGER NOT NULL DEFAULT 0,
    next_at   INTEGER,
    -- Since when a person has to do something.
    wants_at  INTEGER,
    made_at   INTEGER,
    tried_at  INTEGER,                       -- saved before the first byte goes out
    sent_at   INTEGER,                       -- stays when it is made again
    sent_to   TEXT NOT NULL DEFAULT '',
    maybe_at  INTEGER,                       -- may have gone out then: nobody knows
    UNIQUE (client_id, month)
) STRICT;

ALTER TABLE reports ADD COLUMN sent_at INTEGER;
ALTER TABLE reports ADD COLUMN sent_to TEXT NOT NULL DEFAULT '';
