-- When a site went down: the first failed try. The row itself is written once
-- the retries agree (monitor.rs). NULL on older rows and on a site already
-- known to be down: `at` is the time then.
ALTER TABLE uptime ADD COLUMN failed_at INTEGER;
