// SPDX-License-Identifier: GPL-3.0-or-later
//! Adding, refreshing, checking and removing sites (plan 5.4, 5.5).

use std::sync::atomic::Ordering;
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use reqwest::Url;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::monitor::Settled;
use crate::net::{self, Reply, Retry};
use crate::oauth::{self, RefreshError, Tokens};
use crate::sites::{self, Details, Health, Mode, NewSite, OAuthClient, Site};
use crate::vault::{Vault, VaultError};
use crate::{Changed, Core, vault};

/// How long the app waits for the human in the browser.
const SIGN_IN_WAIT: Duration = Duration::from_secs(600);
/// Health checks while the core runs.
const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// Slower than this, in milliseconds, gets a note. Slow is not unhealthy (Phase 1 review).
const SLOW: i64 = 3000;
pub(crate) const TOO_OLD: &str = "Update WordPress to 7.1 or newer first.";

#[derive(Debug, thiserror::Error)]
pub enum SiteError {
    #[error("{0}")]
    Plain(String),
    /// No HTTP answer: the site, or this computer's own connection.
    #[error("{0}")]
    NoAnswer(&'static str),
    #[error("WP Sites HQ can't read this site's saved sign-in. Sign in again.")]
    SignInAgain,
    #[error("This site runs WordPress {0}. {TOO_OLD}")]
    TooOld(String),
    /// The site's own approval gate stopped the change until a person approves it there.
    #[error("{message}")]
    NeedsApproval {
        message: String,
        approve_url: String,
    },
    /// A safe update broke the site, so the version before it was put back.
    #[error("{0}")]
    RolledBack(String),
    /// The change left the site broken: nothing else may run on it in this job.
    #[error("{0}")]
    Broken(String),
    /// An update rule holds it (rules.rs): nothing was sent.
    #[error("{0}")]
    Held(String),
    /// The part of Classic Monks Pro this needs is turned off on the site.
    #[error("{0}")]
    ModuleOff(String),
}

pub(crate) fn plain(msg: impl Into<String>) -> SiteError {
    SiteError::Plain(msg.into())
}

/// A site's own error message as words: WordPress puts HTML in some
/// ("<strong>Error:</strong> … <a href=…>Get support</a>").
pub(crate) fn site_said(msg: &str) -> String {
    let mut text = String::new();
    let mut in_tag = false;
    for c in msg.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => text.push(c),
            _ => {}
        }
    }
    crate::fleet::decode_entities(&text.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl From<rusqlite::Error> for SiteError {
    fn from(e: rusqlite::Error) -> Self {
        plain(format!("WP Sites HQ's database had a problem: {e}"))
    }
}

impl From<net::NetError> for SiteError {
    fn from(e: net::NetError) -> Self {
        // No source: the hosting's folder password answered.
        match e.source {
            Some(_) => SiteError::NoAnswer(e.message),
            None => plain(e.message),
        }
    }
}

impl From<oauth::OAuthError> for SiteError {
    fn from(e: oauth::OAuthError) -> Self {
        match e {
            oauth::OAuthError::Net(e) => e.into(),
            e => plain(e.to_string()),
        }
    }
}

/// A Basic mode secret or a folder password, sealed in the vault as JSON.
#[derive(Serialize, Deserialize)]
pub struct AppPassword {
    pub username: String,
    pub password: String,
}

/// A folder password as typed: the username trimmed, both required.
pub(crate) fn folder_input(f: &AppPassword) -> Result<AppPassword, SiteError> {
    let username = f.username.trim();
    if username.is_empty() || f.password.is_empty() {
        return Err(plain(
            "Enter both the username and the password of the folder password.",
        ));
    }
    Ok(AppPassword {
        username: username.to_string(),
        password: f.password.clone(),
    })
}

/// What removing a site did on the site itself.
#[derive(Debug, Serialize)]
pub struct Removed {
    pub signed_out: bool,
    pub message: String,
}

fn secret_name(id: i64) -> String {
    Grant::Operator.secret(id)
}

/// The hosting's folder password for a site, sealed like an application password.
fn folder_name(id: i64) -> String {
    format!("site:{id}:folder")
}

pub(crate) const NEEDS_PLUGIN: &str =
    "Sites with a folder password need the WP Sites HQ plugin (free) or Classic Monks on the site.";

/// Which of a site's two Classic Monks grants: the app's own (operator), or the
/// one AI agents use, where the site's approvals still apply (plan 5.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Grant {
    Operator,
    Agent,
}

impl Grant {
    pub(crate) fn secret(self, id: i64) -> String {
        match self {
            Grant::Operator => format!("site:{id}"),
            Grant::Agent => format!("site:{id}:agent"),
        }
    }

    fn client(self, site: &Site) -> Option<&OAuthClient> {
        match self {
            Grant::Operator => site.oauth.as_ref(),
            Grant::Agent => site.agent_oauth.as_ref(),
        }
    }
}

/// An agent grant the site no longer honours.
pub const AGENT_ACCESS_ENDED: &str = "AI agents' access to this site has ended on the site. Turn it on again in the WP Sites HQ app, under AI.";

/// "7.1.3" and "7.1-beta2" pass; "7.0.7" doesn't. Unreadable versions pass:
/// they can't be shown to be too old.
pub fn at_least_7_1(version: &str) -> bool {
    let mut parts = version
        .split(|c: char| !c.is_ascii_digit())
        .map(|p| p.parse::<u32>().ok());
    match (parts.next().flatten(), parts.next().flatten()) {
        (Some(major), Some(minor)) => (major, minor) >= (7, 1),
        (Some(major), None) => major > 7,
        _ => true,
    }
}

/// The generator version in the public feed, if the site shows it. Lets a
/// too-old site be refused before anyone signs in.
pub(crate) async fn feed_version(
    http: &reqwest::Client,
    limits: &net::Limits,
    url: &Url,
) -> Option<String> {
    let feed = format!("{}/?feed=rss2", sites::url_string(url));
    let reply = net::send(limits, url.as_str(), Retry::ReadOnly, || http.get(&feed))
        .await
        .ok()?;
    let body = String::from_utf8_lossy(&reply.body);
    let start = body.find("wordpress.org/?v=")? + "wordpress.org/?v=".len();
    let v: String = body[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
        .collect();
    (!v.is_empty()).then_some(v)
}

/// The REST root a `Link` header names, kept only on the site's own address: the app
/// password goes there. A site behind a proxy that hides HTTPS names http; that is moved
/// back to https.
pub(crate) fn rest_root_from_link<'a>(
    site: &Url,
    links: impl Iterator<Item = &'a str>,
) -> Option<String> {
    let link = links
        .flat_map(|v| v.split(','))
        .find(|l| l.contains("rel=\"https://api.w.org/\""))?;
    let (start, end) = (link.find('<')?, link.find('>')?);
    let mut root = Url::parse(link.get(start + 1..end)?).ok()?;
    if site.scheme() == "https" && root.scheme() == "http" && root.port().is_none() {
        root.set_scheme("https").ok()?;
    }
    (root.origin() == site.origin()).then(|| root.to_string())
}

impl Core {
    pub(crate) fn db<T>(
        &self,
        f: impl FnOnce(&Connection) -> rusqlite::Result<T>,
    ) -> Result<T, SiteError> {
        Ok(f(self.store.lock().unwrap().conn())?)
    }

    pub(crate) fn notify(&self) {
        let _ = self.changed.send(Changed::Sites);
    }

    pub(crate) fn vault(&self) -> Result<Arc<Vault>, SiteError> {
        let mut slot = self.vault.lock().unwrap();
        if let Some(v) = slot.as_ref() {
            return Ok(v.clone());
        }
        let keychain = self
            .keychain
            .as_ref()
            .map_err(|e| plain(format!("Couldn't use the system keychain: {e}")))?;
        let key = vault::load_or_create_master_key(&**keychain, &self.home)
            .map_err(|e| plain(e.to_string()))?;
        let v = Arc::new(Vault::new(&key));
        *slot = Some(v.clone());
        Ok(v)
    }

    fn save_secret(&self, id: i64, secret: &impl Serialize) -> Result<(), SiteError> {
        self.save_named(&secret_name(id), secret)
    }

    pub(crate) fn save_named(&self, name: &str, secret: &impl Serialize) -> Result<(), SiteError> {
        let bytes = zeroize::Zeroizing::new(serde_json::to_vec(secret).expect("plain struct"));
        let vault = self.vault()?;
        self.db(|c| Ok(vault.put(c, name, &bytes)))?
            .map_err(|e| plain(e.to_string()))
    }

    /// A secret, or `None` when it is missing or won't open.
    pub(crate) fn open_named<T: serde::de::DeserializeOwned>(
        &self,
        name: &str,
    ) -> Result<Option<T>, SiteError> {
        let vault = self.vault()?;
        let got = self.db(|c| Ok(vault.get(c, name)))?;
        match got {
            Ok(Some(bytes)) => Ok(serde_json::from_slice(&bytes).ok()),
            Ok(None) | Err(VaultError::SignInAgain) => Ok(None),
            Err(e) => Err(plain(e.to_string())),
        }
    }

    /// Delete a secret, even when the keychain is gone.
    pub(crate) fn delete_named(&self, c: &Connection, name: &str) -> rusqlite::Result<()> {
        c.execute("DELETE FROM credentials WHERE name = ?1", [name])?;
        Ok(())
    }

    /// The site's secret, or "Sign in again" (and the site marked so) when it
    /// is missing or won't open.
    pub(crate) fn load_secret<T: serde::de::DeserializeOwned>(
        &self,
        id: i64,
    ) -> Result<T, SiteError> {
        match self.open_named(&secret_name(id))? {
            Some(t) => Ok(t),
            None => {
                self.mark_sign_in_again(id)?;
                Err(SiteError::SignInAgain)
            }
        }
    }

