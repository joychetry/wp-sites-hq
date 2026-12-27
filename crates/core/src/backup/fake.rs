// SPDX-License-Identifier: GPL-3.0-or-later
//! A site's four backup tools, for tests: files and tables in memory, answered as `docs/CONNECTOR.md` in the plugin
//! says. `before` can change the site, or how it answers, right before any call.

use std::collections::BTreeMap;
use std::io::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const TOOLS: [&str; 4] = [
    "backup-start",
    "backup-list-files",
    "backup-read-files",
    "backup-read-rows",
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
    pub left_out: Vec<Value>,
    pub problems: Vec<Value>,
    pub chunk: usize,
    pub now: i64,
    pub calls: Vec<(String, Value)>,
    pub before: Option<Before>,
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
            left_out: vec![
                json!({ "what": "folder", "root": "wordpress", "path": "wp-content/cache", "why": "cache" }),
            ],
            problems: vec![],
            chunk: 4000,
            now: NOW,
            calls: vec![],
            before: None,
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
    pub fn answer(&mut self, tool: &str, args: &Value) -> Result<Value, u16> {
        self.calls.push((tool.into(), args.clone()));
        let mut before = self.before.take();
        let trick = before.as_mut().map_or(Trick::None, |b| b(self, tool, args));
        if self.before.is_none() {
            self.before = before;
        }
        let mut said = match tool {
            "backup-start" => self.start(),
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

    fn start(&self) -> Value {
        let tables: Vec<Value> = self
            .tables
            .iter()
            .map(|(n, t)| {
                let bytes: usize = t.rows.iter().map(String::len).sum();
                json!({ "name": n, "rows": t.rows.len(), "bytes": bytes, "key": "id", "paged": t.paged, "engine": "InnoDB",
                        "snapshot": t.snapshot })
            })
            .collect();
        json!({
            "wordpress": "7.1", "php": "8.4.1", "prefix": "wp_", "multisite": false, "zlib": true,
            "database": { "server": "MariaDB", "version": "11.4", "charset": "utf8mb4", "session": ["SET NAMES utf8mb4"] },
            "roots": [{ "id": "wordpress", "mode": 493, "writable": true }],
            "tables": tables,
            "limits": { "seconds": 15, "memory": 1 << 27, "chunk": self.chunk },
            "left_out": self.left_out,
        })
    }

    fn list(&self, args: &Value) -> Value {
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
        json!({
            "files": files, "next": next, "time": self.now,
            "folders": if first { json!([{ "path": "wp-content", "mode": 493 }, { "path": "nothing in it", "mode": 448 }]) } else { json!([]) },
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
