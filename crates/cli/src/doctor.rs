// SPDX-License-Identifier: GPL-3.0-or-later
//! `wpshq doctor`: checks the pieces a user can't see, in plain words.
//! Prints no secret.

use std::fmt;
use std::path::Path;

use monks_core::CredentialStore;
use monks_core::check::{self, Group, Step};
use monks_core::ipc::{self, ClientError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Ok,
    Info,
    Warn,
    Fail,
}

pub struct Check {
    pub level: Level,
    pub name: &'static str,
    pub detail: String,
}

impl fmt::Display for Check {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tag = match self.level {
            Level::Ok => "ok",
            Level::Info => "info",
            Level::Warn => "warn",
            Level::Fail => "FAIL",
        };
        write!(f, "  {tag:<5} {:<13} {}", self.name, self.detail)
    }
}

fn check(level: Level, name: &'static str, detail: impl Into<String>) -> Check {
    Check {
        level,
        name,
        detail: detail.into(),
    }
}

/// A step of the connection check as a line here.
fn line(step: &Step) -> Check {
    let level = match step.level {
        Some(check::Level::Note) => Level::Warn,
        Some(check::Level::Problem) => Level::Fail,
        _ => Level::Ok,
    };
    if step.id != "certificates" {
        return check(level, step.title, step.detail.clone());
    }
    let detail = match (level, step.detail.rsplit_once(": ")) {
        (Level::Warn, Some((_, set))) => format!("set: {set} (WP Sites HQ doesn't need them)"),
        _ => step.detail.clone(),
    };
    check(level, "TLS settings", detail)
}

pub async fn run(
    home: &Path,
    keychain: Result<&CredentialStore, String>,
    url: Option<&str>,
) -> Vec<Check> {
    let mut out: Vec<Check> = check::computer_alone(home, keychain)
        .iter()
        .map(line)
        .collect();
    // Without a data folder the check ends there.
    let Some(tls) = out.pop_if(|c| c.name == "TLS settings") else {
        return out;
    };
    out.push(
        match ipc::call(home, "status", serde_json::Value::Null).await {
            Ok(s) => check(
                Level::Ok,
                "Core",
                format!(
                    "running (pid {}), this client is an {}",
                    s["pid"],
                    s["role"].as_str().unwrap_or("?")
                ),
            ),
            Err(ClientError::NotRunning) => check(
                Level::Info,
                "Core",
                "not running (start it with `wpshq core` or open the app)",
            ),
            Err(e) => check(Level::Fail, "Core", e.to_string()),
        },
    );
    out.push(tls);
    if let Some(url) = url {
        site(url, &mut out).await;
    }
    out
}

/// One HTTPS line for everything up to the home page, then a line for each step after it.
async fn site(url: &str, out: &mut Vec<Check>) {
    let c = match check::site_alone(url).await {
        Ok(c) => c,
        Err(e) => return out.push(check(Level::Fail, "HTTPS", e)),
    };
    const HTTPS: [&str; 5] = ["internet", "address", "name", "secure", "home"];
    let failed = c
        .steps
        .iter()
        .find(|s| HTTPS.contains(&s.id) && s.level == Some(check::Level::Problem));
    out.push(match (failed, c.found.home_status) {
        (Some(_), Some(code)) if code >= 500 => {
            check(Level::Fail, "HTTPS", format!("{url} answered {code}"))
        }
        (Some(s), _) => check(Level::Fail, "HTTPS", format!("{url}: {}", s.detail)),
        (None, Some(code)) => check(Level::Ok, "HTTPS", format!("{url} answered {code}")),
        // It asks for a folder password first; the next line says so.
        (None, None) => check(Level::Ok, "HTTPS", format!("{url} answered 401")),
    });
    out.extend(
        c.steps
            .iter()
            .filter(|s| s.group == Group::Site && !HTTPS.contains(&s.id))
            .filter(|s| s.level != Some(check::Level::Skipped))
            .map(line),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn healthy_home_passes_and_unreachable_url_fails() {
        let home = tempfile::tempdir().unwrap();
        let kc = keyring_core::mock::Store::new().unwrap();
        let checks = run(home.path(), Ok(&*kc), None).await;
        let names: Vec<_> = checks.iter().map(|c| (c.name, c.level)).collect();
        assert_eq!(
            names[..4],
            [
                ("Data folder", Level::Ok),
                ("Database", Level::Ok),
                ("Keychain", Level::Ok),
                ("Core", Level::Info),
            ]
        );
        assert!(!checks.iter().any(|c| c.level == Level::Fail));

        let checks = run(home.path(), Ok(&*kc), Some("http://127.0.0.1:9/")).await;
        let https = checks.last().unwrap();
        assert_eq!((https.name, https.level), ("HTTPS", Level::Fail));
        assert!(
            https.detail.contains("Couldn't reach this site"),
            "{}",
            https.detail
        );
    }

    #[tokio::test]
    async fn running_core_reports_agent_role() {
        let home = tempfile::tempdir().unwrap();
        let _core = monks_core::Core::start(home.path(), Default::default())
            .await
            .unwrap();
        let kc = keyring_core::mock::Store::new().unwrap();
        let checks = run(home.path(), Ok(&*kc), None).await;
        let core = checks.iter().find(|c| c.name == "Core").unwrap();
        assert_eq!(core.level, Level::Ok);
        assert!(
            core.detail.ends_with("this client is an agent"),
            "{}",
            core.detail
        );
    }

    #[tokio::test]
    async fn a_site_that_answers_is_checked_for_wordpress_too() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move {
            while let Ok((mut conn, _)) = listener.accept().await {
                let _ = conn.read(&mut [0u8; 4096]).await;
                let _ = conn
                    .write_all(
                        b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nhi",
                    )
                    .await;
            }
        });
        let mut out = Vec::new();
        site(&url, &mut out).await;
        assert_eq!(
            out[0].to_string(),
            format!("  ok    HTTPS         {url} answered 200")
        );
        let last = out.last().unwrap();
        assert_eq!((last.name, last.level), ("WordPress", Level::Fail));
    }

    #[tokio::test]
    async fn missing_keychain_fails_in_plain_words() {
        let home = tempfile::tempdir().unwrap();
        let checks = run(
            home.path(),
            Err("Couldn't use the system keychain: no D-Bus".into()),
            None,
        )
        .await;
        let kc = checks.iter().find(|c| c.name == "Keychain").unwrap();
        assert_eq!(kc.level, Level::Fail);
    }
}
