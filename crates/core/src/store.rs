// SPDX-License-Identifier: GPL-3.0-or-later
//! SQLite store with versioned migrations tracked in `PRAGMA user_version`.

use std::path::{Path, PathBuf};

use rusqlite::backup::Progress;
use rusqlite::{Connection, MAIN_DB, TransactionBehavior};

use crate::backup::store::patiently;

/// Migrations in order. Index + 1 is the schema version. Never edit a shipped one.
const MIGRATIONS: &[&str] = &[
    include_str!("../migrations/0001_credentials.sql"),
    include_str!("../migrations/0002_sites.sql"),
    include_str!("../migrations/0003_fleet.sql"),
    include_str!("../migrations/0004_agent_access.sql"),
    include_str!("../migrations/0005_plans_activity.sql"),
    include_str!("../migrations/0006_safe_updates.sql"),
    include_str!("../migrations/0007_security.sql"),
    include_str!("../migrations/0008_monitoring.sql"),
    include_str!("../migrations/0009_business.sql"),
    include_str!("../migrations/0010_site_icon.sql"),
    include_str!("../migrations/0011_plan_agent_app.sql"),
    include_str!("../migrations/0012_uptime_failed_at.sql"),
    include_str!("../migrations/0013_check_pages.sql"),
    include_str!("../migrations/0014_report_history.sql"),
    include_str!("../migrations/0015_alerts.sql"),
    include_str!("../migrations/0016_wordpress_problems.sql"),
    include_str!("../migrations/0017_update_rules.sql"),
    include_str!("../migrations/0018_channels.sql"),
    include_str!("../migrations/0019_backups.sql"),
    include_str!("../migrations/0020_backup_plans.sql"),
    include_str!("../migrations/0021_restores.sql"),
    include_str!("../migrations/0022_restores_by_hand.sql"),
    include_str!("../migrations/0023_report_schedules.sql"),
    include_str!("../migrations/0024_pictures.sql"),
    include_str!("../migrations/0025_uptime_index.sql"),
    include_str!("../migrations/0026_restore_cache.sql"),
    include_str!("../migrations/0027_backup_leave_out.sql"),
    include_str!("../migrations/0028_open_folders.sql"),
    include_str!("../migrations/0029_zip_hints.sql"),
    include_str!("../migrations/0030_backup_gone.sql"),
];

/// Schema version this build writes.
pub const SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error(
        "A newer WP Sites HQ has used this data folder (schema {found}, this app knows {known}). Update the app."
    )]
    TooNew { found: u32, known: u32 },
    #[error(
        "Before an update changes the database, WP Sites HQ keeps a copy of it, and that didn't work: {why}. The copy needs {mb} MB on the disk with the data folder, and the update as much again. Make room, then open the app again."
    )]
    Copy { why: String, mb: u64 },
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
}

pub struct Store {
    conn: Connection,
}

impl Store {
    /// Open (or create) the database and bring it to [`SCHEMA_VERSION`].
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        let mut conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        if (1..SCHEMA_VERSION).contains(&user_version(&conn)?) {
            keep_copy(&conn, path)?;
        }
        migrate(&mut conn)?;
        // After migrate, so a refused (newer) database is not switched to WAL.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        Ok(Self { conn })
    }

    /// Open the database without the core lock, so without bringing it up to date: an older app
    /// may be running on it right now.
    pub fn open_beside(path: &Path) -> Result<Self, StoreError> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        if !(1..SCHEMA_VERSION).contains(&user_version(&conn)?) {
            return Self::open(path);
        }
        Ok(Self { conn })
    }

    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn schema_version(&self) -> Result<u32, StoreError> {
        Ok(user_version(&self.conn)?)
    }
}

fn user_version(conn: &Connection) -> rusqlite::Result<u32> {
    conn.query_row("PRAGMA user_version", [], |r| r.get(0))
}

/// The database as it was before the last update that changed it. An older version opens it
/// once it has the database's own name again.
pub fn copy_of(database: &Path) -> PathBuf {
    database.with_file_name("monks-before-update.db")
}

/// Finished under another name first, so a copy that is there is always whole.
fn keep_copy(conn: &Connection, path: &Path) -> Result<(), StoreError> {
    let pages = |what: &str| conn.query_row(&format!("PRAGMA {what}"), [], |r| r.get::<_, i64>(0));
    let mb = (pages("page_count")? * pages("page_size")?)
        .unsigned_abs()
        .div_ceil(1_000_000);
    let part = path.with_file_name("monks-before-update.part");
    copy_to(conn, &part, &copy_of(path)).map_err(|why| {
        let _ = std::fs::remove_file(&part);
        StoreError::Copy { why, mb }
    })
}

