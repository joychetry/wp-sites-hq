// SPDX-License-Identifier: GPL-3.0-or-later
//! A site's backup tools and its restore file, for tests: files and tables in memory, answered as `docs/CONNECTOR.md` in the plugin
//! says. `before` can change the site, or how it answers, right before any call.

use std::collections::BTreeMap;
use std::io::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const TOOLS: [&str; 5] = [
    "backup-start",
    "backup-list-files",
    "backup-read-files",
    "backup-read-rows",
    "restore-begin",
];
/// 2027-03-01 10:00 UTC, as this computer's clock says in the tests.
pub const NOW: i64 = 1_803_895_200;

#[derive(Clone)]
pub struct File {
    pub data: Vec<u8>,
    pub mtime: i64,
    pub ctime: i64,
}

#[derive(Clone)]
pub struct Table {
    pub rows: Vec<String>,
    pub structure: String,
    pub paged: &'static str,
    pub snapshot: bool,
    /// What it says instead of rows.
    pub error: Option<&'static str>,
}

/// What a call gets instead of its answer.
pub enum Trick {
    None,
    /// The host's own page.
    Status(u16),
    /// The connection is cut.
    HangUp,
    /// The connector's own refusal.
    Refuse(&'static str, &'static str),
    /// Only this many parts of the answer.
    Fewer(usize),
    /// A byte of the first part's content is another one.
    Garble,
}

type Before = Box<dyn FnMut(&mut Site, &str, &Value) -> Trick + Send>;

pub struct Site {
    pub files: BTreeMap<String, File>,
    pub tables: Vec<(String, Table)>,
    /// Folders it lists besides the two it always has.
    pub folders: Vec<&'static str>,
    pub left_out: Vec<Value>,
    pub problems: Vec<Value>,
    pub chunk: usize,
    /// So many bytes more it says each table has.
    pub claims: usize,
    pub now: i64,
    pub calls: Vec<(String, Value)>,
    pub before: Option<Before>,
    pub door: Option<Door>,
    pub work: Option<Work>,
    /// Every `do` that got through the door.
    pub knocks: Vec<String>,
    pub on_knock: Option<OnKnock>,
    pub free: u64,
    /// Visitors see the maintenance page.
    pub maintenance: bool,
    /// When that page ends by itself.
    pub page_ends: Option<std::time::Instant>,
    /// Who is an administrator, and the last user's number.
    pub people: Value,
    /// Tables and triggers a restore of the database would break.
    pub ties: Value,
    /// So often `keep` asks for some time.
    pub waits: u32,
    /// Where `restore-begin` says its file is, if not at the site's own address.
    pub other_address: Option<&'static str>,
    /// The databases its wp-config.php and the backup's name, and those whose server takes the login. A typed one needs "right".
    pub names: [&'static str; 2],
    pub opens: Vec<&'static str>,
    /// What it says of folders outside the WordPress folder.
    pub outside: Vec<&'static str>,
    /// What `use` says of wp-config.php, if not what it would.
    pub config: Option<&'static str>,
    /// A restore file can't delete itself.
    pub stuck: bool,
    /// What it says of the object cache; empty: a file from before it knew of any. "dies": the request that clears it ends.
    pub cache: &'static str,
    /// Every body that got to a restore file, as it came.
    pub bodies: Vec<String>,
    /// What a backup notes for a day on which the site is down. Null: an older plugin.
    pub layout: Value,
    /// A folder of WordPress that is a link: it is listed on its own, with nothing in it here.
    pub linked: Option<&'static str>,
}

fn noise(seed: u64, len: usize) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x as u8
    };
    (0..len).map(|_| next()).collect()
}

