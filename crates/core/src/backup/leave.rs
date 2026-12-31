// SPDX-License-Identifier: GPL-3.0-or-later
//! What a person has backups leave out: endings of file names, and folders.
//!
//! The site lists everything and the app sorts, so it works with a plugin of any age and nothing a site says makes the lists
//! wider. What every site needs can't be left out: a list that says so isn't taken, and on a site whose folders lie elsewhere
//! an entry that turns out to be one of these does nothing.
//!
//! A backup keeps the lists it was begun with. A restore goes by those, to know which files it doesn't bring back and so has
//! to leave alone.

use std::collections::HashMap;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::notes::name_of;
use super::store::LeftFile;
use crate::connect::{SiteError, plain};

/// Without these a site doesn't run, or not as it did: code, what a page is made of, and the rules of the server.
const NEEDED: [&str; 26] = [
    ".php",
    ".php3",
    ".php4",
    ".php5",
    ".php6",
    ".php7",
    ".php8",
    ".phtml",
    ".pht",
    ".phps",
    ".phar",
    ".inc",
    ".css",
    ".js",
    ".mjs",
    ".cjs",
    ".json",
    ".html",
    ".htm",
    ".twig",
    ".tpl",
    ".htaccess",
    ".htpasswd",
    ".ini",
    ".env",
    ".config",
];
const MOST_TYPES: usize = 50;
const MOST_FOLDERS: usize = 100;
const LONGEST_TYPE: usize = 30;
const LONGEST_FOLDER: usize = 1000;
/// The folders of a site that can lie elsewhere, and where they are when they don't.
const PLACES: [(&str, &str); 5] = [
    ("content", "wp-content"),
    ("uploads", "wp-content/uploads"),
    ("plugins", "wp-content/plugins"),
    ("mu-plugins", "wp-content/mu-plugins"),
    ("themes", "wp-content/themes"),
];
/// So many of the largest folders are offered.
const OFFERED: usize = 20;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct LeaveOut {
    /// `.zip`: the end of a file's name, in small letters.
    pub types: Vec<String>,
    /// Seen from the WordPress folder: `wp-content/uploads/old`. As a site names it, so `b64:…` when it isn't UTF-8.
    pub folders: Vec<String>,
}

/// A path as the site names it, as bytes: `b64:` ones too.
pub(super) fn raw(path: &str) -> Vec<u8> {
    path.strip_prefix("b64:")
        .and_then(|b| B64.decode(b).ok())
        .unwrap_or_else(|| path.as_bytes().to_vec())
}

pub(super) fn parent(path: &[u8]) -> &[u8] {
    &path[..path.iter().rposition(|b| *b == b'/').unwrap_or(0)]
}

/// What is left of a path below this folder. `None`: it isn't the folder or in it.
fn below<'a>(path: &'a [u8], folder: &[u8]) -> Option<&'a [u8]> {
    match path.strip_prefix(folder)? {
        rest if folder.is_empty() || rest.is_empty() => Some(rest),
        [b'/', rest @ ..] => Some(rest),
        _ => None,
    }
}

fn join(a: &[u8], b: &[u8]) -> Vec<u8> {
    match (a, b) {
        ([], x) | (x, []) => x.to_vec(),
        _ => [a, b"/", b].concat(),
    }
}

fn ends(path: &[u8], with: &str) -> bool {
    let name = path.rsplit(|b| *b == b'/').next().unwrap_or(path);
    name.len() >= with.len()
        && name[name.len() - with.len()..].eq_ignore_ascii_case(with.as_bytes())
}

/// A path below a root as a person knows it, wherever that root lies on the server.
pub(super) fn seen(root: &str, path: &[u8]) -> Vec<u8> {
    let at = match root {
        "wordpress" | "config" => String::new(),
        "content" => "wp-content".into(),
        r => format!("wp-content/{r}"),
    };
    join(at.as_bytes(), path)
}

