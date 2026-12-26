-- WordPress itself is compared with the public list too. Versions of the app before this one
-- asked and dropped the answer, so nothing they recorded says anything about WordPress.

-- A vulnerable WordPress is one row, since one update settles it: how many the list has for
-- the version, and whether one of them is rated high or needs no account.
ALTER TABLE security_found ADD COLUMN count INTEGER NOT NULL DEFAULT 1;
ALTER TABLE security_found ADD COLUMN urgent INTEGER NOT NULL DEFAULT 0;

-- Whether the scan had an answer about WordPress; NULL: made by a version that didn't compare it.
ALTER TABLE security_scans ADD COLUMN wordpress INTEGER;

-- 0: only scanned by such a version, so what the first real answer has was there already.
ALTER TABLE security ADD COLUMN wordpress INTEGER NOT NULL DEFAULT 0;
