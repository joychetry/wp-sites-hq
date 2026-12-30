// SPDX-License-Identifier: GPL-3.0-or-later
//! Alerts in Telegram, by a bot the person made. The bot's token is part of every address, so
//! no error of the network library and no text from Telegram gets out of here.
//!
//! The chat is found with a code that is used once: the person opens a link that makes them
//! send it to the bot, and the app looks for it in the bot's messages. Other programs may use
//! the same bot, so looking never confirms a message (no `offset`), never changes which ones
//! the bot gets (no `allowed_updates`) and never touches a webhook.

use super::{Failed, How, LONGEST, Settings, failed};
use crate::Core;
use crate::alerts::tidy;
use crate::connect::{SiteError, plain};
use base64::Engine as _;
use rusqlite::params;
use serde::Serialize;
use serde_json::{Value, json};
use std::time::Duration;
use zeroize::Zeroizing;

/// The token comes right behind it.
pub const API: &str = "https://api.telegram.org/bot";
/// Telegram's limit for one message, counted as it counts: in UTF-16.
pub(super) const MAX: usize = 4096;

/// Longer than 3 seconds apart: closer ones are held open by Telegram, and that would end the
/// request of another program that waits for the same bot's messages.
const LOOK_EVERY: Duration = Duration::from_millis(if cfg!(test) { 20 } else { 4000 });
const LOOK_FOR: Duration = Duration::from_secs(180);
/// Telegram gives this many waiting messages at most, oldest first.
const PAGE: usize = 100;

const NOT_A_TOKEN: &str =
    "This isn't a bot token. One looks like 123456789:ABC-DEF1234ghIkl-zyx57W2v1u123ew11.";

/// A bot whose chat is being chosen. Only here until it is saved or the dialog closes.
pub(crate) struct Setup {
    /// The channel that is edited.
    of: Option<i64>,
    token: Zeroizing<String>,
    bot: String,
    code: String,
    /// Goes up with each wait: only the last one goes on, or they would ask too often together.
    waits: u32,
}

