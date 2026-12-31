// SPDX-License-Identifier: GPL-3.0-or-later
//! What a backup doesn't hold, in words. The site says it in codes; nothing it names is dropped.

use serde::{Deserialize, Serialize};

use super::leave::Rules;
use super::store::{List, Missing};
use crate::alerts::count;

/// The most names a note carries; the list on the disk has them all.
const NAMES: usize = 100;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// The site can't be rebuilt from it alone.
    Bad,
    /// Something of the site isn't in it, or may not be.
    Miss,
    /// Good to know.
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub level: Level,
    pub title: String,
    pub why: String,
    pub names: Vec<String>,
    /// How many more there are.
    pub more: usize,
}

/// Why the site leaves something out, or can't give it. The last ones are this app's own.
const WORDS: &[(&str, Level, &str, &str)] = {
    use Level::{Bad, Info, Miss};
    &[
        (
            "cache",
            Info,
            "Caches",
            "The site makes them again by itself.",
        ),
        (
            "temporary",
            Info,
            "Temporary files",
            "Left over from updates and uploads. Nothing on the site needs them.",
        ),
        (
            "other_backups",
            Info,
            "Backups made by other plugins",
            "They can be as big as the site itself. They stay where that plugin put them.",
        ),
        (
            "node_modules",
            Info,
            "Developer folders (node_modules)",
            "The site doesn't need them to run.",
        ),
        (
            "git",
            Info,
            "Version history (.git)",
            "The site doesn't need it to run.",
        ),
        (
            "kept_versions",
            Info,
            "Earlier versions of plugins and themes",
            "WP Sites HQ keeps them on the site for 14 days after an update.",
        ),
        (
            "restore",
            Info,
            "Files of a restore",
            "They are only needed while a restore runs.",
        ),
        (
            "log",
            Info,
            "Error logs",
            "The site doesn't need them to run.",
        ),
        (
            "other_site",
            Info,
            "Other websites in this site's folder",
            "They are sites of their own. Add them to WP Sites HQ to back them up.",
        ),
        (
            "link",
            Miss,
            "Links to other places",
            "What a link points to is not in the backup.",
        ),
        (
            "not_a_file",
            Info,
            "Special files",
            "They hold nothing that can be copied.",
        ),
        (
            "unreadable",
            Miss,
            "Files the site couldn't read",
            "The web server isn't allowed to read them. The host can change that.",
        ),
        (
            "elsewhere",
            Miss,
            "Folders outside WordPress",
            "Only a setting or a plugin names them, so the site doesn't hand them out. If they hold uploads, copy them yourself.",
        ),
        (
            "not_found",
            Miss,
            "Folders that aren't there",
            "The site's settings name them, but they don't exist.",
        ),
        (
            "other_prefix",
            Info,
            "Tables of other software",
            "Their names don't start as this site's tables do.",
        ),
        (
            "view",
            Miss,
            "Database views",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "sequence",
            Miss,
            "Database sequences",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "trigger",
            Miss,
            "Database triggers",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "procedure",
            Miss,
            "Database procedures",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "function",
            Miss,
            "Database functions",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "event",
            Miss,
            "Database events",
            "They can't be saved yet. The plugin that made them can make them again.",
        ),
        (
            "sign_ins",
            Info,
            "Sign-ins of connected apps",
            "Left out on purpose, so a backup can't be used to sign in.",
        ),
        (
            "shared_users",
            Miss,
            "The table with the users",
            "Other sites use the same one, so it isn't this site's alone.",
        ),
        (
            "other_database",
            Miss,
            "The table with the users",
            "It is in another database, which the site doesn't hand out.",
        ),
        // Read, but not at one moment.
        (
            "moving",
            Miss,
            "Files that changed while they were copied",
            "They were read three times and changed each time, so they are kept as they were last read.",
        ),
        (
            "counted",
            Miss,
            "Tables without a key",
            "Rows that came or went while the table was read can be missing, or be in it twice.",
        ),
        (
            "counted_once",
            Info,
            "Tables without a key",
            "They were read in one go, so every row is in it.",
        ),
        (
            "no_snapshot",
            Miss,
            "Tables of an old kind",
            "Rows that changed while the table was read may be of different moments.",
        ),
        (
            "vanished",
            Info,
            "Files that were deleted during the backup",
            "They were there when it began.",
        ),
        (
            "table_gone",
            Info,
            "Tables that were deleted during the backup",
            "They were there when it began.",
        ),
        // Without these it isn't a whole backup.
        (
            "needed",
            Bad,
            "Missing: what every site needs",
            "Without it the site can't run.",
        ),
        (
            "table_changed",
            Bad,
            "Tables that kept changing",
            "Their columns changed each time they were read. Try again when no update runs.",
        ),
        (
            "table_unreadable",
            Bad,
            "Tables the database couldn't read",
            "They may be damaged. The host can repair them.",
        ),
        (
            "table_timeout",
            Bad,
            "Tables that took too long to read",
            "The database stopped the question each time. Try again at a quieter time.",
        ),
        (
            "table_too_large",
            Bad,
            "Tables with a row that is too large",
            "One row needs more memory than the site has. The host can raise PHP's memory limit.",
        ),
        (
            "table_line_break",
            Bad,
            "Tables with a line break in a name",
            "The table or a column has a name that can't be saved safely.",
        ),
        (
            "table_refused",
            Bad,
            "Tables the site didn't hand out",
            "It said they aren't its own.",
        ),
        (
            "table_other",
            Bad,
            "Tables that couldn't be read",
            "The site gave a reason WP Sites HQ doesn't know.",
        ),
    ]
};