/// `None`: there is nothing in it.
fn clean_type(typed: &str) -> Result<Option<String>, String> {
    let word = typed.trim().trim_start_matches('*').to_ascii_lowercase();
    if word.is_empty() && !typed.contains('*') {
        return Ok(None);
    }
    let word = match word.starts_with('.') {
        true => word,
        false => format!(".{word}"),
    };
    let odd = |c: char| c.is_whitespace() || c.is_control() || "/\\*?:\"<>|".contains(c);
    if word[1..].split('.').any(str::is_empty)
        || word.contains(odd)
        || word.chars().count() > LONGEST_TYPE
    {
        return Err(format!(
            "{} isn't the end of a file name. Type one like .zip or .mp4.",
            name_of(typed)
        ));
    }
    match NEEDED.iter().find(|n| word.ends_with(*n)) {
        Some(n) => Err(format!(
            "A site can't run without its {n} files, so backups always have them."
        )),
        None => Ok(Some(word)),
    }
}

/// `None`: there is nothing in it.
fn clean_folder(typed: &str) -> Result<Option<String>, String> {
    const EXAMPLE: &str =
        "Type it as it is seen from the WordPress folder, for example wp-content/uploads/videos.";
    let exact = typed.trim().strip_prefix("b64:").map(|b| B64.decode(b));
    let path = match exact {
        Some(Ok(bytes)) => bytes,
        Some(Err(_)) => return Err(format!("This isn't a folder. {EXAMPLE}")),
        None => {
            let word = typed.trim().replace('\\', "/");
            if word.is_empty() {
                return Ok(None);
            }
            if word.contains(['*', '?']) || word.contains(char::is_control) {
                return Err(format!(
                    "{} isn't one folder. Type its whole name, without * or ?.",
                    name_of(&word)
                ));
            }
            let parts = || word.split('/').filter(|p| !p.is_empty() && *p != ".");
            let drive = word.as_bytes().get(1) == Some(&b':');
            let first = parts().next().unwrap_or_default().to_ascii_lowercase();
            // One slash too many is only a slip, unless it leads through the server to the site.
            let server = word.starts_with('/')
                && (parts()
                    .skip(1)
                    .any(|p| p == "wp-content" || p == "public_html")
                    || [
                        "home",
                        "var",
                        "srv",
                        "usr",
                        "opt",
                        "mnt",
                        "media",
                        "etc",
                        "tmp",
                        "root",
                        "www",
                        "data",
                        "users",
                        "volumes",
                        "applications",
                        "customers",
                        "nas",
                    ]
                    .contains(&first.as_str()));
            if drive || server || word.starts_with('~') {
                return Err(format!(
                    "{} is a place on a server. {EXAMPLE}",
                    name_of(&word)
                ));
            }
            parts().collect::<Vec<_>>().join("/").into_bytes()
        }
    };
    let parts = || path.split(|b| *b == b'/');
    if parts().any(|p| p == b"..") {
        return Err(format!(
            "A folder outside of WordPress can't be left out. {EXAMPLE}"
        ));
    }
    if path.is_empty() || parts().any(|p| p.is_empty() || p == b"." || p.contains(&0)) {
        return Err(
            "This is the WordPress folder itself, and backups always have that. Choose a folder in it.".into(),
        );
    }
    let name = String::from_utf8_lossy(&path).to_ascii_lowercase();
    let first = name.split('/').next().unwrap_or_default();
    let shown = entry(&path);
    let shown = name_of(&shown);
    if matches!(first, "wp-admin" | "wp-includes") {
        return Err(format!(
            "{first} is WordPress itself, so backups always have it."
        ));
    }
    let whole = match PLACES.iter().find(|p| p.1 == name).map(|p| p.0) {
        Some("content") => Some(
            "Nearly everything of a site is in wp-content, so backups always have it. Choose a folder in it.",
        ),
        Some("plugins") => Some(
            "A site can't run without its plugins, so backups always have that folder. You can choose the folder of one plugin.",
        ),
        Some("mu-plugins") => Some(
            "A site can't run without its must-use plugins, so backups always have that folder. You can choose a folder in it.",
        ),
        Some("themes") => Some(
            "A site can't run without its theme, so backups always have that folder. You can choose the folder of one theme.",
        ),
        _ => None,
    };
    if let Some(m) = whole {
        return Err(m.into());
    }
    if NEEDED.iter().any(|n| ends(&path, n)) {
        return Err(format!(
            "{shown} is named like a file a site needs, so backups always have it. Choose a folder."
        ));
    }
    if path.len() > LONGEST_FOLDER {
        return Err(format!("The name of this folder is too long: {shown}"));
    }
    Ok(Some(entry(&path)))
}

