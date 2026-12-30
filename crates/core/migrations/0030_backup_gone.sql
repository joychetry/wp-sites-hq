-- Which of the files that the lists left out of a backup weren't on its site when a restore last counted them: their places
-- in the backup's list, as JSON. No row: nobody counted.
CREATE TABLE backup_gone (
    backup_id INTEGER PRIMARY KEY REFERENCES backups (id) ON DELETE CASCADE,
    files     TEXT NOT NULL
) STRICT;
