-- The monitoring list reads a day of checks of every site: the index has all it needs of them.
DROP INDEX uptime_by_site;
CREATE INDEX uptime_by_site ON uptime (site_id, at, up, ms);
