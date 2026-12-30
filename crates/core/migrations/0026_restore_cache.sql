-- What became of the site's object cache at the last switch or undo: cleared, nothing (to clear), failed. '': not known.
ALTER TABLE restores ADD COLUMN cache TEXT NOT NULL DEFAULT '' CHECK (cache IN ('', 'cleared', 'nothing', 'failed'));