/// A folder as the lists have it: `b64:…` when typing its name would mean another one.
pub(super) fn entry(path: &[u8]) -> String {
    let exact = || format!("b64:{}", B64.encode(path));
    match std::str::from_utf8(path) {
        Ok(p) if p.trim() != p || p.starts_with("b64:") || p.starts_with('~') => exact(),
        Ok(p) if p.contains(['\\', '*', '?']) || p.contains(char::is_control) => exact(),
        Ok(p) if p.as_bytes().get(1) == Some(&b':') => exact(),
        Ok(p) => p.into(),
        Err(_) => exact(),
    }
}

impl LeaveOut {
    /// What a person gets who never chose: in most cases a `.zip` in a site is another plugin's backup or export.
    pub(super) fn usual() -> Self {
        Self {
            types: vec![".zip".into()],
            folders: vec![],
        }
    }

    /// As it is kept: each once, in one way of writing. Says in one sentence why something can't be on it.
    pub(super) fn cleaned(&self) -> Result<Self, SiteError> {
        let each = |all: &[String], clean: fn(&str) -> Result<Option<String>, String>| {
            let mut out = vec![];
            for word in all {
                out.extend(clean(word).map_err(plain)?);
            }
            out.sort();
            out.dedup();
            Ok::<_, SiteError>(out)
        };
        let out = Self {
            types: each(&self.types, clean_type)?,
            folders: each(&self.folders, clean_folder)?,
        };
        if out.types.len() > MOST_TYPES || out.folders.len() > MOST_FOLDERS {
            return Err(plain(format!(
                "These are too many. A list can have {MOST_TYPES} types and {MOST_FOLDERS} folders."
            )));
        }
        Ok(out)
    }
}

pub(super) type At = (String, Vec<u8>);

/// Where a site's folders are, as its layout says. One of an older plugin says nothing: then they are where they always are.
struct Map<'a> {
    layout: &'a Value,
    roots: Vec<&'a str>,
}

impl Map<'_> {
    /// The way to a folder from the WordPress folder: `wp-content`, `../app`.
    fn way(&self, name: &str) -> Option<Vec<u8>> {
        let way = self.layout["folders"][name].as_str()?;
        let up = way.len() - way.trim_start_matches("../").len();
        Some([&way.as_bytes()[..up], &raw(&way[up..])].concat())
    }

    /// Its place as a listing says it: a root, and the way from there.
    fn place(&self, name: &str) -> At {
        if self.roots.contains(&name) {
            return (name.into(), vec![]);
        }
        let usual = PLACES.iter().find(|p| p.0 == name).map_or(name, |p| p.1);
        let Some(way) = self.way(name) else {
            return match self.roots.contains(&"content") && name != "content" {
                true => ("content".into(), name.into()),
                false => ("wordpress".into(), usual.into()),
            };
        };
        let others = self
            .roots
            .iter()
            .filter(|r| !matches!(**r, "wordpress" | "config"));
        let found = others
            .filter_map(|r| Some((r, self.way(r)?)))
            .find_map(|(r, at)| {
                let rest = below(&way, &at)?;
                Some(((*r).to_owned(), rest.to_vec()))
            });
        found.unwrap_or_else(|| match way.starts_with(b"..") || way.starts_with(b"/") {
            true => ("wordpress".into(), usual.into()),
            false => ("wordpress".into(), way),
        })
    }

    /// Every place a folder of the lists can be: as it is typed, and in the site's own folders wherever they lie.
    fn places(&self, folder: &[u8]) -> Vec<At> {
        let mut out = vec![("wordpress".to_owned(), folder.to_vec())];
        for (name, usual) in PLACES {
            if let Some(rest) = below(folder, usual.as_bytes()) {
                let (root, at) = self.place(name);
                out.push((root, join(&at, rest)));
            }
        }
        out
    }

    /// The folders no backup is without.
    fn needed(&self) -> Vec<At> {
        let own = ["content", "plugins", "mu-plugins", "themes"].map(|n| self.place(n));
        let wp = ["wp-admin", "wp-includes"].map(|n| ("wordpress".to_owned(), n.into()));
        own.into_iter().chain(wp).collect()
    }
}

/// Where one of a site's folders is by this layout, as a listing of these roots says it.
pub(super) fn place(layout: &Value, roots: &[&str], name: &str) -> At {
    let roots = roots.to_vec();
    Map { layout, roots }.place(name)
}