pub(super) fn name_of(path: &str) -> String {
    use base64::Engine;
    let raw = path.strip_prefix("b64:");
    let raw = raw.and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok());
    let name = match raw {
        Some(b) => String::from_utf8_lossy(&b).into_owned(),
        None => path.to_owned(),
    };
    let name: String = readable(&name).chars().take(300).collect();
    if name.is_empty() {
        "The whole folder".into()
    } else {
        name
    }
}

/// Shown to a person: no line breaks or tricks with the writing direction.
pub(super) fn readable(name: &str) -> String {
    let plain = |c: char| match c {
        c if c.is_control() => ' ',
        '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => ' ',
        c => c,
    };
    name.chars().map(plain).collect()
}

/// The same reasons together, the worst first.
pub fn grouped(missing: &[Missing]) -> Vec<Note> {
    let mut out: Vec<(&str, Note)> = vec![];
    for m in missing {
        let at = out
            .iter()
            .position(|(why, _)| *why == m.why)
            .unwrap_or_else(|| {
                let (level, title, why) = match WORDS.iter().find(|w| w.0 == m.why) {
                    Some(w) => (w.1, w.2.to_owned(), w.3.to_owned()),
                    None => {
                        let why =
                            format!("The site's reason: {}.", name_of(&m.why).replace('_', " "));
                        (Level::Miss, "Left out by the site".to_owned(), why)
                    }
                };
                let (names, more) = (vec![], 0);
                out.push((
                    &m.why,
                    Note {
                        level,
                        title,
                        why,
                        names,
                        more,
                    },
                ));
                out.len() - 1
            });
        let note = &mut out[at].1;
        let name = name_of(&m.path);
        if note.names.contains(&name) {
        } else if note.names.len() < NAMES {
            note.names.push(name);
        } else {
            note.more += 1;
        }
    }
    let mut out: Vec<Note> = out.into_iter().map(|(_, n)| n).collect();
    out.sort_by_key(|n| n.level);
    out
}

fn says(what: &str, path: &str, why: &str) -> Missing {
    Missing {
        what: what.into(),
        root: None,
        path: path.into(),
        why: why.into(),
    }
}

