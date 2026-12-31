// SPDX-License-Identifier: GPL-3.0-or-later
//! A restore of a site that can't be asked: it is down, empty, or lost its plugin.
//!
//! The app makes the restore file itself and a person puts it on the site. That file can't ask WordPress who is there, and
//! nothing of the site can be believed, so a person agrees to what it found before anything is sent: which database, which
//! folders. Everything after that is the same restore through the same file.
//!
//! The password of a database that was typed in is only ever in memory, and goes along with each request.

use std::path::{Path, PathBuf};

use super::*;
use crate::net::Reply;
use crate::sites::{normalize_url, url_string};

/// The plugin's restore file, byte for byte (`scripts/restore-file.sh`).
const FILE: &str = include_str!("../restore-file.php");
/// What the app leaves out or fills in. Each has to be there exactly once.
pub(in crate::backup) const GUARD: &str = "if ( ! defined( 'ABSPATH' ) ) {\n\theader( 'Cache-Control: no-store' );\n\theader_remove( 'X-Powered-By' );\n\thttp_response_code( 404 );\n\texit;\n}\n";
const SECRET: &str = "const WPSHQ_RESTORE_SECRET  = '';";
const EXPIRES: &str = "const WPSHQ_RESTORE_EXPIRES = 0;";
const WORK: &str = "const WPSHQ_RESTORE_WORK    = '';";
const HAND: &str = "const WPSHQ_RESTORE_HAND = '';";
/// The most the file takes of what the backup knows, as base64.
const MOST_KNOWN: usize = 65_536;

pub(super) const HOUR: i64 = 3600;
const OFFLINE: &str = "This computer is offline. Try again when it's back.";
const ANSWERS: &str = "The site answers again, so it needs no file. Close this and choose Restore once more, to see what the site got since the backup.";
const NOT_HERE: &str = "This site isn't in WP Sites HQ any more. If it still works, add it and sign in first: then its restore needs no file.";
const SIGN_IN: &str = "The site answers, but WP Sites HQ isn't signed in to it. Sign in again: then its restore needs no file.";
const FILE_GONE: &str = "The restore file isn't on the site any more. Save it again and upload it: the restore goes on where it was.";
const PASSWORD: &str = "WP Sites HQ doesn't save the password of the database. Type it again.";
const LOOK_AGAIN: &str = "The site names another database, or its wp-config.php changed, since you looked. Nothing was changed. Have a look at it again.";
const LOST_WORK: &str = "What the restore put on the site isn't there any more, so it can't be put back from there. Have a look at the site.";
const TIME_OVER: &str =
    "Its file was only good for a day, and that is over. The site wasn't changed.";
const STRANGE: &str = "The site's answer wasn't one WP Sites HQ could read.";

/// What the app knows of a restore by hand. Kept as JSON, without any password.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Hand {
    /// Where WordPress is, or was: the file goes there. No slash at its end.
    pub base: String,
    /// wp-config.php is one folder further up, as in the backup.
    pub config_up: bool,
    /// The name of the file that was saved last, or empty.
    pub file: String,
    /// Its copy on this computer, until the restore ends. It can be the very file on the site, saved straight into its folder.
    pub path: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    sha256: String,
    /// The file has answered once, so there is something of this restore on the site.
    opened: bool,
    pub database: Option<Chosen>,
}

/// The database a restore by hand goes into.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chosen {
    /// site, backup (both: its wp-config.php) or typed
    pub which: String,
    pub name: String,
    pub host: String,
    pub user: String,
    /// What becomes of wp-config.php: keep, backup, changed or elsewhere.
    pub config: String,
    /// A person saw it and went on.
    pub agreed: bool,
}

/// A login a person typed in.
#[derive(Clone)]
pub struct Typed {
    pub name: String,
    pub user: String,
    pub password: Zeroizing<String>,
    pub host: String,
}

impl Typed {
    pub fn new(name: String, user: String, password: String, host: String) -> Self {
        let host = match host.trim() {
            "" => "localhost".into(),
            h => h.to_owned(),
        };
        Self {
            name: name.trim().into(),
            user: user.trim().into(),
            password: Zeroizing::new(password),
            host,
        }
    }

    fn json(&self) -> Value {
        json!({ "DB_NAME": self.name, "DB_USER": self.user, "DB_PASSWORD": *self.password, "DB_HOST": self.host })
    }
}

/// A new restore file, not saved yet.
pub struct NewFile {
    pub name: String,
    content: String,
    secret: Zeroizing<String>,
    expires: i64,
}

/// One login of a database, as the site tried it.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Login {
    pub name: String,
    pub host: String,
    pub user: String,
    pub opens: bool,
    /// How many of the site's tables are in it.
    pub tables: u64,
    /// Why it doesn't open.
    #[serde(skip_deserializing)]
    pub why: String,
    #[serde(skip_serializing)]
    number: i64,
}

/// What a person agrees to before anything is sent to a site that can't be asked.
#[derive(Debug, Default, Serialize)]
pub struct HandLook {
    /// In the wp-config.php on the site, in the one of the backup, and typed in.
    pub site: Option<Login>,
    pub backup: Option<Login>,
    pub typed: Option<Login>,
    /// The one it goes into. `None`: none opens, or two different ones do and the person has to say.
    pub database: Option<Chosen>,
    /// Why the database that was asked for can't be used.
    pub error: String,
    /// The site's tables that are in it now.
    pub tables: u64,
    /// `None`: there are no tables, or they couldn't be counted.
    pub gained: Option<Gained>,
    /// Who gets the rights of an administrator. `None`: the backup doesn't say.
    pub admins: Option<Vec<String>>,
    /// Folders outside the WordPress folder that the restore writes to.
    pub outside: Vec<String>,
    /// Tables of another prefix in the same database, which stay.
    pub others: Vec<String>,
    /// What a person's lists left out of the backup, and how much of it isn't on the site any more. `None`: nothing.
    pub left_out: Option<LeftOut>,
    pub files_only: String,
}