/// One of the lists, and what it left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct LeftBy {
    /// As it is in the lists.
    pub entry: String,
    /// For a person to read.
    pub name: String,
    pub files: u64,
    pub bytes: u64,
}

/// What the lists leave out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Left {
    pub files: u64,
    pub bytes: u64,
    /// The most bytes first. A file that is on both lists counts for its folder.
    pub by: Vec<LeftBy>,
}

/// A folder of the site that is in the backup and could be left out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct BigFolder {
    /// To put on the list.
    pub entry: String,
    pub name: String,
    pub files: u64,
    pub bytes: u64,
}

/// `.zip` files in the uploads of a site.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Zips {
    pub files: u64,
    pub bytes: u64,
}

/// The lists as they are on one site.
#[derive(Default)]
pub(super) struct Rules {
    lists: LeaveOut,
    /// By root and path: which of the folders.
    folders: HashMap<String, HashMap<Vec<u8>, usize>>,
    needed: Vec<At>,
    /// On this site it is a folder that no backup is without, so nothing of it is left out.
    pub(super) refused: Vec<String>,
}

impl Rules {
    /// `layouts`: a site may have been laid out in another way on the day of the backup.
    pub(super) fn of(lists: &LeaveOut, layouts: &[&Value], roots: &Value) -> Self {
        let mut out = Self {
            lists: lists.clone(),
            ..Default::default()
        };
        let roots = super::run::rows(roots).filter_map(|r| r["id"].as_str());
        let roots: Vec<&str> = roots.collect();
        for layout in layouts {
            let map = Map {
                layout,
                roots: roots.clone(),
            };
            out.needed.extend(map.needed());
            for (n, folder) in lists.folders.iter().enumerate() {
                let at = map.places(&raw(folder));
                if at.iter().any(|(r, p)| out.is_needed(r, p)) {
                    if !out.refused.contains(folder) {
                        out.refused.push(folder.clone());
                    }
                    continue;
                }
                for (root, path) in at {
                    out.folders
                        .entry(root)
                        .or_default()
                        .entry(path)
                        .or_insert(n);
                }
            }
        }
        out
    }

    pub(super) fn is_empty(&self) -> bool {
        self.lists.types.is_empty() && self.folders.is_empty()
    }

    /// Whether this is one of the folders every backup has, or above one of them. On some servers `Plugins` is `plugins`.
    fn is_needed(&self, root: &str, path: &[u8]) -> bool {
        let path = path.to_ascii_lowercase();
        self.needed.iter().any(|(r, p)| {
            let p = p.to_ascii_lowercase();
            let wp = p == b"wp-admin" || p == b"wp-includes";
            r == root && (below(&p, &path).is_some() || (wp && below(&path, &p).is_some()))
        })
    }

    /// The folder of the lists that this path is, or is in.
    pub(super) fn folder(&self, root: &str, path: &[u8]) -> Option<&str> {
        let folders = self.folders.get(root)?;
        let mut p = path;
        loop {
            if let Some(n) = folders.get(p) {
                return Some(&self.lists.folders[*n]);
            }
            if p.is_empty() {
                return None;
            }
            p = parent(p);
        }
    }

    /// What of the lists leaves this file out. One that is only called `.zip` is one of the `.zip` files.
    pub(super) fn why(&self, root: &str, path: &[u8]) -> Option<&str> {
        self.folder(root, path).or_else(|| {
            let types = self.lists.types.iter();
            types.map(String::as_str).find(|t| ends(path, t))
        })
    }

    /// Whether a folder can have something in it that they leave out.
    pub(super) fn could(&self, root: &str, path: &[u8]) -> bool {
        !self.lists.types.is_empty()
            || self.folder(root, path).is_some()
            || (self.folders.get(root)).is_some_and(|f| f.keys().any(|k| below(k, path).is_some()))
    }

