-- What backups leave out (backup/leave.rs), as JSON: {"types": [".zip"], "folders": ["wp-content/uploads/old"]}. The lists for all
-- sites are with the other settings of backups; where there are none, it is .zip files and no folder. A site's own replace them.
CREATE TABLE backup_leave_out (
    site_id INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    lists   TEXT NOT NULL
) STRICT;
-- The lists a backup was begun with, which it keeps to its end. Those that are here already left nothing out.
ALTER TABLE backups ADD COLUMN leave_out TEXT NOT NULL DEFAULT '{}';
-- Of what the backup had left out: how much of it wasn't on the site either when it was restored. '': not known.
ALTER TABLE restores ADD COLUMN left_out TEXT NOT NULL DEFAULT '';