impl Default for Site {
    /// A small whole WordPress.
    fn default() -> Self {
        let mut s = Self {
            files: BTreeMap::new(),
            tables: vec![],
            folders: vec![],
            left_out: vec![
                json!({ "what": "folder", "root": "wordpress", "path": "wp-content/cache", "why": "cache" }),
            ],
            problems: vec![],
            chunk: 4000,
            claims: 0,
            now: NOW,
            calls: vec![],
            before: None,
            door: None,
            work: None,
            knocks: vec![],
            on_knock: None,
            free: 1 << 40,
            maintenance: false,
            page_ends: None,
            people: json!({ "last": 7, "admins": [{ "id": 1, "login": "ada" }] }),
            ties: json!({ "tables": [], "triggers": [] }),
            waits: 0,
            other_address: None,
            names: ["wp", "wp"],
            opens: vec!["wp"],
            outside: vec![],
            config: None,
            stuck: false,
            cache: "cleared",
            bodies: vec![],
            layout: Value::Null,
            linked: None,
        };
        s.put("wp-config.php", b"<?php // DB_PASSWORD".to_vec());
        s.put("wp-content/themes/x/style.css", b"/* Theme */".to_vec());
        s.put("empty.txt", vec![]);
        s.put("b64:Y2Fm6Q==", b"a name that isn't UTF-8".to_vec());
        for i in 0..30 {
            s.put(
                &format!("wp-content/uploads/{i:03}.jpg"),
                noise(i, 200 + 97 * i as usize),
            );
        }
        s.put("wp-content/uploads/film.mp4", noise(99, 21_000));
        for t in [
            "users",
            "posts",
            "usermeta",
            "postmeta",
            "options",
            "terms",
            "term_taxonomy",
            "term_relationships",
            "comments",
            "commentmeta",
        ] {
            s.table(t, 7);
        }
        s.table("big", 400);
        s
    }
}

impl Site {
    pub fn put(&mut self, path: &str, data: Vec<u8>) {
        let (mtime, ctime) = (self.now - 5000, self.now - 5000);
        self.files.insert(path.into(), File { data, mtime, ctime });
    }

    /// Somebody writes a file now.
    pub fn write(&mut self, path: &str, data: Vec<u8>) {
        let (mtime, ctime) = (self.now, self.now);
        self.files.insert(path.into(), File { data, mtime, ctime });
    }

    pub fn table(&mut self, name: &str, rows: usize) {
        let rows = (0..rows)
            .map(|i| format!("INSERT INTO `wp_{name}` VALUES ({i},'row {i} of {name}');\n"));
        let t = Table {
            rows: rows.collect(),
            structure: format!("CREATE TABLE `wp_{name}` (id int, t text)"),
            paged: "key",
            snapshot: true,
            error: None,
        };
        self.tables.push((format!("wp_{name}"), t));
    }

    pub fn of(&mut self, name: &str) -> &mut Table {
        &mut self.tables.iter_mut().find(|t| t.0 == name).unwrap().1
    }

    pub fn count(&self, tool: &str) -> usize {
        self.calls.iter().filter(|c| c.0 == tool).count()
    }

    /// The status for the host's own answer (0: none at all), or the result of the call.
    pub fn answer(&mut self, tool: &str, args: &Value, base: &str) -> Result<Value, u16> {
        self.calls.push((tool.into(), args.clone()));
        let mut before = self.before.take();
        let trick = before.as_mut().map_or(Trick::None, |b| b(self, tool, args));
        if self.before.is_none() {
            self.before = before;
        }
        let mut said = match tool {
            "restore-begin" => {
                let said = self.restore_begin(args, base);
                if said["error"].is_string() {
                    return Ok(
                        json!({ "isError": true, "content": [], "structuredContent": said }),
                    );
                }
                said
            }
            "backup-start" => self.start(args),
            "backup-list-files" => self.list(args),
            "backup-read-files" => self.read_files(args),
            _ => self.read_rows(args),
        };
        match trick {
            Trick::None => {}
            Trick::Status(s) => return Err(s),
            Trick::HangUp => return Err(0),
            Trick::Refuse(code, error) => {
                return Ok(
                    json!({ "isError": true, "content": [], "structuredContent": { "code": code, "error": error } }),
                );
            }
            Trick::Fewer(n) => said["parts"].as_array_mut().unwrap().truncate(n),
            Trick::Garble => {
                let data = &mut said["parts"][0]["data"];
                let mut raw = B64.decode(data.as_str().unwrap()).unwrap();
                let at = raw.len() / 2;
                raw[at] ^= 1;
                *data = B64.encode(raw).into();
            }
        }
        Ok(json!({ "content": [], "structuredContent": said }))
    }