/// The restore file for one site and one restore. `known` comes from a backup, so maybe from a site somebody broke into:
/// it goes in as base64 only. `None` when the file isn't as it has to be: then there is no restore by hand.
fn filled(file: &str, sha256: &str, expires: i64, work: &str, known: &Value) -> Option<String> {
    let hexed = |s: &str, n| s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit());
    let known = B64.encode(known.to_string());
    if file.contains('\r') || !hexed(sha256, 64) || !hexed(work, 32) || known.len() > MOST_KNOWN {
        return None;
    }
    let mut out = file.to_owned();
    for (piece, value) in [
        (GUARD, String::new()),
        (SECRET, SECRET.replace("''", &format!("'{sha256}'"))),
        (EXPIRES, EXPIRES.replace('0', &expires.to_string())),
        (WORK, WORK.replace("''", &format!("'{work}'"))),
        (HAND, HAND.replace("''", &format!("'{known}'"))),
    ] {
        if file.matches(piece).count() != 1 {
            return None;
        }
        out = out.replacen(piece, &value, 1);
    }
    Some(out)
}

/// Where the file of a restore by hand goes: the address of WordPress itself, which only the site's own host may have.
fn base_of(list: &List, site: &str) -> Result<String, SiteError> {
    let no = || {
        plain(
            "The backup says that WordPress is at another address than the site. It can't be restored through a file.",
        )
    };
    let address = list.layout["address"].as_str().unwrap_or_default();
    let (at, site) = (reqwest::Url::parse(address), reqwest::Url::parse(site));
    let (Ok(at), Ok(site)) = (at, site) else {
        return Err(no());
    };
    let same = at.host_str() == site.host_str()
        && at.port_or_known_default() == site.port_or_known_default();
    let safe = at.scheme() == "https" || (at.scheme() == "http" && is_local_host(&at));
    let bare = at.username().is_empty()
        && at.password().is_none()
        && at.query().is_none()
        && at.fragment().is_none();
    match same && safe && bare {
        true => Ok(address.trim_end_matches('/').to_owned()),
        false => Err(no()),
    }
}

/// The sites of a network, by their tables. One site: 0.
pub(super) fn network(list: &List) -> u64 {
    if !list.multisite {
        return 0;
    }
    let of_one = |t: &str| {
        let rest = t.strip_prefix(&list.prefix)?.strip_suffix("_options")?;
        rest.bytes().all(|b| b.is_ascii_digit()).then_some(())
    };
    1 + list
        .tables
        .iter()
        .filter(|t| of_one(&t.name).is_some())
        .count() as u64
}

/// How far the site's clock is off, in seconds, if it is by more than an hour. Its restore file ends by that clock.
fn clock_off(date: Option<i64>, now: i64) -> i64 {
    let off = date.map_or(0, |d| d - now);
    if off.abs() > HOUR { off } else { 0 }
}

/// Why a database doesn't open, by the number of its server.
fn why_not(l: &Login) -> String {
    match l.number {
        0 => String::new(),
        1044 | 1045 | 1698 => "The server refused this user or password.".into(),
        1049 => format!("There is no database {} on this server.", l.name),
        2002 | 2003 | 2005 | 2006 | 2013 => {
            format!("No database server answers at {}.", l.host)
        }
        n => format!("The database server refused it (error {n})."),
    }
}

/// What the answer to "open" says, if it isn't the file's own: what a person can do about it.
fn not_the_file(address: &str, reply: &Reply) -> String {
    let body = String::from_utf8_lossy(&reply.body);
    match reply.status {
        404 => format!(
            "The file isn't at {address} yet. It may be in another folder or have another name, or its upload isn't done."
        ),
        200 if body.contains("WPSHQ_RESTORE") => "The server shows the file as text instead of running it, so PHP doesn't run in this folder. Ask your host to turn PHP on for the site.".into(),
        _ if net::blocked(reply) => "A firewall of the site or its hosting refuses the file. Turn it off for this address until the restore is done, or ask your host to.".into(),
        401 | 403 => "The server refuses the file. Its rights should be 644 and it has to belong to the same user as the site's other files.".into(),
        500 => format!(
            "The server answered with an error ({}). The site needs PHP 8.0 or newer. Your hosting shows the version, and its error log says more.",
            reply.status
        ),
        200..=399 => format!(
            "Another page answered at {address}. The file may be in another folder, or the hosting shows a page of its own."
        ),
        s => net::explain_status(reply)
            .unwrap_or_else(|| format!("The server answered with an error ({s}).")),
    }
}

/// What the file itself says instead of opening.
fn not_open(no: &No) -> String {
    match no.error.as_str() {
        "bad_file" => "The file arrived damaged. Save it again and upload the new one.".into(),
        "outside" if no.at.is_empty() => "The folders of this site can't be told from where the file is. Is it in the WordPress folder itself?".into(),
        "outside" => format!(
            "The backup has files for the folder {}, and that belongs to another WordPress now. Nothing was changed. If you know that folder, move the other WordPress away. Otherwise restore by hand: the guide says how.",
            no.at
        ),
        "other_restore" => "Another restore of this site isn't finished. It has to be ended on the server first: the guide to restoring by hand says how.".into(),
        "not_writable" => "The file runs, but it may not write to the site's folders. Give them to the user PHP runs as, or ask your host to.".into(),
        _ => no.text(),
    }
}

/// Delete the copy on this computer if it is still ours. One that is held stays: it is no danger to anybody.
fn forget_copy(hand: &mut Hand) {
    let path = PathBuf::from(std::mem::take(&mut hand.path));
    let sha256 = std::mem::take(&mut hand.sha256);
    if path.as_os_str().is_empty() || !store::is_there(&path) {
        return;
    }
    let same = std::fs::read(&path).is_ok_and(|b| hex(&Sha256::digest(b)) == sha256);
    if same {
        let _ = store::patiently(&path, || std::fs::remove_file(&path));
    }
}