    pub(crate) fn mark_sign_in_again(&self, id: i64) -> Result<(), SiteError> {
        self.db(|c| sites::set_sign_in_again(c, id, true))?;
        self.notify();
        self.problems_changed();
        Ok(())
    }

    pub fn sites(&self) -> Result<Vec<Site>, SiteError> {
        let mut all = self.db(sites::list)?;
        for s in &mut all {
            s.folder_user = self.limits.folders.username(&s.url);
        }
        Ok(all)
    }

    pub fn site(&self, id: i64) -> Result<Site, SiteError> {
        let mut s = self
            .db(|c| sites::get(c, id))?
            .ok_or_else(|| plain("That site isn't in WP Sites HQ any more."))?;
        s.folder_user = self.limits.folders.username(&s.url);
        Ok(s)
    }

    /// Saved folder passwords, so requests to those sites carry them. The vault
    /// (and the keychain) is opened only when a site has one.
    pub(crate) fn load_folders(&self) {
        let Ok(all) = self.db(sites::list) else {
            return;
        };
        for site in all {
            let name = folder_name(site.id);
            let saved = self.db(|c| {
                c.query_row("SELECT 1 FROM credentials WHERE name = ?1", [&name], |_| {
                    Ok(())
                })
            });
            if saved.is_ok()
                && let Ok(Some(f)) = self.open_named::<AppPassword>(&name)
            {
                self.limits.folders.set(&site.url, &f.username, &f.password);
            }
        }
    }

    /// Set or (with `None`) remove the hosting's folder password for a site.
    pub fn set_folder_password(
        &self,
        id: i64,
        folder: Option<&AppPassword>,
    ) -> Result<Site, SiteError> {
        let site = self.site(id)?;
        match folder {
            Some(f) => {
                let f = folder_input(f)?;
                self.save_named(&folder_name(id), &f)?;
                self.limits.folders.set(&site.url, &f.username, &f.password);
            }
            None => {
                self.db(|c| self.delete_named(c, &folder_name(id)))?;
                self.limits.folders.remove(&site.url);
            }
        }
        self.notify();
        self.site(id)
    }

    /// Add a site with its folder password in use from the first request, and
    /// saved once the site is added.
    async fn with_folder(
        &self,
        input: &str,
        folder: Option<AppPassword>,
        add: impl Future<Output = Result<Site, SiteError>>,
    ) -> Result<Site, SiteError> {
        let Some(f) = folder else {
            return add.await;
        };
        let f = folder_input(&f)?;
        let url = sites::url_string(&sites::normalize_url(input).map_err(plain)?);
        if let Some(id) = self.db(|c| sites::find_by_url(c, &url))?
            && !self.site(id)?.never_signed_in()
        {
            return Err(plain("This site is already in WP Sites HQ."));
        }
        self.limits.folders.set(&url, &f.username, &f.password);
        match add.await {
            Ok(site) => self.set_folder_password(site.id, Some(&f)),
            Err(e) => {
                self.limits.folders.remove(&url);
                Err(e)
            }
        }
    }

    pub fn groups(&self) -> Result<Vec<String>, SiteError> {
        self.db(sites::groups)
    }

    pub fn set_group(&self, id: i64, group: Option<&str>) -> Result<Site, SiteError> {
        self.db(|c| sites::set_group(c, id, group))?;
        self.notify();
        self.site(id)
    }

    pub fn set_tags(&self, id: i64, tags: &[String]) -> Result<Site, SiteError> {
        self.db(|c| sites::set_tags(c, id, tags))?;
        self.notify();
        self.site(id)
    }

    pub fn add_note(&self, id: i64, body: &str) -> Result<Site, SiteError> {
        if body.trim().is_empty() {
            return Err(plain("Write something in the note first."));
        }
        self.db(|c| sites::add_note(c, id, body))?;
        self.notify();
        self.site(id)
    }

    pub fn delete_note(&self, id: i64, note_id: i64) -> Result<Site, SiteError> {
        self.db(|c| sites::delete_note(c, note_id))?;
        self.notify();
        self.site(id)
    }

    /// Stop waiting for a sign-in that is open in the browser.
    pub fn cancel_sign_in(&self) {
        if let Some(tx) = self.sign_in.lock().unwrap().take() {
            let _ = tx.send(());
        }
    }

    /// The address to sign in to, and the site it is already: one signing in again, or one from
    /// a list that was never signed in to.
    async fn start_add(
        &self,
        input: &str,
        mut existing: Option<i64>,
    ) -> Result<(Url, Option<i64>), SiteError> {
        let url = sites::normalize_url(input).map_err(plain)?;
        if existing.is_none()
            && let Some(id) = self.db(|c| sites::find_by_url(c, &sites::url_string(&url)))?
        {
            if !self.site(id)?.never_signed_in() {
                return Err(plain("This site is already in WP Sites HQ."));
            }
            existing = Some(id);
        }
        if let Some(v) = feed_version(&self.http, &self.limits, &url).await
            && !at_least_7_1(&v)
        {
            return Err(SiteError::TooOld(v));
        }
        Ok((url, existing))
    }