    fn start(&self, args: &Value) -> Value {
        let tables: Vec<Value> = self
            .tables
            .iter()
            .map(|(n, t)| {
                let bytes = t.rows.iter().map(String::len).sum::<usize>() + self.claims;
                json!({ "name": n, "rows": t.rows.len(), "bytes": bytes, "key": "id", "paged": t.paged, "engine": "InnoDB",
                        "snapshot": t.snapshot })
            })
            .collect();
        let roots = ["wordpress"].into_iter().chain(self.linked);
        let roots: Vec<Value> = roots
            .map(|id| json!({ "id": id, "mode": 493, "writable": true }))
            .collect();
        json!({
            "wordpress": "7.1", "php": "8.4.1", "prefix": "wp_", "multisite": false, "zlib": true,
            "database": { "server": "MariaDB", "version": "11.4", "charset": "utf8mb4", "session": ["SET NAMES utf8mb4"] },
            "roots": roots,
            "tables": tables,
            "limits": { "seconds": 15, "memory": 1 << 27, "chunk": self.chunk },
            "left_out": self.left_out,
            "people": self.people, "layout": self.layout,
            "ties": args["since"].as_i64().map(|_| self.ties.clone()),
            "gained": args["since"].as_i64().map(|_| json!({ "posts": 0, "media": 2, "changed": 4, "comments": 12, "orders": 3, "users": 1, "admins": ["new"] })),
        })
    }

    fn list(&self, args: &Value) -> Value {
        if args["root"] != "wordpress" {
            return json!({ "files": [], "next": null, "time": self.now, "folders": [], "problems": [] });
        }
        let after = args["after"].as_str().unwrap_or("");
        let mut left = self
            .files
            .iter()
            .filter(|(p, _)| p.as_str() > after)
            .peekable();
        let mut files = vec![];
        while files.len() < 15
            && let Some((p, f)) = left.next()
        {
            files.push(json!({ "path": p, "size": f.data.len(), "mtime": f.mtime, "ctime": f.ctime, "mode": 420 }));
        }
        let next = left.peek().map(|_| files.last().unwrap()["path"].clone());
        let first = after.is_empty();
        let mut folders = vec![
            json!({ "path": "wp-content", "mode": 493 }),
            json!({ "path": "nothing in it", "mode": 448 }),
        ];
        let more = self.folders.iter();
        folders.extend(more.map(|f| json!({ "path": f, "mode": 493 })));
        json!({
            "files": files, "next": next, "time": self.now,
            "folders": if first { json!(folders) } else { json!([]) },
            "problems": if first { json!(self.problems) } else { json!([]) },
        })
    }

    fn read_files(&self, args: &Value) -> Value {
        let (mut left, mut parts) = (self.chunk, vec![]);
        for i in args["items"].as_array().unwrap() {
            let (path, offset) = (
                i["path"].as_str().unwrap(),
                i["offset"].as_u64().unwrap() as usize,
            );
            let mut part = json!({ "root": i["root"], "path": path, "offset": offset, "length": 0, "error": null, "data": "", "gz": false });
            match self.files.get(path) {
                None => part["error"] = "missing".into(),
                Some(f) => {
                    let from = offset.min(f.data.len());
                    let n = (i["length"].as_u64().unwrap() as usize)
                        .min(left)
                        .min(f.data.len() - from);
                    left -= n;
                    fill(&mut part, &f.data[from..from + n]);
                    part["length"] = n.into();
                    part["size"] = f.data.len().into();
                    (part["mtime"], part["ctime"]) = (f.mtime.into(), f.ctime.into());
                }
            }
            parts.push(part);
            if left == 0 {
                break;
            }
        }
        json!({ "parts": parts })
    }