/// Who the backup makes an administrator that the site doesn't have as one now.
pub(super) fn returning(list: &List, now: &Value) -> Option<Vec<String>> {
    let had = list.people["admins"].as_array()?;
    let now: HashSet<_> = rows(&now["admins"]).map(person).collect();
    let back = had.iter().map(person).filter(|p| !now.contains(p));
    Some(back.map(|(_, login)| login.into()).collect())
}

/// When the backup was begun, by the site's own clock where it has it.
pub(super) fn since(list: &List, b: &Backup) -> i64 {
    let since = list.tables.iter().map(|t| t.from).filter(|t| *t > 0).min();
    since.unwrap_or(b.started_at)
}

/// What a site that was asked said.
pub(super) enum Asked {
    Said(Value),
    /// It can't be asked: why, whether a sign-in may be all it needs, and its clock.
    Not {
        why: String,
        sign_in: bool,
        date: Option<i64>,
    },
}

impl Core {
    /// Ask the connector what a restore would lose. A refusal of its own is an error: the site works.
    pub(super) async fn ask_site(
        self: &Arc<Self>,
        site: &Site,
        list: &List,
        b: &Backup,
    ) -> Result<Asked, SiteError> {
        let (_open, stop) = watch::channel(false);
        let mut ask = Asking::new(self.clone(), super::super::run::NOBODY, site.id, stop);
        ask.quick = true;
        let why = if site.mode != Mode::ClassicMonks {
            "The WP Sites HQ plugin isn't on this site.".to_owned()
        } else if site.sign_in_again {
            String::new()
        } else {
            let args = json!({ "note": "WP Sites HQ", "since": since(list, b), "last_user": list.people["last"].as_i64().unwrap_or(0) });
            let said = ask.call("backup-start", |_| args.clone());
            // Somebody whose site is broken waits for this, and the file is the way on.
            let most = std::time::Duration::from_secs(120);
            #[cfg(test)]
            let most = {
                let hooks = self.backups.test.lock().unwrap();
                hooks.asked_for.unwrap_or(most)
            };
            let said = tokio::time::timeout(most, said).await;
            match said.unwrap_or_else(|_| failed("The site didn't answer within 2 minutes.")) {
                Ok((said, _)) => return Ok(Asked::Said(said)),
                Err(End::Failed(_)) if ask.offline => return Err(plain(OFFLINE)),
                // An older plugin doesn't take the question.
                Err(End::Failed(m))
                    if m.contains("since is not") || m.contains("last_user is not") =>
                {
                    return Err(plain(OLD_PLUGIN));
                }
                Err(End::Failed(m)) if ask.refused => return Err(plain(m)),
                Err(End::Failed(m)) => m,
                Err(_) => return Err(plain("Stopped.")),
            }
        };
        let load = self.load_page(site, &site.url, 64 * 1024).await;
        if !load.answered && !self.online(site, load.started).await {
            return Err(plain(OFFLINE));
        }
        let lost = self.site(site.id)?.sign_in_again;
        Ok(Asked::Not {
            sign_in: load.up && lost,
            why: match load.up {
                true if lost => SIGN_IN.into(),
                false if why.is_empty() => load.said,
                _ => why,
            },
            date: load.date,
        })
    }

    /// The first screen of a restore by hand.
    pub(super) fn look_by_hand(
        &self,
        look: RestoreLook,
        list: &List,
        url: &str,
        asked: Option<Asked>,
    ) -> Result<RestoreLook, SiteError> {
        let (reason, sign_in, date) = match asked {
            Some(Asked::Not { why, sign_in, date }) => (why, sign_in, date),
            _ => (NOT_HERE.into(), false, None),
        };
        let older = list.layout["address"].is_null();
        if !older {
            base_of(list, url)?;
        }
        Ok(RestoreLook {
            by_hand: true,
            reason,
            sign_in,
            older,
            clock: clock_off(date, self.now()),
            ..look
        })
    }

    /// Restore a site that can't be asked. Answers when the restore waits for its file to be saved and uploaded.
    pub async fn start_restore_by_hand(
        self: &Arc<Self>,
        backup: i64,
        what: What,
        config: bool,
        name: &str,
    ) -> Result<i64, SiteError> {
        let (b, site) = self.may_restore(backup)?;
        let wants = site.as_ref().map_or(&b.site_name, |s| &s.name);
        if name.trim() != wants.trim() {
            return Err(plain("That isn't the name of the site."));
        }
        let list = self.restorable(&b)?;
        if list.layout["address"].is_null() {
            return Err(plain(
                "This backup was made by an older plugin, which didn't note what a restore through a file has to know.",
            ));
        }
        let hand = Hand {
            base: base_of(&list, &b.site_url)?,
            config_up: list.layout["folders"]["config"] == "..",
            ..Default::default()
        };
        // Not the window's to decide: a site that can be asked is restored the other way.
        if let Some(s) = &site {
            match self.ask_site(s, &list, &b).await? {
                Asked::Said(_) => return Err(plain(ANSWERS)),
                Asked::Not { date, .. } if clock_off(date, self.now()) >= DAY - HOUR => {
                    return Err(plain(
                        "The server's clock is a day ahead, so the restore file would be over at once. Ask your host to set it.",
                    ));
                }
                Asked::Not { .. } => {}
            }
        }
        let site = match site {
            Some(s) => s.id,
            None => self.add_site_of(&b)?,
        };
        let busy = self.backups.busy.lock().unwrap();
        self.nothing_else(&busy, site)?;
        if self.restore_open(site) {
            return Err(plain(IN_THE_WAY));
        }
        let hand = serde_json::to_string(&hand).expect("plain struct");
        let now = self.now();
        let id = self.db(|c| {
            c.execute(
                "UPDATE backups SET site_id = ?1 WHERE site_id IS NULL AND site_url = ?2",
                params![site, b.site_url],
            )?;
            c.execute(
                "INSERT INTO restores (backup_id, backup_at, site_id, what, config, work, started_at, state, waits, hand)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'waiting', 'upload', ?8)",
                params![b.id, b.started_at, site, what.as_str(), config && what != What::Database, store::random_name(), now, hand],
            )?;
            Ok(c.last_insert_rowid())
        })?;
        drop(busy);
        self.backups_changed();
        Ok(id)
    }

