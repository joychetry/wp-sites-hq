-- The .zip files in a site's uploads that its first backup left out, until a person was told of them. 0 files: there is nothing
-- to say, or it was said, and it is never said again. No row: the site has no backup yet, and nobody was told.
CREATE TABLE backup_zip_hints (
    site_id INTEGER PRIMARY KEY REFERENCES sites (id) ON DELETE CASCADE,
    files   INTEGER NOT NULL,
    bytes   INTEGER NOT NULL
) STRICT;