/// What a person's own lists left out, and what of them did nothing on this site.
fn of_lists(list: &List) -> Vec<Note> {
    let rules = Rules::of(&list.leave_out, &[&list.layout], &list.roots);
    let mut out = vec![];
    if !list.left.is_empty() {
        let left = list.left.iter().map(|f| (&*f.root, &*f.path, f.size));
        let left = rules.count(left);
        let said = |files, bytes| {
            let files = count(files as usize, "file");
            format!("{files}, {}", super::run::bytes_text(bytes))
        };
        let by = left.by.iter().take(NAMES);
        out.push(Note {
            level: Level::Miss,
            title: format!("Left out by your lists: {}", said(left.files, left.bytes)),
            why: "They can't come back from this backup. A restore leaves those that are on the site then where they are.".into(),
            names: by
                .map(|b| format!("{}: {}", b.name, said(b.files, b.bytes)))
                .collect(),
            more: left.by.len().saturating_sub(NAMES),
        });
    }
    if !rules.refused.is_empty() {
        let names = rules.refused.iter().map(|f| name_of(f)).collect();
        out.push(Note {
            level: Level::Info,
            title: "On your list, but in every backup".into(),
            why: "On this site WordPress, the plugins or the themes are in it, and no site runs without them.".into(),
            names,
            more: 0,
        });
    }
    out
}

/// Everything there is to say about a finished list, on top of what the site named itself.
pub fn of_list(list: &List) -> Vec<Note> {
    let mut all = needed(list);
    for t in &list.tables {
        if let Some(e) = &t.error {
            let why = match e.as_str() {
                "changed" | "bad_position" => "table_changed",
                "unreadable" => "table_unreadable",
                "timeout" => "table_timeout",
                "row_too_large" => "table_too_large",
                "line_break_in_name" => "table_line_break",
                "not_allowed" => "table_refused",
                _ => "table_other",
            };
            all.push(says("table", &t.name, why));
        }
        // One answer is one moment, but only for a table that has snapshots.
        if !t.snapshot && t.rows > 0 {
            all.push(says("table", &t.name, "no_snapshot"));
        }
        if t.paged == "count" {
            let once = t.parts <= 1 && t.snapshot;
            all.push(says(
                "table",
                &t.name,
                if once { "counted_once" } else { "counted" },
            ));
        }
    }
    let moving = list.files.iter().filter(|f| f.moving);
    all.extend(moving.map(|f| says("file", &f.path, "moving")));
    all.extend(list.missing.iter().cloned());
    let mut out = grouped(&all);
    out.extend(of_lists(list));
    out.sort_by_key(|n| n.level);
    let from = list.tables.iter().map(|t| t.from).filter(|t| *t > 0).min();
    let to = list.tables.iter().map(|t| t.to).max();
    if let (Some(from), Some(to)) = (from, to)
        && to - from >= 60
    {
        let took = match (to - from) / 60 {
            1 => "1 minute".to_owned(),
            m if m < 120 => format!("{m} minutes"),
            m => format!("{} hours", m / 60),
        };
        out.push(Note {
            level: Level::Info,
            title: format!("The database was read over {took}"),
            why: "Orders placed in that time may be missing.".into(),
            names: vec![],
            more: 0,
        });
    }
    if list.odd_clock {
        out.push(Note {
            level: Level::Info,
            title: "This computer's clock and the site's were more than a day apart".into(),
            why: "The date of this backup may be wrong, so it isn't deleted by itself.".into(),
            names: vec![],
            more: 0,
        });
    }
    out
}