    /// The site of a backup, from what the backup says: one that needs a sign-in.
    fn add_site_of(&self, b: &Backup) -> Result<i64, SiteError> {
        self.add_site_list(&[crate::onboarding::Line {
            url: b.site_url.clone(),
            name: b.site_name.clone(),
            ..Default::default()
        }])?;
        self.site_at(&b.site_url)?
            .map(|s| s.id)
            .ok_or_else(|| plain("The address of this backup isn't one of a site."))
    }

    pub(super) fn site_at(&self, url: &str) -> Result<Option<Site>, SiteError> {
        let url = normalize_url(url).map_err(|_| plain("The site has no address."))?;
        let id = self.db(|c| crate::sites::find_by_url(c, &url_string(&url)))?;
        id.map(|id| self.site(id)).transpose()
    }

    /// One that waits for this, and isn't at it already.
    fn waiting(&self, id: i64, what: &str) -> Result<Restore, SiteError> {
        self.pressed(id)?
            .filter(|r| r.hand.is_some() && r.state == "waiting" && r.waits == what)
            .ok_or_else(|| plain("The restore doesn't wait for this any more."))
    }

    /// Make the file for a restore. Nothing changes before it is saved, so an earlier one stays good if a person thinks again.
    pub fn new_restore_file(&self, id: i64) -> Result<NewFile, SiteError> {
        let r = self.waiting(id, "upload")?;
        let hand = r.hand.unwrap_or_default();
        let b = self.backup_row(r.backup_id.unwrap_or(0))?;
        let list = self.restorable(&b)?;
        let mut bytes = Zeroizing::new([0u8; 32]);
        getrandom::fill(&mut bytes[..]).expect("the system has random numbers");
        let secret = Zeroizing::new(hex(&bytes[..]));
        let expires = self.now() + DAY;
        let known = json!({
            "url": hand.base,
            "https": hand.base.starts_with("https://"),
            "prefix": list.prefix,
            "users": list.layout["users"],
            "usermeta": list.layout["usermeta"],
            "multisite": list.multisite,
            "layout": list.layout,
        });
        let sha256 = hex(&Sha256::digest(secret.as_bytes()));
        let content = filled(FILE, &sha256, expires, &r.work, &known);
        Ok(NewFile {
            name: format!("wpshq-restore-{}.php", store::random_name()),
            content: content.ok_or_else(|| {
                plain("The restore file couldn't be made from this backup. Nothing was changed.")
            })?,
            secret,
            expires,
        })
    }

    /// Save it in a folder of this computer, always under its own name. From now on it is the one that counts.
    pub fn save_restore_file(
        &self,
        id: i64,
        file: &NewFile,
        folder: &Path,
    ) -> Result<(), SiteError> {
        let r = self.waiting(id, "upload")?;
        let mut hand = r.hand.unwrap_or_default();
        let path = folder.join(&file.name);
        let write = || -> std::io::Result<()> {
            let mut f = std::fs::File::create_new(&path)?;
            f.write_all(file.content.as_bytes())?;
            f.sync_all()
        };
        write().map_err(|e| {
            let _ = std::fs::remove_file(&path);
            plain(format!(
                "The file couldn't be saved in {}: {e}",
                folder.display()
            ))
        })?;
        let mut before = hand.clone();
        let address = format!("{}/{}", hand.base, file.name);
        hand.file.clone_from(&file.name);
        hand.path = path.display().to_string();
        hand.sha256 = hex(&Sha256::digest(file.content.as_bytes()));
        let hand = serde_json::to_string(&hand).expect("plain struct");
        let saved = self
            .save_named(&secret_name(id), &*file.secret)
            .and_then(|()| {
                self.db(|c| {
                    c.execute(
                        "UPDATE restores SET hand = ?2, address = ?3, expires_at = ?4, message = '' WHERE id = ?1 AND ended_at IS NULL",
                        params![id, hand, address, file.expires],
                    )
                })
            });
        if let Err(e) = saved {
            let _ = std::fs::remove_file(&path);
            return Err(e);
        }
        // A second one beside it would only be mixed up with this one.
        forget_copy(&mut before);
        self.backups_changed();
        Ok(())
    }

    /// The person says the file is on the site. The restore asks it, and goes on or says what is wrong.
    pub fn restore_uploaded(self: &Arc<Self>, id: i64) -> Result<(), SiteError> {
        let r = self.waiting(id, "upload")?;
        if r.address.is_empty() {
            return Err(plain("Save the restore file first."));
        }
        self.press(&r, None)
    }

    /// What a person agrees to: the database, and what is in it. `which`: the one they chose, if they did. Tells the site
    /// which one it is, and changes nothing else there.
    pub async fn look_at_hand(
        self: &Arc<Self>,
        id: i64,
        which: Option<String>,
        typed: Option<Typed>,
    ) -> Result<HandLook, SiteError> {
        let r = self.waiting(id, "confirm")?;
        let (_open, stop) = watch::channel(false);
        let mut run = Run::new(self.clone(), r, stop);
        run.ask.quick = true;
        match run.look_by_hand(which, typed).await {
            Ok(look) => Ok(look),
            Err(End::Wait(waits, m)) => {
                run.waits_for(waits, &m)?;
                Err(plain(m))
            }
            Err(e) => Err(e.told()),
        }
    }