    fn read_rows(&self, args: &Value) -> Value {
        let mut left = (args["bytes"].as_u64().unwrap() as usize).min(self.chunk) as i64;
        let mut parts = vec![];
        for want in args["tables"].as_array().unwrap() {
            if left <= 0 {
                break;
            }
            let name = want["name"].as_str().unwrap();
            let from: usize = want["after"]
                .as_str()
                .map_or(0, |a| a[2..].parse().unwrap());
            let mut part = json!({ "table": name, "rows": 0, "next": null, "done": false, "structure": null, "structure_hash": null,
                                   "error": null, "data": "", "gz": false });
            fill(&mut part, b"");
            match self.tables.iter().find(|t| t.0 == name) {
                None => part["error"] = "missing".into(),
                Some((_, t)) if t.error.is_some() => part["error"] = t.error.into(),
                Some((_, t)) => {
                    let (mut data, mut at) = (String::new(), from.min(t.rows.len()));
                    while left > 0 && at < t.rows.len() {
                        data += &t.rows[at];
                        left -= t.rows[at].len() as i64;
                        at += 1;
                    }
                    fill(&mut part, data.as_bytes());
                    part["rows"] = (at - from.min(at)).into();
                    // Only a question after the last row that finds nothing ends it.
                    part["done"] = (at == t.rows.len() && left > 0).into();
                    part["next"] = if part["done"] == true {
                        Value::Null
                    } else {
                        format!("k:{at}").into()
                    };
                    if want["after"].is_null() {
                        part["structure"] = t.structure.clone().into();
                    }
                    part["structure_hash"] = super::keys::hex(&Sha256::digest(&t.structure)).into();
                }
            }
            parts.push(part);
        }
        json!({ "parts": parts, "snapshot": self.now })
    }
}

fn fill(part: &mut Value, data: &[u8]) {
    let mut gz = flate2::write::GzEncoder::new(vec![], flate2::Compression::fast());
    gz.write_all(data).unwrap();
    let packed = gz.finish().unwrap();
    let use_gz = packed.len() < data.len();
    part["sha256"] = super::keys::hex(&Sha256::digest(data)).into();
    part["data"] = B64.encode(if use_gz { &packed } else { data }).into();
    part["gz"] = use_gz.into();
}

// --- The restore file, as `docs/CONNECTOR.md` says: only what the app can tell apart. The real one has its own tests.

/// What `restore-begin` put on the site.
pub struct Door {
    pub name: String,
    secret_sha256: String,
    pub expires_at: i64,
    /// A person put it there: what the app wrote into it, and the name of its working folder.
    pub hand: Option<(Value, String)>,
}

/// The files and tables a site had.
type Had = (BTreeMap<String, File>, Vec<(String, Table)>);

/// The working folder.
#[derive(Default)]
pub struct Work {
    pub name: String,
    pub parts: BTreeMap<String, Vec<u8>>,
    /// By number: what it wants next, its rows, and whether it is whole.
    pub loaded: BTreeMap<u64, (u64, Table, bool)>,
    pub phase: char,
    /// The app said that the site is well.
    pub good: bool,
    /// What became of the object cache since the last switch or undo.
    pub cached: &'static str,
    /// Files and tables before the switch.
    before: Option<Had>,
    half: bool,
    /// When it was switched.
    since: i64,
    /// Which database was chosen, and whether wp-config.php has to come with the plan.
    chosen: Option<(String, bool)>,
}

/// What a request to the door gets instead of its answer.
pub enum Knock {
    None,
    /// It is done, and nobody hears of it.
    Lost,
    /// Not done: the host's own page.
    Status(u16),
    /// Its own refusal, with the name of a table or a file.
    Error(&'static str, &'static str),
}

pub type OnKnock = Box<dyn FnMut(&mut Site, &Value) -> Knock + Send>;

impl Site {
    /// A person uploads a restore file. Everything the site knows of it is what is in it, as PHP would read it.
    pub fn upload(&mut self, name: &str, text: &str) {
        assert!(!text.contains(super::restore::hand::GUARD) && !text.contains('\r'));
        let of = |what: &str| {
            let line = text
                .lines()
                .find(|l| l.starts_with(&format!("const WPSHQ_RESTORE_{what}")));
            let value = line.unwrap().split_once("= ").unwrap().1;
            value
                .split(';')
                .next()
                .unwrap()
                .trim_matches('\'')
                .to_owned()
        };
        let known = B64.decode(of("HAND")).unwrap();
        self.door = Some(Door {
            name: name.into(),
            secret_sha256: of("SECRET"),
            expires_at: of("EXPIRES").parse().unwrap(),
            hand: Some((serde_json::from_slice(&known).unwrap(), of("WORK"))),
        });
    }