    /// `files`: root, path and size of what they leave out.
    pub(super) fn count<'a>(&self, files: impl Iterator<Item = (&'a str, &'a str, u64)>) -> Left {
        let mut by: HashMap<&str, (u64, u64)> = HashMap::new();
        let mut out = Left::default();
        for (root, path, size) in files {
            out.files += 1;
            out.bytes += size;
            let n = by
                .entry(self.why(root, &raw(path)).unwrap_or_default())
                .or_default();
            *n = (n.0 + 1, n.1 + size);
        }
        let all = by.into_iter().filter(|(entry, _)| !entry.is_empty());
        let all = all.map(|(entry, (files, bytes))| LeftBy {
            entry: entry.into(),
            name: name_of(entry),
            files,
            bytes,
        });
        out.by = all.collect();
        out.by
            .sort_by(|a, b| (b.bytes, &a.entry).cmp(&(a.bytes, &b.entry)));
        out
    }

    /// The folders with the most in them, of these files.
    pub(super) fn biggest<'a>(
        &self,
        files: impl Iterator<Item = (&'a str, &'a str, u64)>,
    ) -> Vec<BigFolder> {
        let mut all: HashMap<&str, HashMap<Vec<u8>, (u64, u64)>> = HashMap::new();
        for (root, path, size) in files {
            let of = all.entry(root).or_default();
            let path = raw(path);
            let mut p = parent(&path);
            loop {
                match of.get_mut(p) {
                    Some(n) => *n = (n.0 + 1, n.1 + size),
                    None => _ = of.insert(p.to_vec(), (1, size)),
                }
                if p.is_empty() {
                    break;
                }
                p = parent(p);
            }
        }
        let may = |root: &str, path: &[u8]| {
            let entry = entry(&seen(root, path));
            !self.is_needed(root, path) && matches!(clean_folder(&entry), Ok(Some(_)))
        };
        let mut found: Vec<(u64, &str, &[u8], u64)> = vec![];
        for (root, of) in &all {
            for (path, n) in of {
                // Nothing but one folder in it: that one says no more.
                let same = !path.is_empty() && of[parent(path)] == *n && may(root, parent(path));
                if n.1 > 0 && !same && may(root, path) {
                    found.push((n.1, root, path, n.0));
                }
            }
        }
        found.sort_by(|a, b| (b.0, a.1, a.2).cmp(&(a.0, b.1, b.2)));
        let first = found.into_iter().take(OFFERED);
        first
            .map(|(bytes, root, path, files)| {
                let entry = entry(&seen(root, path));
                BigFolder {
                    name: name_of(&entry),
                    entry,
                    files,
                    bytes,
                }
            })
            .collect()
    }

    /// The `.zip` files in the site's uploads, but for those in a folder that is left out: taking `.zip` off the lists brings
    /// these into the backup.
    pub(super) fn zips<'a>(
        &self,
        files: impl Iterator<Item = (&'a str, &'a str, u64)>,
        layout: &Value,
        roots: &Value,
    ) -> Zips {
        let uploads = LeaveOut {
            types: vec![],
            folders: vec!["wp-content/uploads".into()],
        };
        let uploads = Self::of(&uploads, &[layout], roots);
        let mut out = Zips::default();
        for (root, path, size) in files {
            let path = raw(path);
            let there = ends(&path, ".zip") && uploads.folder(root, &path).is_some();
            if there && self.folder(root, &path).is_none() {
                (out.files, out.bytes) = (out.files + 1, out.bytes + size);
            }
        }
        out
    }
}