    /// The person agreed to what they saw: this database on this server.
    pub fn confirm_restore(
        self: &Arc<Self>,
        id: i64,
        database: &str,
        host: &str,
    ) -> Result<(), SiteError> {
        let r = self.waiting(id, "confirm")?;
        let mut hand = r.hand.clone().unwrap_or_default();
        match &mut hand.database {
            Some(d) if d.name == database && d.host == host => d.agreed = true,
            _ => return Err(plain("Choose the database first.")),
        }
        self.save_hand(id, &hand)?;
        self.press(&r, None)
    }

    /// The password again, after the app was closed.
    pub fn restore_password(self: &Arc<Self>, id: i64, password: String) -> Result<(), SiteError> {
        let password = Zeroizing::new(password);
        let r = self.waiting(id, "login")?;
        let d = r.hand.as_ref().and_then(|h| h.database.clone());
        let d = d.ok_or_else(|| plain("Choose the database first."))?;
        let typed = Typed {
            name: d.name,
            user: d.user,
            password,
            host: d.host,
        };
        self.backups.typed.lock().unwrap().insert(id, typed);
        self.press(&r, None)
    }

    fn save_hand(&self, id: i64, hand: &Hand) -> Result<(), SiteError> {
        let hand = serde_json::to_string(hand).expect("plain struct");
        self.db(|c| {
            c.execute(
                "UPDATE restores SET hand = ?2 WHERE id = ?1",
                params![id, hand],
            )
        })?;
        Ok(())
    }

    /// What of an ended restore is only on this computer.
    pub(super) fn forget_hand(&self, r: &Restore) {
        self.backups.typed.lock().unwrap().remove(&r.id);
        if let Some(mut hand) = r.hand.clone() {
            forget_copy(&mut hand);
            let _ = self.save_hand(r.id, &hand);
        }
    }

    /// One by hand that nobody finished in its day: its file is called once more, so that it goes.
    pub(super) fn end_old_by_hand(self: &Arc<Self>) {
        let now = self.now();
        let sql = "r.ended_at IS NULL AND r.hand <> '' AND r.state IN ('waiting', 'stopped') AND max(r.expires_at, r.started_at + ?2) <= ?1";
        let Ok(old) = self.db(|c| select(c, sql, [now + BEFORE_END, DAY])) else {
            return;
        };
        for r in old
            .into_iter()
            .filter(|r| r.switched_at.is_none() && !matches!(&*r.step, "switch" | "undo"))
        {
            // Without its password the file cleans nothing up. It deletes itself when it is asked after its end, by the
            // site's clock.
            let login = r.hand.as_ref().and_then(|h| h.database.as_ref());
            if login.is_some_and(|d| d.which == "typed")
                && !self.backups.typed.lock().unwrap().contains_key(&r.id)
                && now < r.expires_at().max(r.started_at + DAY) + HOUR
            {
                continue;
            }
            // Not another question: nobody may be there to type a password.
            let asked = self.db(|c| {
                c.execute(
                    "UPDATE restores SET waits = 'login', state = 'waiting' WHERE id = ?1",
                    [r.id],
                )
            });
            if asked.is_ok() {
                let _ = self.discard_restore(r.id);
            }
        }
    }
}

impl Run {
    pub(super) fn by_hand(&self) -> bool {
        self.row.hand.is_some()
    }

    fn hand(&mut self) -> &mut Hand {
        self.row.hand.get_or_insert_default()
    }

    fn save_hand(&self) -> Go<()> {
        let hand = self.row.hand.clone().unwrap_or_default();
        Ok(self.core().save_hand(self.row.id, &hand)?)
    }

    /// The login that goes along with every request, if one was typed in.
    pub(super) fn typed(&self) -> Option<Value> {
        let d = self.row.hand.as_ref()?.database.as_ref()?;
        let all = self.core().backups.typed.lock().unwrap();
        (d.which == "typed").then(|| all.get(&self.row.id).map(Typed::json))?
    }

    pub(super) fn waits_for(&self, what: &'static str, message: &str) -> Result<(), SiteError> {
        self.core().db(|c| {
            c.execute(
                "UPDATE restores SET state = 'waiting', waits = ?2, message = ?3 WHERE id = ?1 AND ended_at IS NULL",
                params![self.row.id, what, message],
            )
        })?;
        self.core().backups_changed();
        Ok(())
    }

    /// The file a person uploaded: the first word to it. An answer that isn't its own is told, and it stays as it is.
    pub(super) async fn open_by_hand(&mut self) -> Go<()> {
        let wait = |m: String| Err(End::Wait("upload", m));
        if self.row.address.is_empty() {
            return wait(String::new());
        }
        let mut tries = 0;
        let said = loop {
            let (got, began) = self.knock(json!({ "do": "open" }).to_string()).await?;
            tries += 1;
            let why = match got {
                Err(e) => {
                    let site = self.core().site(self.row.site_id)?;
                    if !self.ask.is_online(&site, began).await? {
                        continue;
                    }
                    format!(
                        "The site's server doesn't answer. {} The file can only work when it does.",
                        e.message
                    )
                }
                Ok(reply) => match reply.json::<Value>() {
                    Some(v) if reply.status == 200 && v.is_object() => match No::of(&v) {
                        None => break v,
                        Some(no) if no.error == "busy" => no.text(),
                        Some(no) => return wait(not_open(&no)),
                    },
                    _ if reply.status == 404 => {
                        return wait(not_the_file(&self.row.address, &reply));
                    }
                    _ => not_the_file(&self.row.address, &reply),
                },
            };
            if tries >= 3 {
                return wait(why);
            }
            self.ask.sleep(wait_for(tries)).await?;
        };
        if !said["here"].is_object() {
            return wait(STRANGE.into());
        }
        self.hand().opened = true;
        self.save_hand()?;
        self.outside = rows(&said["outside"])
            .filter_map(Value::as_str)
            .map(String::from)
            .collect();
        Ok(())
    }