/// What no WordPress site runs without, and this list lacks.
fn needed(list: &List) -> Vec<Missing> {
    let mut out = vec![];
    if !list.files.iter().any(|f| f.path == "wp-config.php") {
        out.push(says("file", "wp-config.php", "needed"));
    }
    let theme = |p: &str| {
        let mut parts = p.rsplit('/');
        parts.next() == Some("style.css")
            && parts.next().is_some()
            && parts.next() == Some("themes")
    };
    if !list.files.iter().any(|f| theme(&f.path)) {
        out.push(says("file", "A theme", "needed"));
    }
    for t in [
        "options",
        "posts",
        "postmeta",
        "users",
        "usermeta",
        "terms",
        "term_taxonomy",
        "term_relationships",
        "comments",
        "commentmeta",
    ] {
        let own = format!("{}{t}", list.prefix);
        // A users table with a name of its own is one the site gives on purpose.
        let other = |n: &str| t.starts_with("user") && n.ends_with(t);
        if !list
            .tables
            .iter()
            .any(|x| x.name.eq_ignore_ascii_case(&own) || other(&x.name))
        {
            out.push(says("table", &own, "needed"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::store::{FileEntry, TableEntry};

    /// All the codes in the connector's `docs/CONNECTOR.md`.
    const CODES: &[&str] = &[
        "cache",
        "temporary",
        "other_backups",
        "node_modules",
        "git",
        "kept_versions",
        "restore",
        "log",
        "other_site",
        "link",
        "not_a_file",
        "unreadable",
        "elsewhere",
        "not_found",
        "other_prefix",
        "view",
        "sequence",
        "trigger",
        "procedure",
        "function",
        "event",
        "sign_ins",
        "shared_users",
        "other_database",
    ];

    fn whole() -> List {
        let file = |p: &str| FileEntry {
            path: p.into(),
            ..Default::default()
        };
        let table = |n: &str| TableEntry {
            name: format!("wp_{n}"),
            paged: "key".into(),
            snapshot: true,
            parts: 1,
            ..Default::default()
        };
        List {
            prefix: "wp_".into(),
            files: vec![file("wp-config.php"), file("wp-content/themes/x/style.css")],
            tables: [
                "options",
                "posts",
                "postmeta",
                "users",
                "usermeta",
                "terms",
                "term_taxonomy",
                "term_relationships",
                "comments",
                "commentmeta",
            ]
            .map(table)
            .into(),
            ..Default::default()
        }
    }

    #[test]
    fn every_reason_has_words_and_an_unknown_one_is_still_told() {
        for code in CODES {
            let n = &grouped(&[says("file", "x", code)])[0];
            assert!(n.title != "Left out by the site", "{code}");
        }
        let n = &grouped(&[says("file", "x", "new_reason")])[0];
        assert_eq!(
            (n.level, n.why.as_str()),
            (Level::Miss, "The site's reason: new reason.")
        );
        let many: Vec<_> = (0..250)
            .map(|i| says("file", &format!("f{i}"), "unreadable"))
            .collect();
        let n = &grouped(&many)[0];
        assert_eq!((n.names.len(), n.more), (100, 150));
    }

    #[test]
    fn a_whole_list_has_nothing_to_say_and_each_hole_does() {
        assert_eq!(of_list(&whole()), []);
        let level = |change: &dyn Fn(&mut List)| {
            let mut l = whole();
            change(&mut l);
            of_list(&l)
                .first()
                .map(|n| (n.level, n.names.first().cloned().unwrap_or_default()))
        };
        assert_eq!(
            level(&|l| drop(l.files.remove(0))),
            Some((Level::Bad, "wp-config.php".into()))
        );
        assert_eq!(
            level(&|l| drop(l.files.remove(1))),
            Some((Level::Bad, "A theme".into()))
        );
        assert_eq!(
            level(&|l| drop(l.tables.remove(3))),
            Some((Level::Bad, "wp_users".into()))
        );
        for e in [
            "changed",
            "unreadable",
            "timeout",
            "row_too_large",
            "line_break_in_name",
            "not_allowed",
            "new",
        ] {
            assert_eq!(
                level(&|l| l.tables[1].error = Some(e.into())),
                Some((Level::Bad, "wp_posts".into())),
                "{e}"
            );
        }
        assert_eq!(
            level(&|l| l.tables[1].paged = "count".into()).unwrap().0,
            Level::Info
        );
        assert_eq!(
            level(&|l| (l.tables[1].paged, l.tables[1].parts) = ("count".into(), 2)),
            Some((Level::Miss, "wp_posts".into()))
        );
        assert_eq!(
            level(&|l| (l.tables[1].snapshot, l.tables[1].rows) = (false, 2)),
            Some((Level::Miss, "wp_posts".into()))
        );
        assert_eq!(level(&|l| l.files[1].moving = true).unwrap().0, Level::Miss);
        let mut l = whole();
        (l.tables[0].from, l.tables[1].to) = (1000, 1250);
        assert_eq!(of_list(&l)[0].title, "The database was read over 4 minutes");
    }

    #[test]
    fn names_are_shown_as_words() {
        assert_eq!(name_of("b64:Y2Fm6Q=="), "caf\u{fffd}");
        assert_eq!(name_of("a\nb\u{202e}c"), "a b c");
    }
}