impl LeftFile {
    /// As a person knows it.
    pub(super) fn seen(&self) -> String {
        let path = seen(&self.root, &raw(&self.path));
        super::notes::readable(&String::from_utf8_lossy(&path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lists(types: &[&str], folders: &[&str]) -> LeaveOut {
        let all = |w: &[&str]| w.iter().map(|w| (*w).to_owned()).collect();
        LeaveOut {
            types: all(types),
            folders: all(folders),
        }
    }

    fn rules(types: &[&str], folders: &[&str]) -> Rules {
        let lists = lists(types, folders).cleaned().unwrap();
        Rules::of(&lists, &[&Value::Null], &json!([{ "id": "wordpress" }]))
    }

    fn no(types: &[&str], folders: &[&str]) -> String {
        lists(types, folders).cleaned().unwrap_err().to_string()
    }

    #[test]
    fn a_type_is_understood_however_it_is_typed() {
        let typed = ["zip", ".zip", "*.zip", ".ZIP", " *.Zip ", "", "  "];
        assert_eq!(lists(&typed, &[]).cleaned().unwrap().types, [".zip"]);
        let more = lists(&["tar.gz", ".MP4"], &[]).cleaned().unwrap();
        assert_eq!(more.types, [".mp4", ".tar.gz"]);
        for odd in [
            ".", "*", "*.*", "a/b", "a\\b", "z?p", "a b", "zip.", "..zip", "a..b", "a\nb", "c:zip",
        ] {
            assert!(
                no(&[odd], &[]).contains("isn't the end of a file name"),
                "{odd}"
            );
        }
        assert!(no(&[&"x".repeat(31)], &[]).contains("isn't the end"));
        let many: Vec<String> = (0..=MOST_TYPES).map(|n| format!("t{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(no(&many, &[]).contains("too many"));
    }

    #[test]
    fn what_a_site_runs_on_is_never_a_type() {
        for t in [
            "php",
            "*.PHP",
            ".php5",
            ".phtml",
            ".phar",
            ".inc",
            "css",
            ".js",
            ".min.js",
            "json",
            ".htaccess",
            ".user.ini",
            "ini",
            ".html",
            ".env",
            "web.config",
            ".tar.php",
        ] {
            assert!(no(&[t], &[]).contains("can't run without"), "{t}");
        }
    }

    #[test]
    fn a_type_is_the_end_of_a_files_name() {
        let r = rules(&["zip", "tar.gz"], &[]);
        let is = |p: &str| r.why("wordpress", &raw(p)).is_some();
        for p in [
            "a.zip",
            "wp-content/uploads/A.ZIP",
            ".zip",
            "x/.Zip",
            "b.tar.gz",
            "zip.zip",
            "b64:Y2Fm6S56aXA=",
        ] {
            assert!(is(p), "{p}");
        }
        for p in [
            "zip",
            "a.zip.txt",
            "x.zip/a.txt",
            "azip",
            "b.gz",
            "a.zip ",
            "b64:Y2Fm6Q==",
        ] {
            assert!(!is(p), "{p}");
        }
        assert!(
            is("x.zip/b.zip"),
            "a folder called so is judged file by file"
        );
    }

    #[test]
    fn a_folder_is_understood_however_it_is_typed() {
        for typed in [
            "wp-content/uploads/old",
            "/wp-content/uploads/old/",
            "./wp-content//uploads/./old",
            "wp-content\\uploads\\old",
            "\\wp-content\\uploads\\old\\",
            "  wp-content/uploads/old ",
            "b64:d3AtY29udGVudC91cGxvYWRzL29sZA==",
        ] {
            let l = lists(&[], &[typed]).cleaned().unwrap();
            assert_eq!(l.folders, ["wp-content/uploads/old"], "{typed}");
        }
        // Not UTF-8, and what would mean another folder when it is typed.
        for name in [
            &b"wp-content/uploads/caf\xe9"[..],
            b"a\\b",
            b" a",
            b"c:x",
            b"a*",
        ] {
            let exact = entry(name);
            assert!(exact.starts_with("b64:"));
            assert_eq!(lists(&[], &[&exact]).cleaned().unwrap().folders, [exact]);
        }
        assert!(lists(&[], &["", " "]).cleaned().unwrap() == LeaveOut::default());
        let many: Vec<String> = (0..=MOST_FOLDERS).map(|n| format!("t{n}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(no(&[], &many).contains("too many"));
        assert!(no(&[], &[&"x".repeat(LONGEST_FOLDER + 1)]).contains("too long"));
    }

    #[test]
    fn a_folder_every_site_needs_or_outside_of_it_is_refused() {
        for (typed, says) in [
            ("../other", "outside of WordPress"),
            ("wp-content/../..", "outside of WordPress"),
            ("wp-content\\..\\x", "outside of WordPress"),
            ("C:\\sites\\shop", "a place on a server"),
            ("c:/x", "a place on a server"),
            ("/var/www/html/wp-content/uploads", "a place on a server"),
            ("/home/me/public_html/x", "a place on a server"),
            ("/shop/wp-content/x", "a place on a server"),
            ("~/x", "a place on a server"),
            ("/", "the WordPress folder itself"),
            (".", "the WordPress folder itself"),
            ("b64:", "the WordPress folder itself"),
            ("b64:/", "isn't a folder"),
            ("b64:Li4veA==", "outside of WordPress"),
            ("wp-content/*", "isn't one folder"),
            ("wp-admin", "is WordPress itself"),
            ("WP-Includes/js", "is WordPress itself"),
            ("wp-content", "Nearly everything"),
            ("/wp-content/", "Nearly everything"),
            ("b64:d3AtY29udGVudA==", "Nearly everything"),
            ("wp-content/plugins", "without its plugins"),
            ("WP-Content/Plugins", "without its plugins"),
            ("wp-content/mu-plugins", "must-use plugins"),
            ("wp-content/themes/", "without its theme"),
            ("wp-config.php", "a file a site needs"),
            (".htaccess", "a file a site needs"),
            ("wp-content/advanced-cache.php", "a file a site needs"),
        ] {
            let said = no(&[], &[typed]);
            assert!(said.contains(says), "{typed}: {said}");
        }
        for fine in [
            "wp-content/uploads",
            "wp-content/plugins/one",
            "wp-content/themes/one",
            "wp-content/mu-plugins/one",
            "wp-content/plugins-old",
            "wp-adminer",
            "shop",
        ] {
            assert_eq!(lists(&[], &[fine]).cleaned().unwrap().folders, [fine]);
        }
    }

    #[test]
    fn a_folder_is_whole_parts_and_its_capitals_count() {
        let r = rules(&[], &["wp-content/uploads/old", "b64:Y2Fm6Q=="]);
        let is = |p: &str| r.why("wordpress", &raw(p)).is_some();
        for p in [
            "wp-content/uploads/old/a.jpg",
            "wp-content/uploads/old/x/a.php",
            "wp-content/uploads/old",
            "b64:Y2Fm6S9hLnR4dA==",
        ] {
            assert!(is(p), "{p}");
        }
        for p in [
            "wp-content/uploads/old-2/a.jpg",
            "wp-content/uploads/older.jpg",
            "wp-content/uploads/Old/a.jpg",
            "wp-content/uploads",
            "x/wp-content/uploads/old/a.jpg",
            "café/a.txt",
        ] {
            assert!(!is(p), "{p}");
        }
        assert!(r.could("wordpress", b"wp-content"));
        assert!(!r.could("wordpress", b"wp-content/themes"));
        assert!(rules(&["zip"], &[]).could("wordpress", b"wp-content/themes"));
    }

    #[test]
    fn a_folder_is_found_where_the_site_has_it() {
        let elsewhere = json!({ "folders": { "wordpress": "", "content": "../app", "uploads": "../app/files", "plugins": "../app/plugins",
                                             "mu-plugins": "../mu", "themes": "../app/themes" } });
        let l = lists(
            &[],
            &[
                "wp-content/uploads/old",
                "wp-content/cached",
                "wp-content/plugins/one",
                "shop",
            ],
        );
        let roots = json!([{ "id": "wordpress" }, { "id": "content" }, { "id": "mu-plugins" }]);
        let r = Rules::of(&l, &[&elsewhere], &roots);
        assert!(r.refused.is_empty());
        for (root, path) in [
            ("content", "files/old/a.jpg"),
            ("content", "cached/a"),
            ("content", "plugins/one/a.php"),
            ("wordpress", "shop/a"),
        ] {
            assert!(r.why(root, &raw(path)).is_some(), "{root} {path}");
        }
        assert!(r.why("content", b"files/new/a.jpg").is_none());
        assert!(r.why("mu-plugins", b"old/a.jpg").is_none());
        // Uploads as a root of their own, and a site whose plugin says nothing of its folders.
        let whole = lists(&[], &["wp-content/uploads"]);
        for (roots, root, path) in [
            (
                json!([{ "id": "wordpress" }, { "id": "uploads" }]),
                "uploads",
                "a.jpg",
            ),
            (
                json!([{ "id": "wordpress" }, { "id": "content" }]),
                "content",
                "uploads/a.jpg",
            ),
            (
                json!([{ "id": "wordpress" }]),
                "wordpress",
                "wp-content/uploads/a.jpg",
            ),
        ] {
            let r = Rules::of(&whole, &[&Value::Null], &roots);
            assert!(r.why(root, &raw(path)).is_some(), "{root} {path}");
            assert!(r.why("wordpress", b"wp-content/themes/a").is_none());
        }
        // With both ways of writing it at once.
        let inside = json!({ "folders": { "content": "app", "uploads": "app/b64:ZukvaW4=" } });
        let at = Rules::of(&l, &[&inside], &json!([{ "id": "wordpress" }]));
        assert!(at.why("wordpress", b"app/cached/x").is_some());
        assert!(at.why("wordpress", b"wp-content/cached/x").is_some());
    }

    #[test]
    fn a_harmless_name_that_is_a_needed_folder_on_this_site_does_nothing() {
        let layout = json!({ "folders": { "wordpress": "", "content": "app", "uploads": "app", "plugins": "code/add-ons",
                                          "mu-plugins": "app/must", "themes": "app/themes" } });
        let asked = [
            "app",
            "code",
            "code/add-ons",
            "App/Must",
            "app/themes",
            "wp-content/uploads",
            "code/add-ons/one",
        ];
        let r = Rules::of(
            &lists(&[], &asked),
            &[&layout],
            &json!([{ "id": "wordpress" }]),
        );
        assert_eq!(r.refused, asked[..6]);
        assert!(r.why("wordpress", b"app/themes/x/style.css").is_none());
        assert!(r.why("wordpress", b"code/add-ons/two/a.php").is_none());
        assert!(r.why("wordpress", b"code/add-ons/one/a.php").is_some());
    }

    #[test]
    fn the_largest_folders_are_ones_that_can_be_left_out() {
        let r = rules(&["zip"], &[]);
        let files = [
            ("wp-content/plugins/shop/data/a.sql", 500),
            ("wp-content/uploads/2024/01/a.jpg", 300),
            ("wp-content/uploads/2025/b.jpg", 200),
            ("b64:d3AtY29udGVudC91cGxvYWRzL2NhZukveC5qcGc=", 90),
            ("wp-includes/js/big.js", 900),
            ("wp-content/themes/x/style.css", 50),
            ("index.php", 9),
            ("copies/deep/er/x.sql", 70),
        ];
        let big = r.biggest(files.iter().map(|(p, n)| ("wordpress", *p, *n)));
        let got: Vec<_> = big.iter().map(|b| (&*b.name, b.files, b.bytes)).collect();
        assert_eq!(
            got,
            [
                ("wp-content/uploads", 3, 590),
                ("wp-content/plugins/shop", 1, 500),
                ("wp-content/uploads/2024", 1, 300),
                ("wp-content/uploads/2025", 1, 200),
                ("wp-content/uploads/caf\u{fffd}", 1, 90),
                ("copies", 1, 70),
                ("wp-content/themes/x", 1, 50),
            ]
        );
        for b in big {
            assert_eq!(
                lists(&[], &[&b.entry]).cleaned().unwrap().folders,
                [b.entry]
            );
        }
        let ups = [("uploads", "a/b.jpg", 5), ("content", "languages/de.mo", 4)];
        let big = r.biggest(ups.into_iter());
        assert_eq!(big[0].entry, "wp-content/uploads");
        assert_eq!(big[1].entry, "wp-content/languages");
    }

    #[test]
    fn what_is_left_out_is_counted_by_what_the_lists_say() {
        let r = rules(&["zip", "mp4"], &["old"]);
        let files = [
            ("old/a.zip", 5),
            ("old/b.txt", 6),
            ("c.zip", 20),
            ("d.ZIP", 1),
        ];
        let left = r.count(files.iter().map(|(p, n)| ("wordpress", *p, *n)));
        assert_eq!((left.files, left.bytes), (4, 32));
        let by: Vec<_> = left
            .by
            .iter()
            .map(|b| (&*b.entry, b.files, b.bytes))
            .collect();
        assert_eq!(by, [(".zip", 2, 21), ("old", 2, 11)]);
        let zips = |r: &Rules| {
            let all = [
                ("wp-content/uploads/a.ZIP", 7),
                ("wp-content/uploads/old/b.zip", 5),
                ("wp-content/x.zip", 9),
            ];
            let all = all.iter().map(|(p, n)| ("wordpress", *p, *n));
            let z = r.zips(all, &Value::Null, &json!([{ "id": "wordpress" }]));
            (z.files, z.bytes)
        };
        assert_eq!(zips(&rules(&["zip"], &[])), (2, 12));
        assert_eq!(zips(&rules(&[], &["wp-content/uploads/old"])), (1, 7));
    }
}