    /// The first thing of every run: the new file, if it waited for one. True: what the restore put on the site is gone.
    pub(super) async fn begin_by_hand(&mut self) -> Go<bool> {
        let cleaning = matches!(self.row.step.as_str(), "keep" | "discard");
        let mut lost = false;
        // Cleaning up needs no word before it, and must not make a folder anew.
        if self.row.waits == "upload" && !cleaning {
            let before = self.row.hand.as_ref().is_some_and(|h| h.opened);
            self.open_by_hand().await?;
            if before && !self.row.before_switch() {
                let said = self.sure(json!({ "do": "state" })).await?;
                lost = said["phase"] == "0";
            }
        }
        self.save("waits = ?2", "")?;
        Ok(lost)
    }

    /// The backup's wp-config.php, as the file takes it.
    fn config_piece(&mut self, list: &List) -> Go<Option<Value>> {
        let root = match self.hand().config_up {
            true => "config",
            false => "wordpress",
        };
        let Some(f) = list
            .files
            .iter()
            .find(|f| f.root == root && f.path == CONFIG)
        else {
            return Ok(None);
        };
        let core = self.core().clone();
        let b = core.backup_row(self.row.backup_id.unwrap_or(0))?;
        let mut from = core.open_store(&b)?;
        let mut data = vec![];
        for p in &f.pieces {
            data.extend(from.piece(&list.packs, Kind::File, p)?);
        }
        Ok(Some(packed(&data, true)))
    }

    /// Which databases open, and what `use` says to one of them. `None`: it wasn't asked for one that opens.
    async fn choose(
        &mut self,
        list: &List,
        which: Option<&str>,
        typed: Option<&Typed>,
    ) -> Go<(Value, Option<Result<Chosen, No>>)> {
        let mut args = json!({});
        if let Some(c) = self.config_piece(list)? {
            args["config"] = c;
        }
        if let Some(t) = typed {
            args["typed"] = t.json();
        }
        let logins = self
            .sure(with(args.clone(), json!({ "do": "login" })))
            .await?;
        let opens = |k: &str| logins[k]["opens"] == true;
        let same = |a: &str, b: &str| {
            ["name", "host"]
                .iter()
                .all(|k| logins[a][k] == logins[b][k])
        };
        let which = match which {
            Some(w) => Some(w),
            None if typed.is_some() => Some("typed"),
            None if opens("site") && opens("backup") => same("site", "backup").then_some("site"),
            None => ["site", "backup"].into_iter().find(|k| opens(k)),
        };
        let Some(which) = which.filter(|w| opens(w)) else {
            return Ok((logins, None));
        };
        let ask = json!({ "do": "use", "which": which, "replace": self.row.config });
        let said = self.door(with(args, ask)).await?;
        let l = &logins[which];
        let text = |k: &str| l[k].as_str().unwrap_or_default().to_owned();
        let chosen = said.map(|v| Chosen {
            which: which.into(),
            name: text("name"),
            host: text("host"),
            user: text("user"),
            config: v["config"].as_str().unwrap_or_default().into(),
            agreed: false,
        });
        Ok((logins, Some(chosen)))
    }

    async fn look_by_hand(&mut self, which: Option<String>, typed: Option<Typed>) -> Go<HandLook> {
        let core = self.core().clone();
        let id = self.row.id;
        let b = core.backup_row(self.row.backup_id.unwrap_or(0))?;
        let list = core.restorable(&b)?;
        // Again, for what it says of the folders.
        self.open_by_hand().await?;
        let had = self.hand().database.take();
        let typed = typed.or_else(|| core.backups.typed.lock().unwrap().get(&id).cloned());
        let before = had.as_ref().map(|d| d.which.clone());
        let which = which.or(before.filter(|w| w != "typed" || typed.is_some()));
        let (logins, used) = self.choose(&list, which.as_deref(), typed.as_ref()).await?;
        let login = |k: &str| {
            let mut l: Login = serde_json::from_value(logins[k].clone()).ok()?;
            if !l.opens {
                l.why = why_not(&l);
            }
            Some(l)
        };
        let mut look = HandLook {
            site: login("site"),
            backup: login("backup"),
            typed: login("typed"),
            outside: self.outside.clone(),
            admins: returning(&list, &Value::Null),
            ..Default::default()
        };
        let chosen = match used {
            None => None,
            Some(Err(no)) => {
                look.error = no.text();
                None
            }
            Some(Ok(c)) => Some(c),
        };
        // Only a password that opens something is worth keeping, and only while it is the one in use.
        match (&chosen, typed) {
            (Some(c), Some(t)) if c.which == "typed" => {
                core.backups.typed.lock().unwrap().insert(id, t);
            }
            _ => drop(core.backups.typed.lock().unwrap().remove(&id)),
        }
        self.hand().database.clone_from(&chosen);
        self.save_hand()?;
        if chosen.is_none() {
            return Ok(look);
        }
        let said = self.sure(json!({ "do": "tables" })).await?;
        look.tables = rows(&said["tables"]).count() as u64;
        look.others = rows(&said["left_out"])
            .filter_map(|t| t["path"].as_str())
            .map(String::from)
            .collect();
        if look.tables > 0 {
            let last = list.people["last"].as_i64().unwrap_or(0);
            let ask = json!({ "do": "gained", "since": since(&list, &b), "last_user": last });
            // Damaged tables can't be counted, and that is no reason against a restore.
            if let Ok(said) = self.door(ask).await? {
                look.gained = serde_json::from_value(said["gained"].clone()).ok();
                look.admins = returning(&list, &said["people"]);
                look.files_only = Ties::of(&said).text();
            }
        }
        if !list.left.is_empty() {
            let ids = rows(&list.roots).filter_map(|r| r["id"].as_str());
            let roots: Vec<_> = ids.map(String::from).collect();
            // It is only to know: a site that can't be listed can still be restored.
            let now = match self.listing(&roots).await {
                Err(End::Failed(_) | End::Refused(_)) => None,
                now => Some(now?),
            };
            let gone = now.map(|now| gone_of(&list, &now));
            if let Some(gone) = &gone {
                self.core().note_gone(b.id, gone)?;
            }
            look.left_out = Some(LeftOut::of(&list, gone.as_deref()));
        }
        look.database = chosen;
        Ok(look)
    }

