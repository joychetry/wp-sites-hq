-- Folders a restore left because of what the backup's lists left out, and whose .htaccess it took away: as JSON, a list of paths.
ALTER TABLE restores ADD COLUMN open_folders TEXT NOT NULL DEFAULT '[]';