    /// Add a site by Classic Monks OAuth. `open` shows the sign-in page in the
    /// browser; the human signs in there and ticks "operator".
    pub async fn add_site_oauth(
        &self,
        input: &str,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<Site, SiteError> {
        self.connect_oauth(input, None, open).await
    }

    /// `add_site_oauth` for a site behind the hosting's folder password.
    pub async fn add_site_oauth_folder(
        &self,
        input: &str,
        folder: Option<AppPassword>,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<Site, SiteError> {
        self.with_folder(input, folder, self.connect_oauth(input, None, open))
            .await
    }

    /// Sign a site in again, keeping its group, tags and notes.
    pub async fn sign_in_again_oauth(
        &self,
        id: i64,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<Site, SiteError> {
        let site = self.site(id)?;
        self.connect_oauth(&site.url, Some(id), open).await
    }

    async fn connect_oauth(
        &self,
        input: &str,
        existing: Option<i64>,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<Site, SiteError> {
        let _work = self.working().await;
        let (url, existing) = self.start_add(input, existing).await?;
        let key = url.as_str();
        let (d, client, tokens) = self.oauth_sign_in(&url, oauth::CLIENT_NAME, open).await?;

        let mut details = match self
            .describe_cm(key, &d.resource, &tokens.access_token, &url)
            .await
        {
            Ok(d) => d,
            Err(e) => {
                self.revoke_fresh(key, &client, &tokens).await;
                return Err(e);
            }
        };
        if let Some(v) = details.wp_version.as_deref().filter(|v| !at_least_7_1(v)) {
            let v = v.to_string();
            self.revoke_fresh(key, &client, &tokens).await;
            return Err(SiteError::TooOld(v));
        }
        if details.name.is_empty() {
            details.name = d.resource_name.clone().unwrap_or_default();
        }
        let new = NewSite {
            url: &sites::url_string(&url),
            mode: Mode::ClassicMonks,
            api_url: &d.resource,
            oauth: Some(&client),
            username: None,
        };
        // The grant this sign-in replaces. Its secret may be the reason for signing
        // in again (unreadable): then the site can't be told, and the grant ends by
        // itself within 30 days.
        let old = existing.and_then(|id| {
            let client = self.site(id).ok()?.oauth?;
            Some((client, self.load_secret::<Tokens>(id).ok()?))
        });
        match self.save_site(existing, &new, details, &tokens) {
            Ok(id) => {
                if let Some((client, tokens)) = old {
                    self.revoke_fresh(key, &client, &tokens).await;
                }
                self.after_connect(id).await
            }
            Err(e) => {
                self.revoke_fresh(key, &client, &tokens).await;
                Err(e)
            }
        }
    }

    /// Register `client_name`, send the human to the site's consent page, and
    /// take the grant they give.
    pub(crate) async fn oauth_sign_in(
        &self,
        url: &Url,
        client_name: &str,
        open: impl FnOnce(&str) -> std::io::Result<()>,
    ) -> Result<(oauth::Discovery, OAuthClient, Tokens), SiteError> {
        let key = url.as_str();
        let Some(d) = oauth::discover(&self.http, &self.limits, url).await? else {
            return Err(plain(oauth::switched_off(&self.http, &self.limits, url).await.unwrap_or(
                "This site has no WP Sites HQ connection. Install the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on it and switch its connection on, or add the site in Basic mode with an application password.",
            )));
        };
        let client_id = oauth::register(&self.http, &self.limits, key, &d, client_name).await?;
        let pkce = oauth::pkce();
        let state = oauth::random_token(24);
        let loopback = oauth::Loopback::bind()
            .await
            .map_err(|e| plain(format!("Couldn't open a local return address: {e}")))?;
        let redirect_uri = loopback.redirect_uri.clone();
        let auth_url =
            oauth::authorize_url(&d, &client_id, &redirect_uri, &state, &pkce.challenge)?;

        let (tx, rx) = oneshot::channel();
        {
            let mut slot = self.sign_in.lock().unwrap();
            if slot.as_ref().is_some_and(|t| !t.is_closed()) {
                return Err(plain(
                    "Another sign-in is open in your browser. Finish or cancel it first.",
                ));
            }
            *slot = Some(tx);
        }
        open(&auth_url).map_err(|e| plain(format!("Couldn't open your browser: {e}")))?;
        let code = tokio::select! {
            r = loopback.wait(&state, &d.issuer) => r?,
            _ = rx => return Err(plain("Sign-in cancelled.")),
            () = tokio::time::sleep(SIGN_IN_WAIT) => return Err(plain("The sign-in took too long. Try again.")),
        };
        let tokens = oauth::exchange(
            &self.http,
            &self.limits,
            key,
            &oauth::Exchange {
                token_endpoint: &d.token_endpoint,
                client_id: &client_id,
                code: &code,
                redirect_uri: &redirect_uri,
                verifier: &pkce.verifier,
                resource: &d.resource,
            },
        )
        .await?;
        let client = OAuthClient {
            issuer: d.issuer.clone(),
            token_endpoint: d.token_endpoint.clone(),
            revocation_endpoint: d.revocation_endpoint.clone(),
            client_id,
        };
        Ok((d, client, tokens))
    }

    /// Give back a grant: one just made for a site that won't be added, or the
    /// one a new sign-in replaced.
    pub(crate) async fn revoke_fresh(&self, key: &str, client: &OAuthClient, tokens: &Tokens) {
        if let Some(endpoint) = &client.revocation_endpoint {
            let _ = oauth::revoke(
                &self.http,
                &self.limits,
                key,
                endpoint,
                &client.client_id,
                &tokens.refresh_token,
            )
            .await;
        }
    }

    /// Insert or update the site row, then seal its secret (read back before
    /// success). A new row is taken out again if the secret can't be saved.
    fn save_site(
        &self,
        existing: Option<i64>,
        new: &NewSite,
        mut details: Details,
        secret: &impl Serialize,
    ) -> Result<i64, SiteError> {
        if details.name.is_empty() {
            details.name = Url::parse(new.url)
                .ok()
                .and_then(|u| u.host_str().map(String::from))
                .unwrap_or_else(|| new.url.to_string());
        }
        let id = match existing {
            Some(id) => {
                self.db(|c| {
                    sites::set_connection(c, id, new)?;
                    sites::set_details(c, id, &details)
                })?;
                id
            }
            None => self.db(|c| sites::insert(c, new, &details))?,
        };
        if let Err(e) = self.save_secret(id, secret) {
            if existing.is_none() {
                self.db(|c| sites::delete(c, id))?;
            }
            return Err(e);
        }
        Ok(id)
    }

    async fn after_connect(&self, id: i64) -> Result<Site, SiteError> {
        // The home page's own check, with its retries, comes after: nobody waits for it here.
        self.check_connected(id, None).await;
        self.problems_changed();
        self.site(id)
    }

    /// Versions and capabilities from the ability list and `get-hq-status`,
    /// never from a version header (plan 5.4).
    pub(crate) async fn describe_cm(
        &self,
        key: &str,
        mcp_url: &str,
        access_token: &str,
        url: &Url,
    ) -> Result<Details, SiteError> {
        let list = self
            .post_mcp(
                key,
                mcp_url,
                access_token,
                "tools/list",
                &json!({}),
                Retry::ReadOnly,
            )
            .await?;
        let list = rpc_result(list)?;
        let (names, read_only) = tool_names(&list);
        let has_hq = names.contains(&"get-hq-status");
        let mut details = Details::default();
        let mut caps = json!({
            "abilities": names,
            "read_only": read_only,
            "hq_status": has_hq,
            "degraded": !has_hq,
        });
        if has_hq {
            let reply = self
                .post_mcp(
                    key,
                    mcp_url,
                    access_token,
                    "tools/call",
                    &json!({ "name": "get-hq-status", "arguments": {} }),
                    Retry::ReadOnly,
                )
                .await?;
            let hq = tool_output(rpc_result(reply)?)?;
            details.wp_version = hq["wordpress"]["version"].as_str().map(String::from);
            details.php_version = hq["php"]["version"].as_str().map(String::from);
            details.cm_version = hq["plugin"]["version"].as_str().map(String::from);
            caps["operator"] = hq["connection"]["operator"].clone();
            caps["scope"] = hq["connection"]["scope"].clone();
            caps["approvals"] = hq["mcp"]["approvals"].clone();
            caps["modules"] = hq["modules"].clone();
            caps["environment"] = hq["wordpress"]["environment"].clone();
            caps["pending_approvals"] = hq["pending_approvals"].clone();
            caps["plugin"] = hq["plugin"].clone();
            caps["connector"] = hq["connector"].clone();
        } else if names.contains(&"get-site-info") {
            let reply = self
                .post_mcp(
                    key,
                    mcp_url,
                    access_token,
                    "tools/call",
                    &json!({ "name": "get-site-info", "arguments": {} }),
                    Retry::ReadOnly,
                )
                .await?;
            if let Ok(info) = rpc_result(reply).and_then(tool_output) {
                details.wp_version = info["wordpress"]["version"].as_str().map(String::from);
                details.php_version = info["server"]["php_version"].as_str().map(String::from);
                details.name = info["wordpress"]["site_name"]
                    .as_str()
                    .unwrap_or_default()
                    .to_string();
            }
        }
        if details.wp_version.is_none() {
            details.wp_version = feed_version(&self.http, &self.limits, url).await;
        }
        details.capabilities = caps;
        Ok(details)
    }

    /// One JSON-RPC message to a Classic Monks MCP endpoint. The token goes in
    /// Authorization and in X-CM-Authorization, for hosts that strip the first.
    /// `params` goes straight to the wire: a raw piece of JSON in it keeps every byte.
    async fn post_mcp(
        &self,
        key: &str,
        mcp_url: &str,
        token: &str,
        method: &str,
        params: &impl Serialize,
        retry: Retry,
    ) -> Result<Reply, SiteError> {
        #[derive(Serialize)]
        struct Message<'a, P> {
            jsonrpc: &'a str,
            id: u8,
            method: &'a str,
            params: &'a P,
        }
        let body = Message {
            jsonrpc: "2.0",
            id: 1,
            method,
            params,
        };
        let bearer = format!("Bearer {token}");
        Ok(net::send(&self.limits, key, retry, || {
            self.http
                .post(mcp_url)
                .header(reqwest::header::AUTHORIZATION, &bearer)
                .header("X-CM-Authorization", &bearer)
                .header(
                    reqwest::header::ACCEPT,
                    "application/json, text/event-stream",
                )
                .json(&body)
        })
        .await?)
    }

    pub(crate) fn refresh_lock(&self, id: i64, grant: Grant) -> Arc<tokio::sync::Mutex<()>> {
        self.refresh_locks
            .lock()
            .unwrap()
            .entry((id, grant))
            .or_default()
            .clone()
    }

    /// The grant's saved tokens. A missing agent grant means agents have no access.
    pub(crate) fn tokens(&self, id: i64, grant: Grant) -> Result<Tokens, SiteError> {
        match grant {
            Grant::Operator => self.load_secret(id),
            Grant::Agent => self
                .open_named(&grant.secret(id))?
                .ok_or_else(|| plain(crate::fleet::NO_AGENT_ACCESS)),
        }
    }

    /// The site stopped honouring a grant: the app's means "Sign in again";
    /// the agents' is forgotten, so agents can only read until it is turned on again.
    fn grant_lost(&self, id: i64, grant: Grant) -> SiteError {
        match grant {
            Grant::Operator => match self.mark_sign_in_again(id) {
                Ok(()) => SiteError::SignInAgain,
                Err(e) => e,
            },
            Grant::Agent => {
                let _ = self.db(|c| {
                    self.delete_named(c, &grant.secret(id))?;
                    sites::set_agent(c, id, None)
                });
                self.notify();
                plain(AGENT_ACCESS_ENDED)
            }
        }
    }

    /// A working access token: the saved one, or one refresh away.
    pub(crate) async fn access_token(
        &self,
        site: &Site,
        grant: Grant,
    ) -> Result<Tokens, SiteError> {
        let tokens = self.tokens(site.id, grant)?;
        if tokens.expiring() {
            return self.refresh_after(site, grant, &tokens.access_token).await;
        }
        Ok(tokens)
    }

    /// Single-flight refresh. Every caller that saw `seen` fail or expire waits
    /// here; the first refreshes, the rest use its result. A refresh that may
    /// have rotated the token on the site but whose answer was lost puts the
    /// site in "Sign in again" with no retry: the plugin revokes the whole
    /// grant when a spent refresh token comes back.
    async fn refresh_after(
        &self,
        site: &Site,
        grant: Grant,
        seen: &str,
    ) -> Result<Tokens, SiteError> {
        let lock = self.refresh_lock(site.id, grant);
        let _one = lock.lock().await;
        let current = self.tokens(site.id, grant)?;
        if current.access_token != seen && !current.expiring() {
            return Ok(current);
        }
        let site = self.site(site.id)?;
        if grant == Grant::Operator && site.sign_in_again {
            return Err(SiteError::SignInAgain);
        }
        let client = grant
            .client(&site)
            .ok_or_else(|| plain("This site has no sign-in to renew."))?;
        self.refreshes.fetch_add(1, Ordering::SeqCst);
        let renewed = oauth::refresh(
            &self.http,
            &self.limits,
            &site.url,
            &client.token_endpoint,
            &client.client_id,
            &current.refresh_token,
            &site.api_url,
        )
        .await;
        match renewed {
            Ok(tokens) => {
                // The old refresh token is spent: if the new one can't be kept, only a new sign-in helps.
                if let Err(e) = self.save_named(&grant.secret(site.id), &tokens) {
                    self.grant_lost(site.id, grant);
                    return Err(e);
                }
                Ok(tokens)
            }
            Err(RefreshError::NotSent(e)) => Err(e.into()),
            Err(RefreshError::Broken(m)) => Err(plain(m)),
            Err(RefreshError::Rejected(_) | RefreshError::Lost(_)) => {
                Err(self.grant_lost(site.id, grant))
            }
        }
    }

    /// Renew every grant (at start, plan 5.4). Sites that need a sign-in are skipped.
    pub async fn refresh_all(&self) {
        let Ok(all) = self.sites() else { return };
        let _batch = self.batch();
        for site in all
            .into_iter()
            .filter(|s| s.mode == Mode::ClassicMonks && !s.sign_in_again)
        {
            let _work = self.working().await;
            if let Ok(t) = self.load_secret::<Tokens>(site.id) {
                let _ = self
                    .refresh_after(&site, Grant::Operator, &t.access_token)
                    .await;
            }
            if site.agent_access
                && let Ok(t) = self.tokens(site.id, Grant::Agent)
            {
                let _ = self
                    .refresh_after(&site, Grant::Agent, &t.access_token)
                    .await;
            }
        }
    }

    /// Call a Classic Monks ability as the operator grant. Read-only abilities
    /// (by the site's own `readOnlyHint`) are retried; others are not.
    pub async fn call_ability(&self, id: i64, tool: &str, args: Value) -> Result<Value, SiteError> {
        let _work = self.working().await;
        self.call_ability_inner(id, tool, args).await
    }

    pub(crate) async fn call_ability_inner(
        &self,
        id: i64,
        tool: &str,
        args: Value,
    ) -> Result<Value, SiteError> {
        let read_only = self.site(id)?.capabilities["read_only"]
            .as_array()
            .is_some_and(|r| r.iter().any(|t| t == tool));
        let retry = if read_only {
            Retry::ReadOnly
        } else {
            Retry::Write
        };
        self.tool_output(
            id,
            rpc_result(self.ability_reply(id, tool, &args, retry).await?)?,
        )
    }

    /// `call_ability_inner`, for a caller that reads the answer itself or sends raw JSON.
    pub(crate) async fn ability_reply(
        &self,
        id: i64,
        tool: &str,
        args: &(impl Serialize + Sync),
        retry: Retry,
    ) -> Result<Reply, SiteError> {
        #[derive(Serialize)]
        struct Call<'a, A> {
            name: &'a str,
            arguments: &'a A,
        }
        let site = self.site(id)?;
        if site.mode != Mode::ClassicMonks {
            return Err(plain(
                "This site is in Basic mode. That needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site.",
            ));
        }
        let call = Call {
            name: tool,
            arguments: args,
        };
        self.mcp_reply(&site, Grant::Operator, "tools/call", call, retry)
            .await
    }

    /// `tool_output` of a site. What is turned off in Classic Monks is looked for there, not in this app.
    pub(crate) fn tool_output(&self, id: i64, result: Value) -> Result<Value, SiteError> {
        tool_output(result).map_err(|e| match e {
            // Others with this code name a theme or plugin to activate.
            SiteError::ModuleOff(m) if m.to_lowercase().contains("turn on ") => {
                let site = self.site(id).map_or("the site".into(), |s| s.name);
                SiteError::ModuleOff(format!(
                    "{m} That is in Classic Monks on {site}, not in WP Sites HQ."
                ))
            }
            e => e,
        })
    }

    pub(crate) async fn mcp(
        &self,
        site: &Site,
        grant: Grant,
        method: &str,
        params: Value,
        retry: Retry,
    ) -> Result<Value, SiteError> {
        rpc_result(self.mcp_reply(site, grant, method, params, retry).await?)
    }

    /// `mcp`, for a caller that has to know how the site failed.
    pub(crate) async fn mcp_reply(
        &self,
        site: &Site,
        grant: Grant,
        method: &str,
        params: impl Serialize + Sync,
        retry: Retry,
    ) -> Result<Reply, SiteError> {
        if grant == Grant::Operator && site.sign_in_again {
            return Err(SiteError::SignInAgain);
        }
        let tokens = self.access_token(site, grant).await?;
        let mut reply = self
            .post_mcp(
                &site.url,
                &site.api_url,
                &tokens.access_token,
                method,
                &params,
                retry,
            )
            .await?;
        if reply.status == 401 {
            // Refused before it ran, so sending it again is safe.
            let tokens = self
                .refresh_after(site, grant, &tokens.access_token)
                .await?;
            reply = self
                .post_mcp(
                    &site.url,
                    &site.api_url,
                    &tokens.access_token,
                    method,
                    &params,
                    retry,
                )
                .await?;
            if reply.status == 401 {
                return Err(self.grant_lost(site.id, grant));
            }
        }
        Ok(reply)
    }

    /// Add a site in Basic mode: core REST with an application password.
    pub async fn add_site_basic(
        &self,
        input: &str,
        username: &str,
        password: &str,
    ) -> Result<Site, SiteError> {
        self.connect_basic(input, None, username, password).await
    }

    /// `add_site_basic` for a site behind the hosting's folder password.
    pub async fn add_site_basic_folder(
        &self,
        input: &str,
        username: &str,
        password: &str,
        folder: Option<AppPassword>,
    ) -> Result<Site, SiteError> {
        let add = self.connect_basic(input, None, username, password);
        self.with_folder(input, folder, add).await
    }

    pub async fn sign_in_again_basic(
        &self,
        id: i64,
        username: &str,
        password: &str,
    ) -> Result<Site, SiteError> {
        let site = self.site(id)?;
        self.connect_basic(&site.url, Some(id), username, password)
            .await
    }

    async fn connect_basic(
        &self,
        input: &str,
        existing: Option<i64>,
        username: &str,
        password: &str,
    ) -> Result<Site, SiteError> {
        let _work = self.working().await;
        let (username, password) = (username.trim(), password.trim());
        if username.is_empty() || password.is_empty() {
            return Err(plain(
                "Enter the WordPress username and an application password.",
            ));
        }
        let (url, existing) = self.start_add(input, existing).await?;
        let key = url.as_str();
        let root = self.rest_root(&url).await?;
        // WordPress itself reads only Authorization, which the folder password takes.
        if self.limits.folders.header(&url).is_some() && !self.has_connector(key, &root).await? {
            return Err(plain(NEEDS_PLUGIN));
        }
        let secret = AppPassword {
            username: username.to_string(),
            password: password.to_string(),
        };
        let me = self
            .rest_get(
                key,
                &root,
                "/wp/v2/users/me",
                &[("context", "edit")],
                &secret,
            )
            .await?;
        if net::blocked(&me) {
            return Err(plain(net::FIREWALL));
        }
        if me.status == 401 || me.status == 403 {
            return Err(plain(
                "WordPress didn't accept this username and application password. Check them. If they are right, the host may be removing the Authorization header, which Basic mode needs: ask the host to pass it through, or install Classic Monks.",
            ));
        }
        let me: Value = rest_json(&me)?;
        let env = self
            .rest_get(
                key,
                &root,
                "/wp-abilities/v1/abilities/core/get-environment-info/run",
                &[],
                &secret,
            )
            .await?;
        let mut details = Details::default();
        match env.status {
            200 => {
                let env: Value = rest_json(&env)?;
                details.wp_version = env["wp_version"].as_str().map(String::from);
                details.php_version = env["php_version"].as_str().map(String::from);
            }
            // No Abilities API: older than WordPress 6.9.
            404 => return Err(SiteError::TooOld("older than 6.9".into())),
            _ => details.wp_version = feed_version(&self.http, &self.limits, &url).await,
        }
        if let Some(v) = details.wp_version.as_deref().filter(|v| !at_least_7_1(v)) {
            return Err(SiteError::TooOld(v.to_string()));
        }
        // The REST index names the site.
        let index = self.rest_get(key, &root, "/", &[], &secret).await?;
        if let Some(name) = index
            .json::<Value>()
            .and_then(|v| v["name"].as_str().map(String::from))
        {
            details.name = name;
        }
        let caps = &me["capabilities"];
        details.capabilities = json!({
            "user": me["username"],
            "roles": me["roles"],
            "manage_options": caps["manage_options"] == true,
            "install_plugins": caps["install_plugins"] == true,
            "activate_plugins": caps["activate_plugins"] == true,
            "edit_posts": caps["edit_posts"] == true,
        });
        let new = NewSite {
            url: &sites::url_string(&url),
            mode: Mode::Basic,
            api_url: &root,
            oauth: None,
            username: Some(username),
        };
        let id = self.save_site(existing, &new, details, &secret)?;
        self.after_connect(id).await
    }

    /// The REST root from the home page's `Link: rel="https://api.w.org/"`, so
    /// sites without pretty permalinks (`?rest_route=`) work.
    async fn rest_root(&self, url: &Url) -> Result<String, SiteError> {
        let home = sites::url_string(url);
        let reply = net::send(&self.limits, url.as_str(), Retry::ReadOnly, || {
            self.http.get(&home)
        })
        .await?;
        let links = reply.headers.get_all(reqwest::header::LINK);
        let from_link = rest_root_from_link(url, links.iter().filter_map(|v| v.to_str().ok()));
        Ok(from_link.unwrap_or_else(|| format!("{home}/wp-json/")))
    }

    /// Whether the REST index lists the WP Sites HQ plugin or Classic Monks. An
    /// unreadable index doesn't stop the add: the sign-in check says what's wrong,
    /// unless the plugin is too old for a folder password.
    async fn has_connector(&self, key: &str, root: &str) -> Result<bool, SiteError> {
        let index = match net::send(&self.limits, key, Retry::ReadOnly, || {
            self.http.get(rest_url(root, "/"))
        })
        .await
        {
            Ok(index) => index,
            Err(e) if e.message == net::FOLDER_OLD_PLUGIN => return Err(e.into()),
            Err(_) => return Ok(true),
        };
        let Some(index) = index.json::<Value>().filter(|v| v["namespaces"].is_array()) else {
            return Ok(true);
        };
        Ok(oauth::has_hq(&index) || oauth::has_namespace(&index, "classic-monks/v1"))
    }

    pub(crate) async fn rest_get(
        &self,
        key: &str,
        root: &str,
        route: &str,
        query: &[(&str, &str)],
        secret: &AppPassword,
    ) -> Result<Reply, SiteError> {
        let url = rest_url(root, route);
        Ok(net::send(&self.limits, key, Retry::ReadOnly, || {
            self.http
                .get(&url)
                .query(query)
                .basic_auth(&secret.username, Some(&secret.password))
        })
        .await?)
    }

    /// Check one site and save its health. Never fails: problems become the health.
    pub async fn check_site(&self, id: i64) {
        let Ok(site) = self.site(id) else { return };
        // Before the work guard: its retries can take a minute, and Quit waits for the guard.
        let settled = self.settle(&site).await;
        self.problems_changed();
        let said = match settled {
            Settled::Offline => return,
            Settled::Down(why) => {
                let _ = self.db(|c| sites::set_health(c, id, Health::Down, &why));
                self.notify();
                return;
            }
            Settled::Busy => None,
            Settled::Up { ms, note } => Some(answered(ms, &note)),
        };
        let _work = self.working().await;
        self.check_connected(id, said).await;
        self.refresh_package_icons().await;
    }

    /// Check the connection and save the site's health. `said` is what the home
    /// page's check found; without it, a site last found down stays down.
    pub(crate) async fn check_connected(&self, id: i64, said: Option<String>) {
        let Ok(site) = self.site(id) else { return };
        let started = Instant::now();
        let connected = self.check_connection(&site).await;
        // The connection dropped at this end, not at the site: its last health stands.
        if matches!(connected, Err(SiteError::NoAnswer(_))) && !self.online(&site, started).await {
            return;
        }
        let version = self.site(id).ok().and_then(|s| s.wp_version);
        let (health, detail) = if said.is_none() && site.health == Health::Down {
            (Health::Down, site.health_detail.clone())
        } else if let Err(e) = connected {
            (Health::Warning, e.to_string())
        } else if let Some(v) = version.filter(|v| !at_least_7_1(v)) {
            (Health::Warning, format!("WordPress {v}. {TOO_OLD}"))
        } else {
            let kept = (site.health == Health::Ok).then(|| site.health_detail.clone());
            (
                Health::Ok,
                said.or(kept).unwrap_or_else(|| "Connected.".into()),
            )
        };
        let _ = self.db(|c| sites::set_health(c, id, health, &detail));
        self.notify();
        // The icon after the health is saved, so it never holds the check up.
        match health {
            // Plugins, themes and updates, for the screens that show them.
            Health::Ok => drop(tokio::join!(
                self.refresh_icon(&site),
                self.refresh_inventory_inner(id)
            )),
            Health::Down => {}
            _ => self.refresh_icon(&site).await,
        }
    }

    /// The connection works, and the versions are fresh.
    async fn check_connection(&self, site: &Site) -> Result<(), SiteError> {
        if site.never_signed_in() {
            return Err(plain(
                "Not signed in yet. Sign in to see its updates and work on it here.",
            ));
        }
        if site.sign_in_again {
            return Err(SiteError::SignInAgain);
        }
        match site.mode {
            Mode::ClassicMonks if site.capabilities["hq_status"] == true => {
                let hq = self
                    .call_ability_inner(site.id, "get-hq-status", json!({}))
                    .await?;
                let mut d = Details {
                    name: String::new(),
                    wp_version: hq["wordpress"]["version"].as_str().map(String::from),
                    php_version: hq["php"]["version"].as_str().map(String::from),
                    cm_version: hq["plugin"]["version"].as_str().map(String::from),
                    capabilities: site.capabilities.clone(),
                };
                d.capabilities["operator"] = hq["connection"]["operator"].clone();
                d.capabilities["pending_approvals"] = hq["pending_approvals"].clone();
                // Which plugin runs the connector changes when plugins are added or removed.
                d.capabilities["plugin"] = hq["plugin"].clone();
                d.capabilities["connector"] = hq["connector"].clone();
                // Tools come and go with Classic Monks updates: keep the list current.
                let list = self
                    .mcp(
                        site,
                        Grant::Operator,
                        "tools/list",
                        json!({}),
                        Retry::ReadOnly,
                    )
                    .await?;
                let (names, read_only) = tool_names(&list);
                d.capabilities["abilities"] = json!(names);
                d.capabilities["read_only"] = json!(read_only);
                self.db(|c| sites::set_details(c, site.id, &d))
            }
            Mode::ClassicMonks => self
                .mcp(
                    site,
                    Grant::Operator,
                    "tools/list",
                    json!({}),
                    Retry::ReadOnly,
                )
                .await
                .map(drop),
            Mode::Basic => {
                let secret: AppPassword = self.load_secret(site.id)?;
                let me = self
                    .rest_get(&site.url, &site.api_url, "/wp/v2/users/me", &[], &secret)
                    .await?;
                match me.status {
                    200 => Ok(()),
                    403 if net::blocked(&me) => Err(plain(net::FIREWALL)),
                    401 | 403 => {
                        self.mark_sign_in_again(site.id)?;
                        Err(plain(
                            "WordPress no longer accepts the application password. Sign in again.",
                        ))
                    }
                    s => Err(plain(net::explain_status(&me).map_or_else(
                        || format!("The REST API answered {s}."),
                        String::from,
                    ))),
                }
            }
        }
    }

    /// Check every site, a few at a time (the request limits pace them).
    pub async fn check_all(self: &Arc<Self>) {
        let Ok(all) = self.sites() else { return };
        let _batch = self.batch();
        let mut set = tokio::task::JoinSet::new();
        for site in all {
            let core = self.clone();
            set.spawn(async move { core.check_site(site.id).await });
        }
        while set.join_next().await.is_some() {}
        // A site's own check may have skipped it while another site's ran.
        self.refresh_package_icons().await;
    }

    /// At start: close jobs a closed app left (and look at what they changed), renew every grant, check every
    /// site (and read its plugins), then check again every 15 minutes. Each
    /// site's security scan runs once a day. Home pages load every 5 minutes.
    pub fn start_background(self: &Arc<Self>) {
        let weak: Weak<Self> = Arc::downgrade(self);
        let _ = self.close_unfinished_jobs();
        self.pictures_at_start();
        if !self.headless {
            self.restores_at_start();
            self.after_a_move();
            self.reports_at_start();
            let reports = weak.clone();
            let wake = self.reports.wake.clone();
            tokio::spawn(async move {
                loop {
                    let Some(core) = reports.upgrade() else {
                        return;
                    };
                    // A slow site doesn't hold up what is asked for meanwhile.
                    tokio::spawn(async move { core.report_round().await });
                    let _ =
                        tokio::time::timeout(crate::report_schedule::LOOK_EVERY, wake.notified())
                            .await;
                }
            });
        }
        // The first home page round and the first check of every site.
        self.starting.store(2, Ordering::SeqCst);
        let monitors = weak.clone();
        tokio::spawn(async move {
            // A round with retries doesn't push the next one back, and a longer one never overlaps it.
            let mut round = tokio::time::interval(crate::monitor::UPTIME_EVERY);
            round.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            let mut first = true;
            loop {
                round.tick().await;
                let Some(core) = monitors.upgrade() else {
                    return;
                };
                core.check_monitors(false).await;
                core.started(&mut first);
            }
        });
        let (outbox, sender) = (self.outbox.clone(), weak.clone());
        tokio::spawn(async move {
            loop {
                let _ = tokio::time::timeout(crate::channels::LOOK_EVERY, outbox.notified()).await;
                // What is found in the same moment goes out together.
                tokio::time::sleep(crate::channels::TOGETHER).await;
                let Some(core) = sender.upgrade() else { return };
                core.send_waiting().await;
            }
        });
        let queue = weak.clone();
        tokio::spawn(async move {
            while let Some(core) = queue.upgrade() {
                core.run_queue();
                core.run_backup_schedule();
                core.end_old_restores();
                core.a_wait_ended();
                drop(core);
                tokio::time::sleep(crate::fleet::QUEUE_EVERY).await;
            }
        });
        tokio::spawn(async move {
            if let Some(core) = weak.upgrade() {
                core.refresh_all().await;
            }
            let mut first = true;
            loop {
                let Some(core) = weak.upgrade() else { return };
                core.explain_interrupted().await;
                core.check_all().await;
                // Before anything is told, so that what it finds is in the same notice.
                core.compare_wordpress().await;
                core.started(&mut first);
                // Sites not scanned for a day.
                core.scan_all_security(true).await;
                drop(core);
                tokio::time::sleep(CHECK_EVERY).await;
            }
        });
    }

    /// One of the first rounds is over; what waited for them can be told now.
    fn started(&self, first: &mut bool) {
        if std::mem::take(first) && self.starting.fetch_sub(1, Ordering::SeqCst) == 1 {
            let _ = self.changed.send(Changed::Alerts);
            self.outbox.notify_one();
            self.reports.wake.notify_one();
        }
    }

    /// Sign out on the site (`oauth/revoke`), then delete the secret and the site.
    pub async fn remove_site(&self, id: i64) -> Result<Removed, SiteError> {
        self.restore_holds(id)?;
        self.end_backups_of(id).await;
        let _work = self.working().await;
        let site = self.site(id)?;
        let (signed_out, message) = match site.mode {
            _ if site.never_signed_in() => (true, "Removed.".to_string()),
            Mode::ClassicMonks => match self.revoke_grant(&site, Grant::Operator).await {
                Ok(()) => (true, "Removed. WP Sites HQ signed out of the site.".to_string()),
                Err(e) => (
                    false,
                    format!("Removed here, but the site couldn't be told ({e}). Remove the connection under AI > MCP on the site, or it ends by itself within 30 days."),
                ),
            },
            Mode::Basic => (
                false,
                "Removed. The application password still exists on the site: delete it under Users > Profile if nothing else uses it.".to_string(),
            ),
        };
        if site.agent_access {
            let _ = self.revoke_grant(&site, Grant::Agent).await;
        }
        self.db(|c| {
            self.delete_named(c, &secret_name(id))?;
            self.delete_named(c, &Grant::Agent.secret(id))?;
            self.delete_named(c, &folder_name(id))?;
            crate::backup::restore::forget_secrets(self, c, id)?;
            sites::delete(c, id)
        })?;
        self.limits.folders.remove(&site.url);
        self.forget_icon(id);
        self.forget_checks(id);
        self.forget_listed(id);
        self.refresh_locks
            .lock()
            .unwrap()
            .retain(|(site, _), _| *site != id);
        self.notify();
        // Its alerts went with it.
        let _ = self.changed.send(Changed::Alerts);
        Ok(Removed {
            signed_out,
            message,
        })
    }

    pub(crate) async fn revoke_grant(&self, site: &Site, grant: Grant) -> Result<(), SiteError> {
        let client = grant
            .client(site)
            .ok_or_else(|| plain("no sign-in details"))?;
        let endpoint = client
            .revocation_endpoint
            .as_deref()
            .ok_or_else(|| plain("the site has no sign-out address"))?;
        let tokens = self.tokens(site.id, grant)?;
        // Waits for an in-flight refresh, so the token revoked is the current one.
        let lock = self.refresh_lock(site.id, grant);
        let _one = lock.lock().await;
        let tokens = self.tokens(site.id, grant).unwrap_or(tokens);
        oauth::revoke(
            &self.http,
            &self.limits,
            &site.url,
            endpoint,
            &client.client_id,
            &tokens.refresh_token,
        )
        .await?;
        Ok(())
    }
}

/// The detail for a healthy site: the note when it refused the check, else how
/// long it took. The UI shows both notes on a healthy site ("Slow", "Answered, but").
pub(crate) fn answered(ms: i64, note: &str) -> String {
    if !note.is_empty() {
        return note.into();
    }
    let said = if ms > SLOW {
        "Slow: the home page took"
    } else {
        "Answered in"
    };
    format!("{said} {:.1} s.", ms as f64 / 1000.0)
}

/// `root` + `route`, for both `/wp-json/` and `?rest_route=/` roots.
pub fn rest_url(root: &str, route: &str) -> String {
    if let Some(i) = root.find("rest_route=") {
        format!("{}{}", &root[..i + "rest_route=".len()], route)
    } else {
        format!("{}{}", root.trim_end_matches('/'), route)
    }
}

fn rest_json(reply: &Reply) -> Result<Value, SiteError> {
    if reply.status == 200
        && let Some(v) = reply.json()
    {
        return Ok(v);
    }
    Err(plain(net::explain_status(reply).map_or_else(
        || {
            format!(
                "The site's REST API answered {} and nothing WP Sites HQ could read.",
                reply.status
            )
        },
        String::from,
    )))
}

/// The `result` of a JSON-RPC reply, or its error in plain words.
pub(crate) fn rpc_result(reply: Reply) -> Result<Value, SiteError> {
    let parsed: Option<Value> = reply.json();
    match parsed {
        Some(mut v) if v.get("result").is_some() => Ok(v["result"].take()),
        Some(v) if v.get("error").is_some() => Err(plain(format!(
            "Classic Monks said: {}",
            v["error"]["message"].as_str().unwrap_or("an unknown error")
        ))),
        _ if net::php_fatal(&reply.body) => Err(plain(
            "The site answers with a PHP fatal error. Fix the error on the site (its PHP error log names it), then check again.",
        )),
        _ => Err(plain(net::explain_status(&reply).map_or_else(
            || {
                if reply.status == 401 {
                    "The site refused WP Sites HQ's sign-in.".to_string()
                } else {
                    format!(
                        "The site answered {} and nothing WP Sites HQ could read.",
                        reply.status
                    )
                }
            },
            String::from,
        ))),
    }
}

/// The tools in a `tools/list` result, and the ones that only read.
pub(crate) fn tool_names(list: &Value) -> (Vec<&str>, Vec<&str>) {
    let tools = list["tools"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let names = tools.iter().filter_map(|t| t["name"].as_str()).collect();
    let read_only = tools
        .iter()
        .filter(|t| t["annotations"]["readOnlyHint"] == true)
        .filter_map(|t| t["name"].as_str())
        .collect();
    (names, read_only)
}

/// A tool call's structured output, or its error text. With a site at hand, use `Core::tool_output`.
pub(crate) fn tool_output(result: Value) -> Result<Value, SiteError> {
    if result["isError"] == true {
        let err = &result["structuredContent"];
        let msg = err["error"]
            .as_str()
            .or_else(|| result["content"][0]["text"].as_str())
            .unwrap_or("The tool failed.");
        if err["code"] == "cm_approval_required"
            && let Some(url) = err["approve_url"].as_str()
        {
            return Err(SiteError::NeedsApproval {
                message: site_said(msg),
                approve_url: url.to_string(),
            });
        }
        if err["code"] == "cm_module_disabled" {
            return Err(SiteError::ModuleOff(site_said(msg)));
        }
        return Err(plain(site_said(msg)));
    }
    if let Some(s) = result.get("structuredContent") {
        return Ok(s.clone());
    }
    let text = result["content"][0]["text"].as_str().unwrap_or("null");
    Ok(serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.into())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testsite::{Refresh, TestSite};
    use crate::{Options, sites::Mode};

    async fn core() -> (tempfile::TempDir, Arc<Core>) {
        let home = tempfile::tempdir().unwrap();
        let opts = Options {
            keychain: Ok(keyring_core::mock::Store::new().unwrap()),
            ..Default::default()
        };
        let core = Core::start(home.path(), opts).await.unwrap();
        (home, core)
    }

    #[test]
    fn site_errors_lose_their_html() {
        assert_eq!(
            site_said(
                "<strong>Error:</strong> The email could not be sent. <a href=\"https://wordpress.org/x/\">Get support</a>.\n"
            ),
            "Error: The email could not be sent. Get support."
        );
        assert_eq!(
            site_said("Tom &amp; Ana&#8217;s post"),
            "Tom & Ana\u{2019}s post"
        );
        let e = tool_output(json!({ "isError": true, "content": [{ "text": "<b>No</b> way" }] }));
        assert_eq!(e.unwrap_err().to_string(), "No way");
    }

    /// The browser: follows the site's consent redirect back to the loopback.
    fn browser(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move { reqwest::get(url).await });
        Ok(())
    }

    async fn added(core: &Core, site: &TestSite) -> Site {
        core.add_site_oauth(&site.url, browser).await.unwrap()
    }

    fn expire(core: &Core, id: i64) {
        let mut t: Tokens = core.load_secret(id).unwrap();
        t.expires_at = 0;
        core.save_secret(id, &t).unwrap();
    }

    #[test]
    fn a_slow_home_page_is_a_note() {
        assert_eq!(answered(800, ""), "Answered in 0.8 s.");
        assert_eq!(answered(SLOW, ""), "Answered in 3.0 s.");
        assert_eq!(answered(4200, ""), "Slow: the home page took 4.2 s.");
        assert_eq!(answered(4200, "Refused."), "Refused.");
    }

    #[test]
    fn version_floor_and_rest_urls() {
        for v in ["7.1", "7.1.3", "7.1-beta2", "7.2", "8.0", "10", "unknown"] {
            assert!(at_least_7_1(v), "{v}");
        }
        for v in ["7.0.7", "7.0", "6.9.4", "5.6"] {
            assert!(!at_least_7_1(v), "{v}");
        }
        assert_eq!(
            rest_url("https://a/wp-json/", "/wp/v2/users/me"),
            "https://a/wp-json/wp/v2/users/me"
        );
        assert_eq!(
            rest_url("https://a/?rest_route=/", "/wp/v2/users/me"),
            "https://a/?rest_route=/wp/v2/users/me"
        );
    }

    #[tokio::test]
    async fn oauth_site_is_added_with_its_capabilities() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        assert_eq!(s.mode, Mode::ClassicMonks);
        assert_eq!(
            s.api_url,
            format!("{}/wp-json/classic-monks/v1/mcp", site.url)
        );
        assert_eq!(s.name, "Test Site");
        assert_eq!(s.wp_version.as_deref(), Some("7.1.3"));
        assert_eq!(s.cm_version.as_deref(), Some("2.6.0-dev"));
        assert_eq!(s.capabilities["plugin"]["name"], "Classic Monks Pro");
        assert_eq!(s.capabilities["connector"]["version"], "1.1.0");
        assert_eq!(
            s.capabilities["connector"]["hosts"][1]["name"],
            "WP Sites HQ"
        );
        assert_eq!(s.capabilities["operator"], true);
        assert_eq!(s.capabilities["degraded"], false);
        assert!(
            s.capabilities["read_only"]
                .as_array()
                .unwrap()
                .iter()
                .any(|t| t == "get-posts")
        );
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert!(site.state().seen_x_cm > 0, "X-CM-Authorization is sent too");
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert!(err.to_string().contains("already"), "{err}");
    }

    #[tokio::test]
    async fn a_site_whose_host_blocks_well_known_is_added_over_rest() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        {
            let mut s = site.state();
            s.new_connector = true;
            s.host_blocks_dots = true;
        }
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        let msg = err.to_string();
        assert!(msg.contains("host blocks"), "{msg}");
        assert!(!msg.contains("no WP Sites HQ connection"), "{msg}");

        site.state().rest_discovery = true;
        let s = added(&core, &site).await;
        assert_eq!(s.mode, Mode::ClassicMonks);
        assert_eq!(
            s.api_url,
            format!("{}/wp-json/classic-monks/v1/mcp", site.url)
        );
        assert_eq!(s.name, "Test Site");
        assert_eq!(s.capabilities["operator"], true);
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
    }