fn copy_to(conn: &Connection, part: &Path, copy: &Path) -> Result<(), String> {
    let mut new = std::fs::OpenOptions::new();
    new.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut new, 0o600);
    new.open(part).map_err(|e| e.to_string())?;
    conn.backup(MAIN_DB, part, None::<fn(Progress)>)
        .map_err(|e| e.to_string())?;
    #[cfg(test)]
    upgrade_tests::end_here("copy", conn);
    patiently(copy, || std::fs::rename(part, copy)).map_err(|e| e.to_string())
}

fn migrate(conn: &mut Connection) -> Result<(), StoreError> {
    // IMMEDIATE takes the write lock first, so two processes cannot both apply a step.
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let found = user_version(&tx)?;
    if found > SCHEMA_VERSION {
        return Err(StoreError::TooNew {
            found,
            known: SCHEMA_VERSION,
        });
    }
    for (i, sql) in MIGRATIONS.iter().enumerate().skip(found as usize) {
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as u32 + 1)?;
        #[cfg(test)]
        upgrade_tests::end_here(&(i + 1).to_string(), &tx);
    }
    crate::onboarding::decide(&tx, found == 0)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod upgrade_tests;

/// A database as an older app left it, filled by `fill`.
#[cfg(test)]
pub(crate) fn old_version(path: &Path, version: u32, fill: impl FnOnce(&Connection)) {
    let conn = Connection::open(path).unwrap();
    for sql in &MIGRATIONS[..version as usize] {
        conn.execute_batch(sql).unwrap();
    }
    conn.pragma_update(None, "user_version", version).unwrap();
    conn.execute_batch("BEGIN").unwrap();
    fill(&conn);
    conn.execute_batch("COMMIT").unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_database_reaches_latest_version_and_reopen_is_a_no_op() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        store
            .conn()
            .execute(
                "INSERT INTO credentials (name, blob) VALUES ('a', x'00')",
                [],
            )
            .unwrap();
        drop(store);

        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let n: i64 = store
            .conn()
            .query_row("SELECT count(*) FROM credentials", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1, "reopen must keep data");
        let mode: String = store
            .conn()
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
    }

    #[test]
    fn job_items_keep_their_rows_when_rolled_back_is_added() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..5] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 5).unwrap();
        conn.execute_batch(
            "INSERT INTO jobs (title) VALUES ('Update');
             INSERT INTO job_items (job_id, site_name, action, label, state, message)
             VALUES (1, 'MC A', '{}', 'Update X', 'done', 'Updated.');",
        )
        .unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        let c = store.conn();
        let row: (String, String) = c
            .query_row("SELECT label, message FROM job_items", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(row, ("Update X".into(), "Updated.".into()));
        c.execute("UPDATE job_items SET state = 'rolled_back'", [])
            .unwrap();
        assert!(c.execute("UPDATE job_items SET state = 'x'", []).is_err());
        c.execute("DELETE FROM jobs", []).unwrap();
        let n: i64 = c
            .query_row("SELECT count(*) FROM job_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 0, "items still go with their job");
    }

    #[test]
    fn uptime_history_from_version_11_stays_valid() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..11] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 11).unwrap();
        conn.execute_batch(
            "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
             INSERT INTO uptime (site_id, at, up, status, ms, error)
             VALUES (1, 100, 1, 200, 40, ''), (1, 400, 0, 503, 9, 'The home page answered 503.');",
        )
        .unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let rows: Vec<(i64, bool, u16, Option<i64>)> = store
            .conn()
            .prepare("SELECT at, up, status, failed_at FROM uptime ORDER BY at")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(rows, [(100, true, 200, None), (400, false, 503, None)]);
    }

    #[test]
    fn version_14_gets_alerts_and_when_each_date_was_last_read() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 14, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x'),
                     (2, 'https://b.test', 'B', 'basic', 'x');
                 INSERT INTO uptime (site_id, at, up, status, ms) VALUES (1, 100, 1, 200, 40), (1, 400, 0, 0, 9);
                 INSERT INTO monitors (site_id, cert_expires, domain, domain_expires, domain_note, domain_at)
                 VALUES (1, 900, 'a.test', 950, '', 90), (2, 900, 'b.test', 950, 'The domain registry didn''t answer.', 90);",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let seen: Vec<(Option<i64>, Option<i64>)> = c
            .prepare("SELECT cert_seen_at, domain_seen_at FROM monitors ORDER BY site_id")
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(seen, [(Some(100), Some(90)), (None, None)]);
        let add = "INSERT INTO alerts (key, kind, site_id, severity, title) VALUES ('k', 'later', 1, 'info', 't')";
        c.execute(add, []).unwrap();
        assert!(c.execute(add, []).is_err(), "one open alert per problem");
        c.execute("UPDATE alerts SET resolved_at = 1", []).unwrap();
        c.execute(add, []).unwrap();
        c.execute("DELETE FROM sites WHERE id = 1", []).unwrap();
        let left: i64 = c
            .query_row("SELECT count(*) FROM alerts", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[test]
    fn version_15_knows_its_scans_said_nothing_about_wordpress() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 15, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
                 INSERT INTO security (site_id, checked_at, report) VALUES (1, 50, '{}');
                 INSERT INTO security_scans (site_id, at, missed) VALUES (1, 50, 0);
                 INSERT INTO security_found (site_id, kind, item, name, title, installed, found_at)
                 VALUES (1, 'plugin', 'a/a.php', 'A', 'Hole', '1.0', 50);",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let open = crate::history::open_problems(c, None).unwrap();
        assert_eq!(
            (open.len(), open[0].what.count, open[0].what.urgent),
            (1, 1, false)
        );
        assert_eq!(
            crate::history::scans(c, 1, 0, 99)
                .unwrap()
                .without_wordpress,
            1
        );
        let waiting: i64 = c
            .query_row(
                "SELECT count(*) FROM security WHERE wordpress = 0",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(waiting, 1);
    }

    #[test]
    fn jobs_from_version_12_keep_their_rows_ids_and_links() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..12] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 12).unwrap();
        conn.execute_batch(
            "INSERT INTO sites (id, url, name, mode, api_url) VALUES (4, 'https://a.test', 'A', 'basic', 'x');
             INSERT INTO jobs (id, title) VALUES (7, 'Update'), (8, 'Other');
             INSERT INTO job_items (id, job_id, site_id, site_name, action, label, from_version, to_version, state, message)
             VALUES (31, 7, 4, 'A', '{\"do\":\"update_core\"}', 'Update WordPress', '7.1', '7.2', 'rolled_back', 'm'),
                    (33, 8, NULL, 'Gone', '{}', 'Update X', NULL, NULL, 'waiting', '');",
        )
        .unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        type Row = (i64, i64, Option<i64>, String, Option<String>, String);
        let rows: Vec<Row> = c
            .prepare(
                "SELECT id, job_id, site_id, label, to_version, state FROM job_items ORDER BY id",
            )
            .unwrap()
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            rows,
            [
                (
                    31,
                    7,
                    Some(4),
                    "Update WordPress".into(),
                    Some("7.2".into()),
                    "rolled_back".into()
                ),
                (33, 8, None, "Update X".into(), None, "waiting".into()),
            ]
        );
        let pages: String = c
            .query_row("SELECT check_pages FROM sites", [], |r| r.get(0))
            .unwrap();
        assert_eq!(pages, "[]");
        c.execute("UPDATE job_items SET state = 'skipped' WHERE id = 33", [])
            .unwrap();
        // The links still hold: a removed site leaves the record, a removed job takes its items.
        c.execute("DELETE FROM sites", []).unwrap();
        let left: Option<i64> = c
            .query_row("SELECT site_id FROM job_items WHERE id = 31", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(left, None);
        c.execute("DELETE FROM jobs WHERE id = 7", []).unwrap();
        let n: i64 = c
            .query_row("SELECT count(*) FROM job_items", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 1);
        assert!(c.execute("INSERT INTO job_items (job_id, site_name, action, label) VALUES (99, 'x', '{}', 'x')", []).is_err());
    }

    #[test]
    fn history_from_version_13_is_kept_for_reports() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let conn = Connection::open(&path).unwrap();
        for sql in &MIGRATIONS[..13] {
            conn.execute_batch(sql).unwrap();
        }
        conn.pragma_update(None, "user_version", 13).unwrap();
        // Noon, 40 days ago: in one day whatever the time zone, and still kept.
        let t: i64 = conn
            .query_row(
                "SELECT unixepoch('now', '-40 days', 'start of day') + 43200",
                [],
                |r| r.get(0),
            )
            .unwrap();
        conn.execute_batch(&format!(
            r#"INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x'), (2, 'https://b.test', 'B', 'basic', 'x');
             INSERT INTO uptime (site_id, at, up, status, ms, error, failed_at)
             VALUES (1, {t}, 1, 200, 40, '', NULL), (1, {t} + 300, 0, 503, 9, 'It broke.', {t} + 240), (1, {t} + 600, 1, 200, 60, '', NULL);
             INSERT INTO jobs (id, title, finished_at) VALUES (7, 'Update', 5000);
             INSERT INTO job_items (job_id, site_id, site_name, action, label, state)
             VALUES (7, 1, 'A', '{{}}', 'x', 'done'), (7, 1, 'A', '{{}}', 'x', 'skipped');
             INSERT INTO security VALUES (1, {t} - 100, '{{"vulnerabilities":[{{"kind":"plugin","id":"a/a.php","name":"A","installed":"1.0","title":"Hole","severity":null,"fixed_in":"1.1","link":null}}]}}'),
             (2, {t}, 'damaged');
             INSERT INTO clients (id, name) VALUES (3, 'C');"#
        ))
        .unwrap();
        drop(conn);
        let store = Store::open(&path).unwrap();
        let c = store.conn();
        use crate::history;
        let d = history::downs(c, 1, 0, t + 9999).unwrap();
        assert_eq!(
            (d[0].started, d[0].ended, d[0].reason.as_str()),
            (t + 240, Some(t + 600), "It broke.")
        );
        history::close_days(c, 1).unwrap();
        let day: (i64, i64, i64) = c
            .query_row(
                "SELECT sum(checks), sum(up), sum(ms) FROM site_days",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(day, (3, 2, 100));
        let f = history::found(c, 1, 0, t + 9999).unwrap();
        assert_eq!((f.len(), f[0].is_new, f[0].found_at), (1, false, t - 100));
        let done: Vec<Option<i64>> = c
            .prepare("SELECT done_at FROM job_items ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(done, [Some(5000), None]);
        let chosen: String = c
            .query_row("SELECT report FROM clients", [], |r| r.get(0))
            .unwrap();
        assert_eq!(chosen, "{}");
    }

    #[test]
    fn newer_database_is_refused_and_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        let conn = Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
            .unwrap();
        drop(conn);
        let before = std::fs::read(&path).unwrap();

        let err = Store::open(&path).err().unwrap();
        assert!(matches!(err, StoreError::TooNew { .. }), "{err}");
        assert!(err.to_string().contains("Update the app"));
        assert!(std::fs::read(&path).unwrap() == before, "it was written to");
        assert!(!copy_of(&path).exists());
    }

    #[test]
    fn version_23_keeps_its_jobs_and_has_no_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 23, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
                 INSERT INTO jobs (id, title, finished_at, backup) VALUES (5, 'Update 2 plugins', 77, 'day');
                 INSERT INTO job_items (id, job_id, site_id, site_name, action, label, state, message)
                 VALUES (9, 5, 1, 'A', '{\"do\":\"update_core\"}', 'Update WordPress', 'done', 'Updated.');",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let row: String = c
            .query_row(
                "SELECT concat_ws('|', j.id, title, finished_at, backup, ifnull(pictures, '-'), i.id, i.state, i.message)
                 FROM jobs j JOIN job_items i ON i.job_id = j.id",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(row, "5|Update 2 plugins|77|day|-|9|done|Updated.");
        let count = || -> i64 {
            c.query_row("SELECT count(*) FROM pictures", [], |r| r.get(0))
                .unwrap()
        };
        assert_eq!(count(), 0);
        // One row for a page of a site in a job.
        let add = "INSERT INTO pictures (job_id, site_id, path) VALUES (5, 1, '/')";
        c.execute(add, []).unwrap();
        assert!(c.execute(add, []).is_err());
        c.execute("DELETE FROM sites", []).unwrap();
        assert_eq!(count(), 0);
    }

    #[test]
    fn version_22_keeps_its_reports_and_has_no_schedule() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 22, |c| {
            c.execute_batch(
                "INSERT INTO clients (id, name, email) VALUES (1, 'Corner Bakery', 'a@b.test');
                 INSERT INTO sites (id, url, name, mode, api_url, client_id) VALUES (1, 'https://a.test', 'A', 'basic', 'x', 1);
                 INSERT INTO reports (id, client_id, client_name, month, made_at, pdf, html, ask, figures)
                 VALUES (5, 1, 'Corner Bakery', '2026-10', 77, '/r.pdf', '/r.html', '{}', '[]');",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let row: String = c
            .query_row(
                "SELECT concat_ws('|', id, client_name, month, pdf, made_at, ifnull(sent_at, '-'), sent_to) FROM reports",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(row, "5|Corner Bakery|2026-10|/r.pdf|77|-|");
        let count = |sql: &str| -> i64 { c.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM report_schedules"), 0);
        // One row for a client and month, whoever writes it.
        let add = "INSERT INTO report_runs (client_id, month, state, report_id) VALUES (1, '2026-10', 'ready', 5)";
        c.execute(add, []).unwrap();
        assert!(c.execute(add, []).is_err());
        c.execute("DELETE FROM clients", []).unwrap();
        assert_eq!(count("SELECT count(*) FROM report_runs"), 0);
        assert_eq!(count("SELECT count(*) FROM reports"), 1);
    }

    #[test]
    fn nothing_is_said_of_the_caches_of_older_restores() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 25, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x');
                 INSERT INTO restores (id, backup_at, site_id, what, work, started_at, switched_at, state, message)
                 VALUES (3, 10, 1, 'everything', 'w', 20, 30, 'kept', 'said');",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let row: String = c
            .query_row(
                "SELECT concat_ws('|', id, work, switched_at, state, message, cache) FROM restores",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(row, "3|w|30|kept|said|");
        c.execute("UPDATE restores SET cache = 'failed'", [])
            .unwrap();
        assert!(c.execute("UPDATE restores SET cache = 'else'", []).is_err());
    }

    #[test]
    fn restores_of_an_older_app_stay_as_they_were() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("monks.db");
        old_version(&path, 21, |c| {
            c.execute_batch(
                "INSERT INTO sites (id, url, name, mode, api_url) VALUES (1, 'https://a.test', 'A', 'basic', 'x'),
                     (2, 'https://b.test', 'B', 'basic', 'x');
                 INSERT INTO restores (id, backup_at, site_id, what, config, work, step, state, address, expires_at, started_at,
                                       switched_at, ended_at, well, reach, message)
                 VALUES (4, 10, 1, 'files', 1, 'w', 'check', 'ready', 'https://a.test/x.php', 99, 20, 30, NULL, 1, 0, 'said'),
                        (7, 11, 1, 'database', 0, 'v', 'discard', 'undone', '', 0, 21, 31, 41, 0, 1, '');",
            )
            .unwrap();
        });
        let store = Store::open(&path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let c = store.conn();
        let row = |id: i64| -> String {
            let sql = "SELECT concat_ws('|', backup_at, site_id, what, config, work, step, state, address, expires_at, started_at,
                              switched_at, ifnull(ended_at, '-'), well, reach, message, waits, hand, cache) FROM restores WHERE id = ?1";
            c.query_row(sql, [id], |r| r.get(0)).unwrap()
        };
        assert_eq!(
            row(4),
            "10|1|files|1|w|check|ready|https://a.test/x.php|99|20|30|-|1|0|said|||"
        );
        assert_eq!(
            row(7),
            "11|1|database|0|v|discard|undone||0|21|31|41|0|1||||"
        );
        let add = |site: i64, state: &str, waits: &str| {
            c.execute(
                "INSERT INTO restores (backup_at, site_id, what, work, started_at, state, waits) VALUES (1, ?1, 'files', 'x', 1, ?2, ?3)",
                rusqlite::params![site, state, waits],
            )
        };
        assert!(
            add(1, "waiting", "upload").is_err(),
            "one open one for a site"
        );
        assert!(add(2, "waiting", "else").is_err());
        add(2, "waiting", "upload").unwrap();
        assert_eq!(c.last_insert_rowid(), 8, "no number is used twice");
        c.execute("DELETE FROM sites WHERE id = 2", []).unwrap();
        let left: i64 = c
            .query_row("SELECT count(*) FROM restores", [], |r| r.get(0))
            .unwrap();
        assert_eq!(left, 2, "they go with their site");
    }
}