/// What the window shows of a bot. Never its token.
#[derive(Debug, Clone, Serialize)]
pub struct Bot {
    pub name: String,
    /// Without the @.
    pub bot: String,
    /// Opens the chat with the bot, or asks which group to add it to. With the code in it.
    pub link: String,
    pub group_link: String,
    /// Why the chat can't be found this way, if so.
    pub blocked: Option<Blocked>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocked {
    /// The bot hands its messages to another program.
    Webhook,
    /// More messages wait for another program than Telegram shows at once.
    Full,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum Looked {
    Found {
        chat: String,
        chat_name: String,
        group: bool,
    },
    TimedOut,
    Blocked {
        why: Blocked,
    },
    /// The dialog was closed, or another look began.
    Stopped,
}

/// The token as it may become part of an address.
pub(super) fn token(typed: &str) -> Result<Zeroizing<String>, String> {
    let t = typed.trim();
    let right = t.split_once(':').is_some_and(|(id, key)| {
        (1..=20).contains(&id.len())
            && !id.starts_with('0')
            && id.bytes().all(|b| b.is_ascii_digit())
            && (20..=59).contains(&key.len())
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    if right {
        Ok(Zeroizing::new(t.into()))
    } else {
        Err(NOT_A_TOKEN.into())
    }
}

fn is_name(s: &str) -> bool {
    (3..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Check and tidy what the window sent about the chat.
pub(super) fn checked(s: &Settings) -> Result<Settings, String> {
    let chat = s.chat.trim();
    if chat.is_empty() {
        return Err("Choose the chat first.".into());
    }
    let right = match chat.strip_prefix('@') {
        Some(name) => is_name(name),
        None => chat.len() <= 17 && chat.parse::<i64>().is_ok_and(|n| n != 0),
    };
    if !right {
        return Err(
            "A chat ID is a number, like -1001234567890, or a public name, like @mychannel.".into(),
        );
    }
    Ok(Settings {
        sign: s.sign,
        chat: chat.into(),
        chat_name: tidy(&s.chat_name, 60),
        bot: if is_name(&s.bot) {
            s.bot.clone()
        } else {
            String::new()
        },
        ..Default::default()
    })
}

/// Telegram makes links of names, addresses, commands and tags in plain text by itself. A sign
/// nobody sees (word joiner) behind what they begin with stops that.
pub(super) fn quiet(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut all = s.chars().peekable();
    while let Some(c) = all.next() {
        out.push(c);
        if "@/.#$".contains(c) && all.peek().is_some_and(|n| !n.is_whitespace()) {
            out.push('\u{2060}');
        }
    }
    out
}

fn chat_name(chat: &Value) -> String {
    let of = |k: &str| chat[k].as_str().unwrap_or_default();
    let name = match of("title") {
        "" => format!("{} {}", of("first_name"), of("last_name")),
        title => title.into(),
    };
    tidy(&name, 60)
}

/// The chat somebody sent the code to the bot in. Everything else anybody wrote is passed over.
fn with_code(updates: &[Value], bot: &str, code: &str) -> Option<Looked> {
    updates.iter().find_map(|u| {
        let m = &u["message"];
        let (command, said) = m["text"].as_str()?.split_once(' ')?;
        let to = command.strip_prefix("/start")?;
        let ours = to.is_empty()
            || to
                .strip_prefix('@')
                .is_some_and(|b| b.eq_ignore_ascii_case(bot));
        let chat = &m["chat"];
        let group = match chat["type"].as_str()? {
            "private" => false,
            "group" | "supergroup" => true,
            _ => return None,
        };
        (ours && said == code).then_some(Looked::Found {
            chat: chat["id"].as_i64()?.to_string(),
            chat_name: chat_name(chat),
            group,
        })
    })
}

/// Telegram's no, in our own words.
fn refused(status: u16, said: &Value) -> Failed {
    let why = said["description"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_lowercase();
    match status {
        401 | 404 => failed(
            How::Final,
            "Telegram doesn't know this bot token. Copy the one @BotFather shows for the bot now.",
        ),
        403 => failed(
            How::Final,
            "The bot can't write in this chat: it was blocked, removed or never started there. Start or add it again.",
        ),
        400 if why.contains("chat not found") => failed(
            How::Final,
            "Telegram can't find this chat for the bot. Choose the chat again, or check its ID.",
        ),
        400 if why.contains("rights") => failed(
            How::Later,
            "The bot isn't allowed to write in this chat. In a channel it must be an administrator.",
        ),
        429 => {
            let wait = said["parameters"]["retry_after"].as_i64().unwrap_or(60);
            failed(
                How::Wait(wait.clamp(1, LONGEST)),
                "Telegram asks to wait: too many messages.",
            )
        }
        _ => failed(
            How::Later,
            format!("Telegram didn't take the message (error {status})."),
        ),
    }
}

impl Core {
    /// Ask Telegram one thing: the answer's status and what it says.
    async fn telegram(&self, key: &str, method: &str, body: Value) -> Result<(u16, Value), Failed> {
        // Again, whatever was saved.
        let key = token(key).map_err(|e| failed(How::Final, e))?;
        let url = Zeroizing::new(format!("{}{}/{method}", self.feeds.telegram, *key));
        let url = reqwest::Url::parse(&url).map_err(|_| failed(How::Final, NOT_A_TOKEN))?;
        let answer = super::post("Telegram", url, &body).await?;
        let status = answer.status().as_u16();
        Ok((status, answer.json().await.unwrap_or_default()))
    }

    /// Send a text to the chat in `s`. A group that became a supergroup has a new ID: it is
    /// taken once, and written down for every channel that sends there.
    pub(super) async fn to_telegram(
        &self,
        s: &mut Settings,
        key: &str,
        text: String,
    ) -> Result<Vec<String>, Failed> {
        let mut moved = false;
        loop {
            let chat = s.chat.parse::<i64>().map_or(json!(s.chat), |n| json!(n));
            let body = json!({
                "chat_id": chat, "text": text, "link_preview_options": { "is_disabled": true },
            });
            let (status, said) = self.telegram(key, "sendMessage", body).await?;
            if (200..300).contains(&status) {
                if s.chat_name.is_empty() {
                    s.chat_name = chat_name(&said["result"]["chat"]);
                }
                return Ok(Vec::new());
            }
            let to = said["parameters"]["migrate_to_chat_id"].as_i64();
            let Some(to) = to.filter(|_| !moved) else {
                return Err(refused(status, &said));
            };
            moved = true;
            let old = std::mem::replace(&mut s.chat, to.to_string());
            let _ = self.db(|c| {
                c.execute(
                    "UPDATE channels SET settings = json_set(settings, '$.chat', ?2)
                     WHERE kind = 'telegram' AND json_extract(settings, '$.chat') = ?1",
                    params![old, s.chat],
                )
            });
        }
    }

    async fn telegram_messages(&self, key: &str) -> Result<Result<Vec<Value>, Blocked>, Failed> {
        let (status, mut said) = self
            .telegram(key, "getUpdates", json!({ "limit": PAGE }))
            .await?;
        match status {
            200..=299 => Ok(Ok(match said["result"].take() {
                Value::Array(all) => all,
                _ => Vec::new(),
            })),
            // Another program asked at the same moment: it is over by the next look.
            409 if said["description"]
                .as_str()
                .is_some_and(|d| d.contains("other getUpdates")) =>
            {
                Ok(Ok(Vec::new()))
            }
            409 => Ok(Err(Blocked::Webhook)),
            _ => Err(refused(status, &said)),
        }
    }

    async fn telegram_failed(&self, f: Failed) -> SiteError {
        if f.how == How::NoAnswer
            && !crate::monitor::any_answers(&self.http, &self.feeds.online).await
        {
            return plain("This computer is offline. Try again once it is online.");
        }
        plain(f.why)
    }

    /// Check a bot and get a link with a new code. `typed` is its token. Without one it is the
    /// bot being set up, or the one saved for the channel `of`.
    pub async fn telegram_start(
        &self,
        typed: Option<String>,
        of: Option<i64>,
    ) -> Result<Bot, SiteError> {
        let typed = typed.map(Zeroizing::new);
        let key = match (typed, self.telegram_key(of)) {
            (Some(t), _) => token(&t).map_err(plain)?,
            (None, Some((key, _))) => key,
            (None, None) => {
                let id = of.ok_or_else(|| plain("Paste the bot's token."))?;
                self.channel_secret(id).map_err(|f| plain(f.why))?
            }
        };
        let (status, me) = match self.telegram(&key, "getMe", json!({})).await {
            Ok(answer) => answer,
            Err(f) => return Err(self.telegram_failed(f).await),
        };
        if !(200..300).contains(&status) {
            return Err(plain(refused(status, &me).why));
        }
        let bot = me["result"]["username"].as_str().unwrap_or_default();
        if !is_name(bot) {
            return Err(plain("Telegram didn't say which bot this is. Try again."));
        }
        // Known now, before anybody is sent to Telegram for nothing.
        let blocked = match self.telegram_messages(&key).await {
            Ok(Err(why)) => Some(why),
            Ok(Ok(all)) if all.len() >= PAGE => Some(Blocked::Full),
            Ok(Ok(_)) => None,
            Err(f) => return Err(self.telegram_failed(f).await),
        };
        let mut random = [0u8; 24];
        getrandom::fill(&mut random).expect("the OS random source works");
        let code = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random);
        let out = Bot {
            name: chat_name(&me["result"]),
            bot: bot.into(),
            link: format!("https://t.me/{bot}?start={code}"),
            group_link: format!("https://t.me/{bot}?startgroup={code}"),
            blocked,
        };
        *self.telegram.lock().unwrap() = Some(Setup {
            of,
            token: key,
            bot: bot.into(),
            code,
            waits: 0,
        });
        Ok(out)
    }

    /// Wait until the code arrives, and say in which chat.
    pub async fn telegram_wait(&self) -> Result<Looked, SiteError> {
        self.telegram_wait_for(LOOK_FOR).await
    }

    /// It looks once at least, however short `time` is.
    pub(super) async fn telegram_wait_for(&self, time: Duration) -> Result<Looked, SiteError> {
        let (key, bot, code, turn) = {
            let mut setup = self.telegram.lock().unwrap();
            let Some(s) = setup.as_mut().filter(|s| !s.code.is_empty()) else {
                return Ok(Looked::Stopped);
            };
            s.waits += 1;
            (s.token.clone(), s.bot.clone(), s.code.clone(), s.waits)
        };
        let over = || {
            let setup = self.telegram.lock().unwrap();
            (setup.as_ref()).is_none_or(|s| s.code != code || s.waits != turn)
        };
        let until = tokio::time::Instant::now() + time;
        loop {
            tokio::time::sleep(LOOK_EVERY).await;
            if over() {
                return Ok(Looked::Stopped);
            }
            let got = self.telegram_messages(&key).await;
            if over() {
                return Ok(Looked::Stopped);
            }
            let late = tokio::time::Instant::now() >= until;
            match got {
                Ok(Err(why)) => return Ok(Looked::Blocked { why }),
                Ok(Ok(all)) => {
                    if let Some(found) = with_code(&all, &bot, &code) {
                        if let Some(s) = self.telegram.lock().unwrap().as_mut() {
                            // Used.
                            s.code = String::new();
                        }
                        return Ok(found);
                    }
                    if all.len() >= PAGE {
                        return Ok(Looked::Blocked { why: Blocked::Full });
                    }
                }
                Err(f) if late || f.how == How::Final => return Err(self.telegram_failed(f).await),
                // Over by the next look, or by the one after.
                Err(_) => {}
            }
            if late {
                return Ok(Looked::TimedOut);
            }
        }
    }

    /// The dialog is closed: forget the bot, and stop waiting.
    pub fn telegram_stop(&self) {
        *self.telegram.lock().unwrap() = None;
    }

    /// The bot checked for this channel, and its name.
    pub(super) fn telegram_key(&self, of: Option<i64>) -> Option<(Zeroizing<String>, String)> {
        let setup = self.telegram.lock().unwrap();
        let s = setup.as_ref().filter(|s| s.of == of)?;
        Some((s.token.clone(), s.bot.clone()))
    }
}