    /// What only a file that a person put there does.
    fn by_hand(&mut self, what: &str, ask: &Value) -> Result<Value, &'static str> {
        let login = |i: usize, there: bool| {
            let name = self.names[i];
            there.then(|| {
                let opens = self.opens.contains(&name);
                json!({ "name": name, "host": "localhost", "user": "wp", "prefix": "wp_", "opens": opens,
                        "number": if opens { 0 } else { 1049 }, "tables": self.tables.len() })
            })
        };
        let typed = ask["typed"]["DB_NAME"].as_str().map(|name| {
            let opens = self.opens.contains(&name) && ask["typed"]["DB_PASSWORD"] == "right";
            json!({ "name": name, "host": ask["typed"]["DB_HOST"], "user": ask["typed"]["DB_USER"], "prefix": "wp_",
                    "opens": opens, "number": if opens { 0 } else { 1045 }, "tables": 0 })
        });
        let all = json!({
            "site": login(0, self.files.contains_key("wp-config.php")),
            "backup": login(1, ask["config"].is_object()),
            "typed": typed,
        });
        Ok(match what {
            "login" => all,
            "use" => {
                let which = ask["which"].as_str().unwrap();
                if all[which]["opens"] != true {
                    return Err("no_database");
                }
                let is = self.config.unwrap_or(match which {
                    "site" if ask["replace"] != true => "keep",
                    "typed" => "changed",
                    _ => "backup",
                });
                self.work.as_mut().unwrap().chosen = Some((which.into(), is != "keep"));
                json!({ "config": is })
            }
            "files" => self.list(ask),
            "tables" => {
                let said = self.start(&Value::Null);
                json!({ "tables": said["tables"], "left_out": [{ "what": "table", "path": "new_posts", "why": "other_prefix" }] })
            }
            _ => {
                let said = self.start(ask);
                json!({ "gained": said["gained"], "ties": said["ties"], "people": said["people"] })
            }
        })
    }

    pub fn restore_begin(&mut self, args: &Value, base: &str) -> Value {
        let text = |k: &str| args[k].as_str().unwrap().to_owned();
        if self.work.as_ref().is_some_and(|w| w.name != text("work")) {
            return json!({ "code": "cm_restore_open", "error": "Another restore of this site isn't finished." });
        }
        let ready = self.work.is_some();
        self.work.get_or_insert_with(|| Work {
            name: text("work"),
            phase: '0',
            ..Default::default()
        });
        self.door = Some(Door {
            name: text("name"),
            secret_sha256: text("secret_sha256"),
            expires_at: args["expires_at"].as_i64().unwrap(),
            hand: None,
        });
        let base = self.other_address.unwrap_or(base);
        json!({ "url": format!("{base}/{}", text("name")), "work_ready": ready, "free_bytes": self.free })
    }

    /// A request to a file of this name: the status and the answer. 0: none at all.
    pub fn knock(&mut self, name: &str, secret: &str, body: &[u8], base: &str) -> (u16, Value) {
        let sha = super::keys::hex(&Sha256::digest(secret));
        let may_end = |w: &Work| w.phase == '0' || w.phase == 'S' && w.good;
        let day = |w: &Work| if w.phase == 'S' { w.since + 86_400 } else { 0 };
        let day = self.work.as_ref().map_or(0, day);
        let ends = |d: &Door| d.expires_at.max(if d.hand.is_some() { day } else { 0 });
        if self.door.as_ref().is_some_and(|d| self.now >= ends(d))
            && self.work.as_ref().is_none_or(may_end)
        {
            self.door = None;
        }
        if !self
            .door
            .as_ref()
            .is_some_and(|d| d.name == name && d.secret_sha256 == sha)
        {
            return (404, Value::Null);
        }
        let ask: Value = serde_json::from_slice(body).unwrap();
        self.bodies.push(String::from_utf8_lossy(body).into());
        let mut on = self.on_knock.take();
        let knock = on.as_mut().map_or(Knock::None, |f| f(self, &ask));
        if self.on_knock.is_none() {
            self.on_knock = on;
        }
        let what = ask["do"].as_str().unwrap().to_owned();
        self.knocks.push(what.clone());
        match knock {
            Knock::Status(s) => return (s, Value::Null),
            Knock::Error(e, at) => return (200, json!({ "error": e, "at": at, "number": 0 })),
            Knock::None | Knock::Lost => {}
        }
        let said = self.restore(&what, &ask, base);
        if said == Err("died") {
            return (500, Value::Null);
        }
        let said = said.unwrap_or_else(|e| json!({ "error": e, "at": "", "number": 0 }));
        (if matches!(knock, Knock::Lost) { 0 } else { 200 }, said)
    }

    fn restore(&mut self, what: &str, ask: &Value, base: &str) -> Result<Value, &'static str> {
        let now = self.now;
        let hand = self.door.as_ref().and_then(|d| d.hand.clone());
        if let ("open", Some((_, name))) = (what, &hand) {
            if self.work.as_ref().is_some_and(|w| w.name != *name) {
                return Err("other_restore");
            }
            self.work.get_or_insert_with(|| Work {
                name: name.clone(),
                phase: '0',
                ..Default::default()
            });
            return Ok(
                json!({ "outside": self.outside, "here": { "wordpress": true, "config": true }, "php": "8.4.1" }),
            );
        }
        let phase = self.work.as_ref().map(|w| w.phase);
        let Some(phase) = phase else {
            return match what {
                "keep" | "discard" => {
                    self.door = None;
                    Ok(json!({ "done": true }))
                }
                _ => Err("gone"),
            };
        };
        if matches!(what, "put" | "rows") && phase != '0' {
            return Err("switched");
        }
        if hand.is_some() {
            if matches!(what, "login" | "use") {
                return self.by_hand(what, ask);
            }
            let chosen = self.work.as_ref().unwrap().chosen.clone();
            let typed = chosen.as_ref().is_some_and(|c| c.0 == "typed");
            let needs = !matches!(
                what,
                "put" | "compare" | "files" | "state" | "good" | "settle" | "clear"
            );
            if needs && typed && ask["typed"].is_null()
                || matches!(what, "look" | "tables") && chosen.is_none()
            {
                return Err("need_login");
            }
            if needs && typed && ask["typed"]["DB_PASSWORD"] != "right" {
                return Err("no_database");
            }
            if matches!(what, "files" | "tables" | "gained") {
                return self.by_hand(what, ask);
            }
        }
        Ok(match what {
            "look" => json!({
                "php": "8.4.1", "database": "11.4", "url": base, "free": self.free, "not_writable": [], "other_disk": [],
                "rename": true, "updating": false, "zlib": true, "body": 1 << 20, "time": now, "ties": self.ties,
            }),
            "state" => {
                let work = self.work.as_ref().unwrap();
                let gained = json!({ "posts": 1, "media": 1, "changed": 3, "comments": 2, "orders": null, "users": 0, "admins": [] });
                json!({ "phase": phase.to_string(), "since": work.since, "time": now, "free": self.free, "good": work.good,
                        "gained": if phase == 'S' { gained } else { Value::Null } })
            }
            "good" => {
                if phase != 'S' {
                    return Err("not_switched");
                }
                self.work.as_mut().unwrap().good = ask["is"] == true;
                json!({ "done": true })
            }
            "stays" => {
                let work = self.work.as_ref().unwrap();
                let plan = String::from_utf8(work.parts["files"].clone()).unwrap();
                let plan: Vec<Value> = plan
                    .lines()
                    .map(|l| serde_json::from_str(l).unwrap())
                    .collect();
                let all = ask["items"].as_array().unwrap().iter();
                let stays: Vec<_> = all.map(|i| plan.iter().all(|l| l["p"] != i["p"])).collect();
                json!({ "stays": stays })
            }
            "compare" => {
                let work = self.work.as_ref().unwrap();
                let same = |i: &Value| {
                    let n = |k: &str| i[k].as_u64().unwrap() as usize;
                    let data = match i["id"].as_u64() {
                        Some(id) => work.parts.get(&id.to_string()),
                        None => (self.files.get(i["p"].as_str().unwrap()).map(|f| &f.data))
                            .filter(|d| d.len() == n("size")),
                    };
                    data.and_then(|d| d.get(n("at")..n("at") + n("len")))
                        .is_some_and(|d| i["sha256"] == super::keys::hex(&Sha256::digest(d)))
                };
                let all = ask["items"].as_array().unwrap();
                // Its time is up after ten.
                let same = all
                    .iter()
                    .enumerate()
                    .map(|(n, i)| (n < 10).then(|| same(i)));
                json!({ "same": same.collect::<Vec<_>>() })
            }
            "put" => {
                for i in ask["items"].as_array().unwrap() {
                    let id = i["id"].as_str().map_or(i["id"].to_string(), str::to_owned);
                    let data = opened(i).ok_or("broken_piece")?;
                    let at = i["at"].as_u64().unwrap() as usize;
                    let part = self.work.as_mut().unwrap().parts.entry(id).or_default();
                    if at > part.len() || (at + data.len()) as u64 > i["size"].as_u64().unwrap() {
                        return Err("bad_position");
                    }
                    part.truncate(at);
                    part.extend(data);
                }
                json!({ "done": 1 })
            }
            "rows" => self.rows(ask)?,
            "switch" => {
                if phase == 'K' || phase == 'X' {
                    return Err("ended");
                }
                self.switch()?
            }
            "undo" => {
                let work = self.work.as_mut().unwrap();
                match work.before.take() {
                    // In two requests, like the way there.
                    Some(b) if !work.half => {
                        (work.half, work.phase, work.before) = (true, 'R', Some(b));
                        (self.maintenance, self.page_ends) = (true, None);
                        return Ok(json!({ "done": false, "phase": "R", "at": 1, "of": 2 }));
                    }
                    Some((files, tables)) => (self.files, self.tables) = (files, tables),
                    None if work.phase == 'U' => return self.settle(),
                    None => {}
                }
                work.half = false;
                if work.phase == '0' {
                    return Ok(json!({ "done": true }));
                }
                (work.phase, work.cached) = ('U', "");
                self.turned("U")
            }
            "keep" | "discard" => {
                let fits = if what == "keep" { "SK" } else { "0UX" };
                if !fits.contains(phase) {
                    return Err(if what == "keep" {
                        "not_switched"
                    } else {
                        "switched"
                    });
                }
                if what == "keep" && self.waits > 0 {
                    self.waits -= 1;
                    self.work.as_mut().unwrap().phase = 'K';
                    return Ok(json!({ "done": false, "wait": 300 }));
                }
                self.work = None;
                if !self.stuck {
                    self.door = None;
                }
                json!({ "done": true, "file_left": self.stuck })
            }
            "settle" => {
                if !"SU".contains(phase) {
                    return Err("not_switched");
                }
                return self.settle();
            }
            "clear" if !self.cache.is_empty() => {
                if !"SU".contains(phase) {
                    return Err("not_switched");
                }
                json!({ "done": true, "cache": self.cache })
            }
            _ => return Err("unknown"),
        })
    }

    /// Visitors see the maintenance page now.
    pub fn closed(&self) -> bool {
        self.maintenance && self.page_ends.is_none_or(|t| std::time::Instant::now() < t)
    }

    /// Everything is in its place. With an object cache the next request opens the site.
    fn turned(&mut self, phase: &str) -> Value {
        if matches!(self.cache, "" | "nothing") {
            return self.settle().unwrap();
        }
        self.page_ends = Some(std::time::Instant::now() + std::time::Duration::from_millis(300));
        json!({ "done": false, "phase": phase, "at": 2, "of": 2 })
    }

    fn settle(&mut self) -> Result<Value, &'static str> {
        let work = self.work.as_mut().unwrap();
        if self.cache == "dies" && work.cached.is_empty() {
            work.cached = "begun";
            return Err("died");
        }
        if work.cached.is_empty() {
            work.cached = self.cache;
        }
        if work.cached == "begun" {
            work.cached = "failed";
        }
        let said = work.cached;
        self.maintenance = false;
        Ok(match said {
            "" => json!({ "done": true }),
            _ => json!({ "done": true, "cache": said }),
        })
    }

    fn rows(&mut self, ask: &Value) -> Result<Value, &'static str> {
        let work = self.work.as_mut().unwrap();
        let n = |k: &str| ask[k].as_u64();
        let (i, seq) = (n("table").unwrap(), n("seq").unwrap());
        let next = work.loaded.get(&i).map_or(0, |t| t.0);
        if seq != next {
            return Ok(json!({ "next": next }));
        }
        if seq == 0 {
            // No panic here: whoever asks would take the site for one that is offline, and wait.
            if ask["session"] != json!(["SET NAMES utf8mb4"]) {
                return Err("unknown_session");
            }
            let t = Table {
                rows: vec![],
                structure: ask["structure"].as_str().unwrap().into(),
                paged: "key",
                snapshot: true,
                error: None,
            };
            work.loaded.insert(i, (1, t, false));
            return Ok(json!({ "next": 1 }));
        }
        let t = work.loaded.get_mut(&i).unwrap();
        if let Some(count) = n("count") {
            if t.1.rows.len() as u64 != count {
                return Err("row_count");
            }
            t.2 = true;
            return Ok(json!({ "next": next, "done": true }));
        }
        let data = match n("part") {
            Some(p) => work.parts.remove(&format!("s{p}")).ok_or("missing_part")?,
            None => opened(ask).ok_or("broken_piece")?,
        };
        let text = String::from_utf8(data).unwrap();
        if !text.ends_with('\n') {
            return Err("cut_inside_a_row");
        }
        t.1.rows
            .extend(text.split_inclusive('\n').map(String::from));
        t.0 += 1;
        Ok(json!({ "next": t.0 }))
    }

    fn switch(&mut self) -> Result<Value, &'static str> {
        let work = self.work.as_mut().unwrap();
        if work.phase == 'S' {
            return self.settle();
        }
        let plan = String::from_utf8(work.parts.get("files").ok_or("missing_part")?.clone());
        let plan = plan.unwrap();
        let lines: Vec<Value> = plan
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        let names: Vec<Value> =
            serde_json::from_slice(work.parts.get("tables").ok_or("missing_part")?).unwrap();
        if let Some((_, comes)) = &work.chosen
            && *comes
                != lines
                    .iter()
                    .any(|l| l["k"] == "file" && l["p"] == "wp-config.php")
        {
            return Err("other_config");
        }
        for (i, l) in lines.iter().enumerate().filter(|(_, l)| l["k"] == "file") {
            let part = work.parts.get(&(i + 1).to_string()).ok_or("missing_part")?;
            if part.len() as u64 != l["s"].as_u64().unwrap() {
                return Err("missing_part");
            }
        }
        for (i, t) in names.iter().enumerate().filter(|(_, t)| t["gone"] != true) {
            if !work.loaded.get(&(i as u64 + 1)).is_some_and(|l| l.2) {
                let _ = t;
                return Err("missing_part");
            }
        }
        if !work.half && work.phase != 'F' {
            work.before
                .get_or_insert_with(|| (self.files.clone(), self.tables.clone()));
            (work.half, work.phase) = (false, 'F');
            (self.maintenance, self.page_ends) = (true, None);
            return Ok(json!({ "done": false, "phase": "F", "at": 1, "of": 2 }));
        }
        if !names.is_empty() {
            for (i, t) in names.iter().enumerate() {
                let name = t["name"].as_str().unwrap();
                self.tables.retain(|(n, _)| n != name);
                if t["gone"] != true {
                    let new = work.loaded[&(i as u64 + 1)].1.clone();
                    self.tables.push((name.into(), new));
                }
            }
        }
        for (i, l) in lines.iter().enumerate() {
            let path = l["p"].as_str().unwrap();
            let kind = l["k"].as_str().unwrap();
            // As on a disk: whatever is there goes with all that is in it. Only a folder where one is changes nothing.
            let below = format!("{path}/");
            self.files
                .retain(|p, _| p != path && !(kind != "dir" && p.starts_with(&below)));
            if kind == "file" {
                let data = work.parts[&(i + 1).to_string()].clone();
                let (mtime, ctime) = (l["m"].as_i64().unwrap(), self.now);
                let file = File { data, mtime, ctime };
                self.files.insert(path.into(), file);
            }
        }
        (work.half, work.phase, work.since) = (false, 'S', self.now);
        work.cached = "";
        Ok(self.turned("S"))
    }
}

fn opened(i: &Value) -> Option<Vec<u8>> {
    use std::io::Read;
    let data = B64.decode(i["data"].as_str()?).ok()?;
    let data = if i["gz"] == true {
        let mut out = vec![];
        flate2::read::GzDecoder::new(&data[..])
            .read_to_end(&mut out)
            .ok()?;
        out
    } else {
        data
    };
    (i["sha256"] == super::keys::hex(&Sha256::digest(&data))).then_some(data)
}