    /// Before anything is sent: the database is still the one the person agreed to.
    pub(super) async fn agreed(&mut self, list: &List) -> Go<()> {
        let again = |m: &str| Err(End::Wait("confirm", m.into()));
        let Some(d) = self.hand().database.clone().filter(|d| d.agreed) else {
            return again("");
        };
        let core = self.core().clone();
        let typed = {
            core.backups
                .typed
                .lock()
                .unwrap()
                .get(&self.row.id)
                .cloned()
        };
        if d.which == "typed" && typed.is_none() {
            return Err(End::Wait("login", PASSWORD.into()));
        }
        let (logins, used) = self.choose(list, Some(&d.which), typed.as_ref()).await?;
        match used {
            Some(Ok(now))
                if (Chosen {
                    agreed: true,
                    ..now.clone()
                }) == d =>
            {
                Ok(())
            }
            Some(Err(no)) => no.end(),
            // It opened a moment ago, as they saw.
            None if d.which == "typed" => {
                let l: Login = serde_json::from_value(logins["typed"].clone()).unwrap_or_default();
                Err(End::Wait("login", why_not(&l)))
            }
            None if logins[&d.which]["name"] == d.name.as_str() => {
                failed("The site's database doesn't answer any more. Continue when it does.")
            }
            _ => {
                self.hand().database = None;
                self.save_hand()?;
                again(LOOK_AGAIN)
            }
        }
    }

    /// What `backup-start` says of a site that can be asked, from the file.
    pub(super) async fn start(&mut self, list: &List) -> Go<Start> {
        if !self.by_hand() {
            return Start::ask(&mut self.ask).await;
        }
        let said = self.sure(json!({ "do": "tables" })).await?;
        let Some(tables) = said["tables"].as_array().cloned() else {
            return failed(STRANGE);
        };
        let roots = rows(&list.roots).filter_map(|r| r["id"].as_str());
        Ok(Start::by_hand(
            said,
            roots.map(String::from).collect(),
            tables,
        ))
    }

    /// Every page of every root.
    pub(super) async fn listing(&mut self, roots: &[String]) -> Go<Listing> {
        if !self.by_hand() {
            return self.ask.list(roots).await;
        }
        let mut out = Listing::default();
        for root in roots {
            let mut after: Option<String> = None;
            loop {
                let ask = json!({ "do": "files", "root": root, "after": after, "limit": 2000 });
                let page = self.sure(ask).await?;
                let next = out.take(root, &page, after.as_deref())?;
                let n = out.files.len() as u64;
                self.core().backup_at(self.ask.id(), |b| b.done = n);
                match next {
                    None => break,
                    next => after = next,
                }
            }
        }
        Ok(out)
    }

    /// The site is switched, and with its database every sign-in ended. Its file stays for a day from now on.
    pub(super) fn switched_by_hand(&mut self) -> Go<()> {
        let until = self.core().now() + DAY;
        let (id, site, files) = (self.row.id, self.row.site_id, self.row.what == "files");
        self.core().db(|c| {
            c.execute(
                "UPDATE restores SET expires_at = max(expires_at, ?2) WHERE id = ?1 AND switched_at IS NULL",
                params![id, until],
            )?;
            match files {
                true => Ok(()),
                false => crate::sites::set_sign_in_again(c, site, true),
            }
        })?;
        Ok(())
    }

    /// What a 404 of the file means. `Ok`: it has done what was asked, or can't be asked any more.
    pub(super) fn file_gone(&self) -> Go<Result<Value, No>> {
        let opened = self.row.hand.as_ref().is_some_and(|h| h.opened);
        match self.row.step.as_str() {
            // It deletes itself last of all. If nobody ever opened it there is nothing on the site.
            "keep" | "discard" if self.lost || !opened => Ok(Ok(json!({ "done": true }))),
            "keep" | "discard" => Ok(Err(No {
                error: "gone".into(),
                at: String::new(),
            })),
            _ => Err(End::Wait("upload", FILE_GONE.into())),
        }
    }

    /// End it: by a person, or because its day is over. What stays on the site is said.
    pub(super) async fn clean_by_hand(&mut self, how: &'static str, end: &str) -> Go<()> {
        self.on_its_way();
        // Asked for before, and the person goes on without it.
        let without = self.row.waits == "login" && self.typed().is_none();
        let opened = self.hand().opened;
        self.step(how, 0)?;
        self.ask.quick = !opened;
        if opened {
            self.clear().await?;
        }
        let core = self.core().clone();
        let mut said = vec![];
        let over = self.row.expires_at().max(self.row.started_at + DAY) - BEFORE_END;
        if self.row.switched_at.is_none() && core.now() >= over {
            said.push(TIME_OVER.to_owned());
        }
        let mut refused = false;
        let gone = match self.row.address.is_empty() {
            true => true,
            false => match self.until_done(how).await {
                Ok(Ok(())) => true,
                Err(End::Wait("login", _)) if without && how == "discard" => {
                    refused = true;
                    false
                }
                Err(e @ (End::Killed | End::Wait(..))) => return Err(e),
                Ok(Err(no)) if how == "keep" && no.error != "gone" => {
                    return failed(format!("{} {NOT_CONFIRMED}", no.text()));
                }
                Err(End::Failed(m) | End::Refused(m)) if how == "keep" => {
                    return failed(format!("{m} {NOT_CONFIRMED}"));
                }
                _ => false,
            },
        };
        let file = self.hand().file.clone();
        if refused {
            said.push(format!(
                "Without the password the site couldn't clean up. Delete the file {file}, the folder wpshq-restore-{} in wp-content, and tables that begin with wpshqn_.",
                self.row.work
            ));
        } else if !gone && opened {
            said.push(format!(
                "The file {file} doesn't answer any more, so WP Sites HQ can't tell whether the restore's own things are gone. Delete the folder wpshq-restore-{} in wp-content if it is there, and tables that begin with wpshqn_ or wpshqo_.",
                self.row.work
            ));
        } else if !gone {
            said.push(format!(
                "The site doesn't answer. If you uploaded the file {file}, delete it."
            ));
        } else if self.file_left {
            said.push(format!(
                "Delete the file {file} from the site's folder: it couldn't delete itself. It answers nobody but this restore."
            ));
        }
        core.restore_ended(&self.row, end, &said.join(" "))?;
        Ok(())
    }