    #[tokio::test]
    async fn a_site_from_a_list_is_signed_in_to_with_add_a_site() {
        let site = TestSite::start().await;
        let (_home, core) = core().await;
        let list = format!("url,name,tags\n{},Bakery,shops\n", site.url);
        let list = core.read_site_list(&list).unwrap();
        assert_eq!(core.add_site_list(&list).unwrap(), 1);
        let listed = core.sites().unwrap().remove(0);
        core.check_connected(listed.id, None).await;
        let s = core.site(listed.id).unwrap();
        assert!(s.health_detail.starts_with("Not signed in yet."), "{s:?}");
        let s = core.add_site_oauth(&site.url, browser).await.unwrap();
        assert_eq!((s.id, s.tags.len()), (listed.id, 1));
        assert!(!s.never_signed_in() && !s.sign_in_again);
        let e = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert!(e.to_string().contains("already"), "{e}");
    }

    #[tokio::test]
    async fn twenty_parallel_calls_cause_one_refresh() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        let before = core.refreshes.load(Ordering::SeqCst);
        expire(&core, s.id);
        let calls: Vec<_> = (0..20)
            .map(|_| {
                let core = core.clone();
                tokio::spawn(async move { core.call_ability(s.id, "get-posts", json!({})).await })
            })
            .collect();
        for c in calls {
            c.await.unwrap().unwrap();
        }
        assert_eq!(core.refreshes.load(Ordering::SeqCst) - before, 1);
        assert_eq!(site.state().refreshes, 1);
    }

    #[tokio::test]
    async fn a_lost_refresh_is_not_retried() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        site.state().refresh = Refresh::ServerError;
        expire(&core, s.id);
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert!(matches!(err, SiteError::SignInAgain), "{err}");
        assert!(core.site(s.id).unwrap().sign_in_again);
        site.state().refresh = Refresh::Normal;
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert!(matches!(err, SiteError::SignInAgain));
        assert_eq!(core.refreshes.load(Ordering::SeqCst), 1, "no second try");
        assert_eq!(site.state().refreshes, 0);
    }

    #[tokio::test]
    async fn a_php_fatal_error_at_renewal_keeps_the_sign_in() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        // PHP died before WordPress ran (a broken prepend file or mu-plugin): nothing was renewed.
        site.state().php_fatal = true;
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert!(err.to_string().contains("PHP fatal error"), "{err}");
        expire(&core, s.id);
        core.refresh_all().await;
        assert!(!core.site(s.id).unwrap().sign_in_again);
        site.state().php_fatal = false;
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
        assert_eq!(
            site.state().refreshes,
            1,
            "renewed once the site works again"
        );
    }

    #[tokio::test]
    async fn a_refused_token_is_refreshed_once_and_the_call_repeated() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        site.state().access_tokens.clear();
        let out = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
        assert_eq!(out, json!({ "posts": [], "total": 0 }));
        assert_eq!(site.state().refreshes, 1);
    }

    #[tokio::test]
    async fn a_corrupt_secret_says_sign_in_again_until_signed_in() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        core.set_group(s.id, Some("Clients")).unwrap();
        core.add_note(s.id, "Ask before updating").unwrap();
        core.db(|c| {
            c.execute(
                "UPDATE credentials SET blob = x'00ff' WHERE name = ?1",
                [secret_name(s.id)],
            )
        })
        .unwrap();

        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "WP Sites HQ can't read this site's saved sign-in. Sign in again."
        );
        assert!(core.site(s.id).unwrap().sign_in_again);
        core.check_site(s.id).await;
        assert_eq!(core.site(s.id).unwrap().health, Health::Warning);

        let again = core.sign_in_again_oauth(s.id, browser).await.unwrap();
        assert_eq!(again.id, s.id);
        assert!(!again.sign_in_again);
        assert_eq!(again.group.as_deref(), Some("Clients"));
        assert_eq!(again.notes.len(), 1);
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn signing_in_again_gives_back_the_old_grant() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        assert_eq!(site.state().live_grants(), 1);
        core.sign_in_again_oauth(s.id, browser).await.unwrap();
        assert_eq!(site.state().revoked, 1);
        assert_eq!(site.state().live_grants(), 1, "only the new grant is left");
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();

        // An unreadable secret can't be given back: the new sign-in still works.
        core.db(|c| {
            c.execute(
                "UPDATE credentials SET blob = x'00ff' WHERE name = ?1",
                [secret_name(s.id)],
            )
        })
        .unwrap();
        core.sign_in_again_oauth(s.id, browser).await.unwrap();
        assert_eq!(site.state().revoked, 1);
        assert_eq!(site.state().live_grants(), 2);
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn remove_signs_out_on_the_site_then_deletes_secrets() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        let removed = core.remove_site(s.id).await.unwrap();
        assert!(removed.signed_out, "{}", removed.message);
        assert_eq!(site.state().revoked, 1);
        assert!(core.sites().unwrap().is_empty());
        let left: i64 = core
            .db(|c| c.query_row("SELECT count(*) FROM credentials", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(left, 0);
    }

    #[tokio::test]
    async fn wordpress_below_7_1_is_refused() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().feed_version = Some("7.0.7".into());
        let err = core
            .add_site_oauth(&site.url, |_| {
                panic!("no browser for a site that is too old")
            })
            .await
            .unwrap_err();
        assert_eq!(
            err.to_string(),
            "This site runs WordPress 7.0.7. Update WordPress to 7.1 or newer first."
        );

        // The feed hides the version: the sign-in happens, then the grant is given back.
        site.state().feed_version = None;
        site.state().wp_version = "7.0.7".into();
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert!(matches!(err, SiteError::TooOld(_)), "{err}");
        assert_eq!(site.state().revoked, 1);
        assert!(core.sites().unwrap().is_empty());
        let err = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap_err();
        assert!(matches!(err, SiteError::TooOld(_)), "{err}");
    }

    #[tokio::test]
    async fn host_that_strips_authorization_still_works_over_x_cm() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().strip_authorization = true;
        let s = added(&core, &site).await;
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn a_check_sees_which_plugin_runs_the_connector() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        // Classic Monks Pro removed: WP Sites HQ's copy runs the same grant.
        site.state().hq_plugin = json!({ "name": "WP Sites HQ", "version": "1.0.0" });
        site.state().hq_connector = json!({ "version": "1.1.0", "hosts": [
            { "name": "WP Sites HQ", "version": "1.0.0", "connector": "1.1.0" },
        ] });
        core.check_site(s.id).await;
        let s = core.site(s.id).unwrap();
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(s.cm_version.as_deref(), Some("1.0.0"));
        assert_eq!(s.capabilities["plugin"]["name"], "WP Sites HQ");
        assert_eq!(
            s.capabilities["connector"]["hosts"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        // A Classic Monks from before the library names neither.
        site.state().hq_plugin = json!({ "version": "2.5.0" });
        site.state().hq_connector = Value::Null;
        core.check_site(s.id).await;
        let s = core.site(s.id).unwrap();
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(s.cm_version.as_deref(), Some("2.5.0"));
        assert!(s.capabilities["plugin"]["name"].is_null());
        assert!(s.capabilities["connector"].is_null());
    }

    #[tokio::test]
    async fn released_classic_monks_is_degraded() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().no_hq = true;
        let s = added(&core, &site).await;
        assert_eq!(s.capabilities["degraded"], true);
        assert_eq!(s.wp_version.as_deref(), Some("7.1.3"), "from the feed");
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
    }

    #[test]
    fn the_rest_root_stays_on_the_site() {
        let site = Url::parse("https://shop.example").unwrap();
        let root = |l: &str| rest_root_from_link(&site, [l].into_iter());
        let rel = "rel=\"https://api.w.org/\"";
        assert_eq!(
            root(&format!("<https://shop.example/?rest_route=/>; {rel}")).as_deref(),
            Some("https://shop.example/?rest_route=/")
        );
        // A proxy that hides HTTPS: back to https, never the password over http.
        assert_eq!(
            root(&format!("<http://shop.example/wp-json/>; {rel}")).as_deref(),
            Some("https://shop.example/wp-json/")
        );
        assert_eq!(
            root(&format!("<https://other.example/wp-json/>; {rel}")),
            None
        );
        assert_eq!(
            root(&format!("<http://shop.example:8080/wp-json/>; {rel}")),
            None
        );
        // Brackets the wrong way round don't panic.
        assert_eq!(root(&format!("x>y<; {rel}")), None);
        assert_eq!(root("<https://shop.example/wp-json/>; rel=\"next\""), None);
    }

    #[tokio::test]
    async fn a_basic_site_switches_to_the_plugin_connection() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        core.set_tags(s.id, &["client".into()]).unwrap();
        // WP Sites HQ installed on the site: sign in through it, same site row.
        let s = core.sign_in_again_oauth(s.id, browser).await.unwrap();
        assert_eq!(s.mode, Mode::ClassicMonks);
        assert_eq!(s.tags, ["client"]);
        assert_eq!(s.capabilities["plugin"]["name"], "Classic Monks Pro");
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(core.sites().unwrap().len(), 1);
    }

    /// What adding a site whose connection is off says.
    async fn off_says(set: impl FnOnce(&mut crate::testsite::State)) -> String {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        {
            let mut s = site.state();
            s.mcp_off = true;
            set(&mut s);
        }
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        err.to_string()
    }

    const CM_SWITCH: &str = "open Classic Monks > AI > MCP Server, turn on Enable MCP Server";
    const HQ_SWITCH: &str = "open Settings > WP Sites HQ, turn on Allow WP Sites HQ to connect";
    const NO_CONNECTION: &str = "no WP Sites HQ connection";

    #[tokio::test]
    async fn classic_monks_switched_off_names_its_switch() {
        let msg = off_says(|s| s.namespaces = vec!["classic-monks/v1"]).await;
        assert!(msg.contains(CM_SWITCH), "{msg}");
        // Plain permalinks: the index is read at ?rest_route=/.
        let msg = off_says(|s| {
            s.namespaces = vec!["classic-monks/v1"];
            s.plain_permalinks = true;
        })
        .await;
        assert!(msg.contains(CM_SWITCH), "{msg}");
    }

    #[tokio::test]
    async fn with_both_plugins_the_classic_monks_switch_is_named() {
        // Classic Monks' connector runs, so its switch is the one.
        let msg = off_says(|s| s.namespaces = vec!["classic-monks/v1", "wp-sites-hq/v1"]).await;
        assert!(msg.contains(CM_SWITCH), "{msg}");
    }

    #[tokio::test]
    async fn classic_monks_switched_off_beside_novamira_names_its_switch() {
        let msg = off_says(|s| {
            s.namespaces = vec!["classic-monks/v1"];
            s.novamira = true;
        })
        .await;
        assert!(msg.contains(CM_SWITCH), "{msg}");
    }

    #[tokio::test]
    async fn hq_plugin_switched_off_names_its_switch() {
        let msg = off_says(|s| s.namespaces = vec!["wp-sites-hq/v1"]).await;
        assert!(msg.contains(HQ_SWITCH), "{msg}");
    }

    #[tokio::test]
    async fn no_plugin_keeps_the_general_message() {
        let msg = off_says(|_| {}).await;
        assert!(msg.contains(NO_CONNECTION), "{msg}");
    }

    #[tokio::test]
    async fn a_listed_endpoint_is_not_called_switched_off() {
        // The switch is on, but something blocks the endpoint: don't send the user to the switch.
        let msg = off_says(|s| {
            s.namespaces = vec!["classic-monks/v1"];
            s.mcp_listed = true;
        })
        .await;
        assert!(msg.contains(NO_CONNECTION), "{msg}");
    }

    #[tokio::test]
    async fn an_unreadable_index_keeps_the_general_message() {
        let msg = off_says(|s| {
            s.namespaces = vec!["classic-monks/v1"];
            s.index_blocked = true;
        })
        .await;
        assert!(msg.contains(NO_CONNECTION), "{msg}");
    }

    #[tokio::test]
    async fn basic_mode() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().mcp_off = true;
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert!(err.to_string().contains("Basic mode"), "{err}");

        let err = core
            .add_site_basic(&site.url, "admin", "wrong")
            .await
            .unwrap_err();
        assert!(err.to_string().contains("didn't accept"), "{err}");

        let s = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        assert_eq!(s.mode, Mode::Basic);
        assert_eq!(s.name, "Test Site");
        assert_eq!(s.api_url, format!("{}/wp-json/", site.url));
        assert_eq!(
            (s.wp_version.as_deref(), s.php_version.as_deref()),
            (Some("7.1.3"), Some("8.4.26"))
        );
        assert_eq!(s.capabilities["install_plugins"], true);
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);

        site.state().app_password = "revoked".into();
        core.check_site(s.id).await;
        let s = core.site(s.id).unwrap();
        assert!(s.sign_in_again);
        let removed = core.remove_site(s.id).await.unwrap();
        assert!(!removed.signed_out);
    }

    fn folder(user: &str, pass: &str) -> AppPassword {
        AppPassword {
            username: user.into(),
            password: pass.into(),
        }
    }

    /// The browser on a site behind a folder password: the person types it into the browser's prompt.
    fn browser_behind(url: &str) -> std::io::Result<()> {
        let url = url.to_string();
        tokio::spawn(async move {
            reqwest::Client::new()
                .get(url)
                .basic_auth("staging", Some("let me in"))
                .send()
                .await
        });
        Ok(())
    }

    #[tokio::test]
    async fn a_site_behind_a_folder_password_is_added_with_it() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().folder_password = Some(("staging".into(), "let me in".into()));

        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_NEEDED);
        assert!(core.sites().unwrap().is_empty());

        let s = core
            .add_site_oauth_folder(
                &site.url,
                Some(folder(" staging ", "let me in")),
                browser_behind,
            )
            .await
            .unwrap();
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(s.folder_user.as_deref(), Some("staging"));
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();
        // Saved sealed, and read back at start.
        core.limits.folders.remove(&s.url);
        core.load_folders();
        assert_eq!(
            core.site(s.id).unwrap().folder_user.as_deref(),
            Some("staging")
        );
        core.call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap();

        // The host changes the folder password: the app says so, the sign-in stays.
        site.state().folder_password = Some(("staging".into(), "new one".into()));
        core.check_site(s.id).await;
        let after = core.site(s.id).unwrap();
        assert_eq!(after.health, Health::Warning);
        assert_eq!(after.health_detail, net::FOLDER_WRONG);
        assert!(!after.sign_in_again);
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_WRONG);
        expire(&core, s.id);
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_WRONG);
        assert!(
            !core.site(s.id).unwrap().sign_in_again,
            "a renewal stopped by the folder password keeps the sign-in"
        );

        let s = core
            .set_folder_password(s.id, Some(&folder("staging", "new one")))
            .unwrap();
        core.check_site(s.id).await;
        assert_eq!(core.site(s.id).unwrap().health, Health::Ok);

        let err = core
            .set_folder_password(s.id, Some(&folder("staging", "")))
            .unwrap_err();
        assert!(err.to_string().contains("Enter both"), "{err}");
        let s = core.set_folder_password(s.id, None).unwrap();
        assert_eq!(s.folder_user, None);
        let err = core
            .call_ability(s.id, "get-posts", json!({}))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_NEEDED);

        core.set_folder_password(s.id, Some(&folder("staging", "new one")))
            .unwrap();
        core.remove_site(s.id).await.unwrap();
        let left: i64 = core
            .db(|c| c.query_row("SELECT COUNT(*) FROM credentials", [], |r| r.get(0)))
            .unwrap();
        assert_eq!(left, 0, "removing the site deletes its folder password");
        assert!(core.limits.folders.username(&s.url).is_none());
    }

    /// A security plugin checks the user early: only the folder password in a REST
    /// request is tried as an application password, unless X-CM-Authorization is sent.
    #[tokio::test]
    async fn a_site_behind_a_folder_password_with_an_early_user_check_is_added() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        {
            let mut s = site.state();
            s.folder_password = Some(("staging".into(), "let me in".into()));
            s.early_user_check = true;
        }
        let bare = reqwest::Client::new()
            .get(format!("{}/wp-json/", site.url))
            .basic_auth("staging", Some("let me in"))
            .send()
            .await
            .unwrap();
        assert_eq!(bare.status(), 401);
        assert!(bare.text().await.unwrap().contains("invalid_username"));

        site.state().namespaces = vec!["wp-sites-hq/v1"];
        let pw = "abcd efgh ijkl mnop qrst uvwx";
        let s = core
            .add_site_basic_folder(&site.url, "admin", pw, Some(folder("staging", "let me in")))
            .await
            .unwrap();
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(site.state().folder_refused, 0);
    }

    #[tokio::test]
    async fn a_wrong_folder_password_at_add_is_named() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().folder_password = Some(("staging".into(), "let me in".into()));
        let err = core
            .add_site_oauth_folder(&site.url, Some(folder("staging", "nope")), browser_behind)
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_WRONG);
        assert!(core.sites().unwrap().is_empty());
        assert!(core.limits.folders.username(&site.url).is_none());
    }

    #[tokio::test]
    async fn basic_mode_behind_a_folder_password_needs_a_plugin() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().folder_password = Some(("staging".into(), "let me in".into()));
        let pw = "abcd efgh ijkl mnop qrst uvwx";
        let err = core
            .add_site_basic(&site.url, "admin", pw)
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FOLDER_NEEDED);
        let err = core
            .add_site_basic_folder(&site.url, "admin", pw, Some(folder("staging", "let me in")))
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), NEEDS_PLUGIN);

        site.state().namespaces = vec!["wp-sites-hq/v1"];
        let s = core
            .add_site_basic_folder(&site.url, "admin", pw, Some(folder("staging", "let me in")))
            .await
            .unwrap();
        assert_eq!(s.mode, Mode::Basic);
        assert_eq!(s.health, Health::Ok, "{}", s.health_detail);
        assert_eq!(s.folder_user.as_deref(), Some("staging"));
    }

    #[tokio::test]
    async fn a_firewall_403_names_the_usual_causes() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        site.state().firewall = true;
        let err = core.add_site_oauth(&site.url, browser).await.unwrap_err();
        assert_eq!(err.to_string(), net::FIREWALL);
        let err = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap_err();
        assert_eq!(err.to_string(), net::FIREWALL);

        site.state().firewall = false;
        let s = core
            .add_site_basic(&site.url, "admin", "abcd efgh ijkl mnop qrst uvwx")
            .await
            .unwrap();
        site.state().firewall = true;
        core.check_site(s.id).await;
        let s = core.site(s.id).unwrap();
        assert_eq!(s.health_detail, net::FIREWALL);
        assert!(!s.sign_in_again, "a firewall isn't a lost sign-in");
    }

    #[tokio::test]
    async fn every_grant_is_renewed_at_start_and_down_sites_show() {
        let (_h, core) = core().await;
        let site = TestSite::start().await;
        let s = added(&core, &site).await;
        core.refresh_all().await;
        assert_eq!(site.state().refreshes, 1);
        site.state().home_status = 503;
        core.check_all().await;
        let s = core.site(s.id).unwrap();
        assert_eq!(s.health, Health::Down);
        assert_eq!(s.health_detail, "The home page answered 503.");
    }
}