    /// The file wants the password of the database that was typed in.
    pub(super) fn wants_password(&self, no: &No) -> Option<End> {
        let d = self.row.hand.as_ref()?.database.as_ref();
        let typed = d.is_some_and(|d| d.which == "typed");
        let m = match no.error.as_str() {
            "need_login" if typed => PASSWORD,
            "no_database" if typed => {
                "The database doesn't open with this password. Type it again."
            }
            _ => return None,
        };
        Some(End::Wait("login", m.into()))
    }

    /// A restored site that isn't there to go on with: the folder of the restore is gone.
    pub(super) async fn lost_by_hand(&mut self) -> Go<()> {
        self.row.step = "discard".into();
        self.sweep("discard").await?;
        self.core().restore_ended(&self.row, "failed", LOST_WORK)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HASH: &str = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    const NAME: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn each_piece_is_there_once_and_nothing_is_made_otherwise() {
        let known = json!({ "url": "https://a.example" });
        let fill = |file: &str| filled(file, HASH, 42, NAME, &known);
        for piece in [GUARD, SECRET, EXPIRES, WORK, HAND] {
            assert_eq!(FILE.matches(piece).count(), 1, "{piece}");
            assert!(fill(&FILE.replace(piece, "")).is_none(), "{piece}");
            assert!(fill(&FILE.replace(piece, &piece.repeat(2))).is_none());
        }
        assert!(fill(&FILE.replace('\n', "\r\n")).is_none(), "line ends");
        assert!(
            fill(&FILE.replacen('\n', "\r\n", 1)).is_none(),
            "one of them"
        );
        let out = fill(FILE).unwrap();
        assert!(out.contains(&format!("const WPSHQ_RESTORE_SECRET  = '{HASH}';")));
        assert!(out.contains("const WPSHQ_RESTORE_EXPIRES = 42;"));
        assert!(out.contains(&format!("const WPSHQ_RESTORE_WORK    = '{NAME}';")));
        assert!(!out.contains(GUARD));
        // Everything else is as it was.
        assert_eq!(
            out.lines().count(),
            FILE.lines().count() - GUARD.lines().count()
        );
        for (hash, name) in [("'; evil(); '", NAME), (HASH, "../../x"), ("", NAME)] {
            assert!(filled(FILE, hash, 42, name, &known).is_none());
        }
    }

    #[test]
    fn what_a_hacked_site_calls_itself_stays_data() {
        let evil = "'; system('x'); ?> <?php \0 \r\n */ // \" ` $x ${x} \u{2028} const WPSHQ_RESTORE_HAND = '';";
        let known = json!({ "url": evil, "layout": { "folders": { evil: evil } } });
        let out = filled(FILE, HASH, 42, NAME, &known).unwrap();
        let line = out.lines().find(|l| l.contains("RESTORE_HAND = ")).unwrap();
        let value = line.split('\'').nth(1).unwrap();
        assert!(
            value
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b))
        );
        let back: Value = serde_json::from_slice(&B64.decode(value).unwrap()).unwrap();
        assert_eq!(back, known);
        // Nothing of it is anywhere else in the file.
        assert_eq!(
            out.replace(value, "").matches("system(").count(),
            FILE.matches("system(").count()
        );
        let long = json!({ "url": "x".repeat(MOST_KNOWN) });
        assert!(filled(FILE, HASH, 42, NAME, &long).is_none());
    }

    #[test]
    fn the_file_only_goes_to_the_sites_own_host() {
        let base = |address: &str, site: &str| {
            let list = List {
                layout: json!({ "address": address }),
                ..Default::default()
            };
            base_of(&list, site).ok()
        };
        let site = "https://shop.example";
        assert_eq!(base("https://shop.example/", site).unwrap(), site);
        assert_eq!(
            base("https://shop.example/wp", site).unwrap(),
            "https://shop.example/wp"
        );
        assert!(base("http://127.0.0.1:8080", "http://127.0.0.1:8080").is_some());
        for (other, site) in [
            ("https://www.shop.example", site),
            ("https://evil.example", site),
            ("https://shop.example:8443", site),
            ("http://shop.example", site),
            ("http://shop.example", "http://shop.example"),
            ("https://a:b@shop.example", site),
            ("https://shop.example/?x=", site),
            ("https://shop.example/#", site),
            ("ftp://shop.example", site),
            ("", site),
        ] {
            assert_eq!(base(other, site), None, "{other}");
        }
    }

    #[test]
    fn a_network_is_counted_by_its_tables() {
        let mut list = List {
            prefix: "wp_".into(),
            tables: [
                "wp_options",
                "wp_2_options",
                "wp_13_options",
                "wp_x_options",
                "wp_2_posts",
            ]
            .map(|name| store::TableEntry {
                name: name.into(),
                ..Default::default()
            })
            .into(),
            ..Default::default()
        };
        assert_eq!(network(&list), 0);
        list.multisite = true;
        assert_eq!(network(&list), 3);
    }
}
