// SPDX-License-Identifier: GPL-3.0-or-later
//! HTTP client that trusts exactly what the OS trusts.
//!
//! reqwest's `rustls` backend verifies with `rustls-platform-verifier`, so sites
//! signed by a locally trusted CA (WordPress Studio, Local, mkcert) work with no
//! flags or environment variables.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue};
use rustls::CertificateError;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// At most this many requests to one site at a time (plan 5.3).
pub const PER_SITE: usize = 2;
/// At most this many requests overall.
pub const GLOBAL: usize = 8;
/// Tries for a read-only request: the first and two retries.
const TRIES: u32 = 3;
const MAX_WAIT: Duration = Duration::from_secs(10);
/// A change may download and unpack a zip on the site, and is never sent
/// twice, so it gets far longer to answer than a read.
const WRITE_WAIT: Duration = Duration::from_secs(300);

/// Far more than any answer the app asks for: a page of a backup is a few megabytes.
const LARGEST_BODY: usize = 384 * 1024 * 1024;

/// The client for sites: it carries tokens, app passwords and sign-in codes, so it
/// follows a redirect only on the same host (http may move to https). reqwest drops
/// `Authorization` on another host but not `X-CM-Authorization`, and a 307 replays a
/// token request's body. Requests with no credentials use [`probe`].
pub fn client() -> reqwest::Result<reqwest::Client> {
    client_builder().build()
}

/// [`client`], for a caller that already looked the site's name up.
pub(crate) fn client_builder() -> reqwest::ClientBuilder {
    reqwest::Client::builder()
        .user_agent(concat!("WPSitesHQ/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            let (to, from) = (a.url(), &a.previous()[0]);
            if a.previous().len() > 10 {
                a.error("too many redirects")
            } else if to.host_str() == from.host_str()
                && (to.origin() == from.origin() || to.scheme() == "https")
            {
                a.follow()
            } else {
                a.stop()
            }
        }))
}

/// For monitoring: a visitor's request, which also hands back the certificate.
pub fn probe() -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .user_agent(concat!(
            "WPSitesHQ/",
            env!("CARGO_PKG_VERSION"),
            " (uptime)"
        ))
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .tls_info(true)
        .build()
}

/// A request failure in plain words. The cause stays in `source`; none when the
/// hosting's folder password stopped the request before WordPress saw it.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
pub struct NetError {
    pub message: &'static str,
    #[source]
    pub source: Option<reqwest::Error>,
}

impl NetError {
    /// The request never reached the site, so the site can't have acted on it.
    pub fn never_sent(&self) -> bool {
        self.source
            .as_ref()
            .is_none_or(|s| s.is_connect() && rustls_error(s).is_none())
    }

    /// The secure connection failed, not the site behind it.
    pub fn is_tls(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(|s| rustls_error(s).is_some())
    }

    /// When the certificate that was refused ended, unix seconds. Only Linux says.
    pub fn cert_ended(&self) -> Option<i64> {
        match rustls_error(self.source.as_ref()?)? {
            rustls::Error::InvalidCertificate(CertificateError::ExpiredContext {
                not_after,
                ..
            }) => i64::try_from(not_after.as_secs()).ok(),
            _ => None,
        }
    }

    /// The site sends a request round in circles.
    pub fn is_redirect_loop(&self) -> bool {
        self.source
            .as_ref()
            .is_some_and(reqwest::Error::is_redirect)
    }
}

/// Monitoring knows the certificate ended by this, as it can't read one that has.
pub const EXPIRED: &str = "This site's certificate has expired.";
pub const FOLDER_NEEDED: &str = "This site is behind a folder password set on the hosting. Enter that username and password under Folder password, then try again.";
pub const FOLDER_WRONG: &str = "The hosting didn't accept the folder password for this site. Check the username and password under Folder password, then try again.";
pub const FOLDER_OLD_PLUGIN: &str = "Update the WP Sites HQ plugin or Classic Monks on the site. Older versions can't sign in behind a folder password.";
/// Sent in X-CM-Authorization when a request behind a folder password carries no
/// credential of the app's own, so the plugin never tries the folder password as one.
const NO_CREDENTIAL: &str = "Anonymous";

/// Folder passwords: HTTP Basic auth the hosting puts in front of a site (.htpasswd).
/// Keyed by the site's address without its scheme, so http and https share one.
#[derive(Default)]
pub struct Folders(std::sync::RwLock<Vec<(String, String, HeaderValue)>>);

impl Clone for Folders {
    fn clone(&self) -> Self {
        Self(std::sync::RwLock::new(self.0.read().unwrap().clone()))
    }
}

fn folder_key(url: &reqwest::Url) -> String {
    let port = url.port().map(|p| format!(":{p}")).unwrap_or_default();
    let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
    format!("{host}{port}{}", url.path().trim_end_matches('/'))
}

impl Folders {
    pub fn set(&self, site: &str, username: &str, password: &str) {
        use base64::Engine;
        let Ok(url) = reqwest::Url::parse(site) else {
            return;
        };
        let token =
            base64::engine::general_purpose::STANDARD.encode(format!("{username}:{password}"));
        let Ok(mut header) = HeaderValue::from_str(&format!("Basic {token}")) else {
            return;
        };
        header.set_sensitive(true);
        let key = folder_key(&url);
        let mut all = self.0.write().unwrap();
        all.retain(|(k, ..)| *k != key);
        all.push((key, username.to_string(), header));
    }

    pub fn remove(&self, site: &str) {
        if let Ok(url) = reqwest::Url::parse(site) {
            let key = folder_key(&url);
            self.0.write().unwrap().retain(|(k, ..)| *k != key);
        }
    }

    /// The folder username saved for exactly this site.
    pub fn username(&self, site: &str) -> Option<String> {
        let key = folder_key(&reqwest::Url::parse(site).ok()?);
        let all = self.0.read().unwrap();
        all.iter()
            .find(|(k, ..)| *k == key)
            .map(|(_, u, _)| u.clone())
    }

    /// The `Authorization` value for a request to `url`: the folder password of the
    /// site it falls under (the deepest one, when sites nest).
    pub fn header(&self, url: &reqwest::Url) -> Option<HeaderValue> {
        let want = folder_key(url);
        let all = self.0.read().unwrap();
        all.iter()
            .filter(|(k, ..)| {
                want == *k
                    || want
                        .strip_prefix(k.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            })
            .max_by_key(|(k, ..)| k.len())
            .map(|(_, _, h)| h.clone())
    }
}

/// The hosting's own password prompt (Basic auth with a page or nothing), not WordPress's JSON.
fn folder_refused(reply: &Reply) -> bool {
    reply.status == 401
        && reply
            .headers
            .get_all(reqwest::header::WWW_AUTHENTICATE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .any(|v| v.trim_start().to_ascii_lowercase().starts_with("basic"))
        && reply.json::<serde_json::Value>().is_none()
}

/// WordPress refused a request behind a folder password the hosting accepted, in a
/// way the WP Sites HQ plugin 1.0.6 never does: it tried the folder password as an
/// application password (no credential of ours sent), or ignored ours (Basic).
fn plugin_too_old(reply: &Reply, own: Option<&str>) -> bool {
    let code = match reply.json::<serde_json::Value>() {
        Some(v) if reply.status == 401 => v["code"].as_str().unwrap_or_default().to_string(),
        _ => return false,
    };
    match own {
        None => matches!(
            code.as_str(),
            "invalid_username" | "invalid_email" | "incorrect_password"
        ),
        Some(own) => own.starts_with("Basic ") && code == "rest_not_logged_in",
    }
}

/// Per-site and global request limits. Waiting callers queue in turn. Every
/// request to a site goes through here, so it also carries the folder passwords.
pub struct Limits {
    global: Arc<Semaphore>,
    per_site: Mutex<HashMap<String, Arc<Semaphore>>>,
    site_max: usize,
    /// How often a request is sent at most.
    tries: u32,
    pub folders: Folders,
}

impl Default for Limits {
    fn default() -> Self {
        Self::new(PER_SITE, GLOBAL)
    }
}

impl Limits {
    pub fn new(per_site: usize, global: usize) -> Self {
        Self {
            global: Arc::new(Semaphore::new(global)),
            per_site: Mutex::new(HashMap::new()),
            site_max: per_site,
            tries: TRIES,
            folders: Folders::default(),
        }
    }

    /// For the connection check: one request at a time, each sent once.
    pub fn once(folders: Folders) -> Self {
        Self {
            tries: 1,
            folders,
            ..Self::new(1, 1)
        }
    }

    /// Send one request. To a site with a folder password, `Authorization` carries
    /// that password and the app's own credential moves to `X-CM-Authorization`,
    /// where the WP Sites HQ plugin (1.0.6 and newer) reads it.
    pub async fn execute(
        &self,
        req: reqwest::RequestBuilder,
    ) -> reqwest::Result<reqwest::Response> {
        let (client, req) = req.build_split();
        let mut req = req?;
        if let Some(folder) = self.folders.header(req.url()) {
            let headers = req.headers_mut();
            let own = headers
                .remove(AUTHORIZATION)
                .unwrap_or(HeaderValue::from_static(NO_CREDENTIAL));
            headers.insert("x-cm-authorization", own);
            headers.insert(AUTHORIZATION, folder);
        }
        client.execute(req).await
    }

    /// Site first, then global: a site at its limit never holds a global slot.
    pub async fn acquire(&self, site: &str) -> (OwnedSemaphorePermit, OwnedSemaphorePermit) {
        let sem = self
            .per_site
            .lock()
            .unwrap()
            .entry(site.to_string())
            .or_insert_with(|| Arc::new(Semaphore::new(self.site_max)))
            .clone();
        let site = sem.acquire_owned().await.expect("never closed");
        let global = self
            .global
            .clone()
            .acquire_owned()
            .await
            .expect("never closed");
        (site, global)
    }
}

/// Whether a request may be sent again after a failure (plan 5.3). Every MCP
/// call is a POST, so the caller says what it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Retry {
    /// Reads: retried on timeouts, dropped connections, 429 and 5xx.
    ReadOnly,
    /// Writes: retried only when the request never left the machine.
    Write,
}

/// An answer with its body already read, so the limit covers the whole exchange.
#[derive(Debug)]
pub struct Reply {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Reply {
    pub fn json<T: serde::de::DeserializeOwned>(&self) -> Option<T> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// PHP printed a fatal or parse error into the page (display_errors on), whatever the status said.
/// PHP's own format ("<br />\n<b>Fatal error</b>:  ... on line 3"), not the words in a post about PHP.
pub fn php_fatal(body: &[u8]) -> bool {
    php_said(body).is_some()
}

/// That error, as PHP wrote it, without its markup and not longer than a person reads.
fn php_said(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    let line = text.lines().find(|l| {
        let l = l.trim_start().to_ascii_lowercase();
        [
            "<b>fatal error</b>:",
            "<b>parse error</b>:",
            "fatal error: ",
            "php fatal error: ",
            "parse error: ",
        ]
        .iter()
        .any(|m| l.starts_with(m))
            && (l.contains(" on line ")
                || l.contains("error</b>:  uncaught ")
                || l.contains("error:  uncaught "))
    })?;
    Some(crate::connect::site_said(line).chars().take(300).collect())
}

/// Send under the site's limits, retrying as `retry` allows.
pub async fn send(
    limits: &Limits,
    site: &str,
    retry: Retry,
    build: impl Fn() -> reqwest::RequestBuilder,
) -> Result<Reply, NetError> {
    let mut attempt = 1;
    loop {
        let outcome = {
            let _permits = limits.acquire(site).await;
            let (client, req) = with_wait(build(), retry).build_split();
            let own = req.as_ref().ok().and_then(|r| {
                let own = r.headers().get(AUTHORIZATION)?.to_str().ok()?;
                Some(own.to_string())
            });
            let req = reqwest::RequestBuilder::from_parts(client, req?);
            match limits.execute(req).await {
                Ok(resp) => {
                    let had_folder = limits.folders.header(resp.url()).is_some();
                    let status = resp.status().as_u16();
                    let headers = resp.headers().clone();
                    let reply = read_body(resp).await.map(|body| Reply {
                        status,
                        headers,
                        body,
                    });
                    if let Ok(r) = &reply
                        && folder_refused(r)
                    {
                        return Err(NetError {
                            message: if had_folder {
                                FOLDER_WRONG
                            } else {
                                FOLDER_NEEDED
                            },
                            source: None,
                        });
                    }
                    if let Ok(r) = &reply
                        && had_folder
                        && plugin_too_old(r, own.as_deref())
                    {
                        return Err(NetError {
                            message: FOLDER_OLD_PLUGIN,
                            source: None,
                        });
                    }
                    reply
                }
                Err(e) => Err(e),
            }
        };
        let wait = match &outcome {
            Ok(reply) if should_retry_status(retry, reply.status) => retry_after(&reply.headers),
            Err(e) if should_retry_error(retry, e) => None,
            _ => return outcome.map_err(NetError::from),
        };
        if attempt >= limits.tries {
            return outcome.map_err(NetError::from);
        }
        tokio::time::sleep(wait.unwrap_or(Duration::from_millis(300 * u64::from(attempt)))).await;
        attempt += 1;
    }
}

/// A site that answers without end fills no memory: past the limit the rest is left, and what is here can't be read.
async fn read_body(mut resp: reqwest::Response) -> reqwest::Result<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(part) = resp.chunk().await? {
        if body.len() + part.len() > LARGEST_BODY {
            break;
        }
        body.extend_from_slice(&part);
    }
    Ok(body)
}

fn with_wait(req: reqwest::RequestBuilder, retry: Retry) -> reqwest::RequestBuilder {
    match retry {
        Retry::ReadOnly => req,
        Retry::Write => req.timeout(WRITE_WAIT),
    }
}

fn should_retry_status(retry: Retry, status: u16) -> bool {
    retry == Retry::ReadOnly && matches!(status, 429 | 500 | 502 | 503 | 504)
}

fn should_retry_error(retry: Retry, err: &reqwest::Error) -> bool {
    let never_sent = err.is_connect() && rustls_error(err).is_none();
    match retry {
        Retry::ReadOnly => never_sent || err.is_timeout() || err.is_request(),
        Retry::Write => never_sent,
    }
}

fn retry_after(headers: &HeaderMap) -> Option<Duration> {
    let secs: u64 = headers
        .get(reqwest::header::RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse()
        .ok()?;
    Some(Duration::from_secs(secs).min(MAX_WAIT))
}

pub const FIREWALL: &str = "A security or firewall plugin on the site (for example BBQ Firewall, Wordfence or All In One WP Security) or the host's firewall may be blocking WP Sites HQ. Allow it there, or turn the firewall off while you add the site.";

/// A 403 from the web server or a security plugin: anything but WordPress's
/// own error (`code`) or an OAuth or JSON-RPC one (`error`).
pub fn blocked(reply: &Reply) -> bool {
    reply.status == 403
        && !reply
            .json::<serde_json::Value>()
            .is_some_and(|v| v["code"].is_string() || v.get("error").is_some())
}

/// A 503 that a firewall or a security check wrote, by its own words. Every other one is WordPress in maintenance or a full server.
fn security_page(body: &[u8]) -> bool {
    let text = String::from_utf8_lossy(body);
    let marks = [
        "/cdn-cgi/challenge",
        "cf-browser-verification",
        "Checking your browser",
        "Sucuri",
        "Wordfence",
    ];
    marks.iter().any(|m| text.contains(m))
}

/// A refusal in plain words, with its number: rate limits, firewalls, sign-in, errors of the site and of its server.
/// None for others.
pub fn explain_status(reply: &Reply) -> Option<String> {
    let n = reply.status;
    Some(match n {
        429 => "The site is limiting requests right now. WP Sites HQ slowed down; try again in a minute.".into(),
        403 if blocked(reply) => FIREWALL.into(),
        413 => "The site's server doesn't take a request this large (413). Your host can raise the limit.".into(),
        503 if security_page(&reply.body) => "A firewall or security check in front of the site blocked the request (503). Allow WP Sites HQ in it, or try again later.".into(),
        503 => "The site is in maintenance or overloaded (503). Try again in a few minutes.".into(),
        502 | 504 => format!(
            "The server in front of the site got no answer in time, or none it could use ({n}). The site may be overloaded, or a request took too long. Try again in a minute, then ask your host."
        ),
        500 => "The site answered with an error of its own (500). Often a plugin, a theme or a file on it is broken. The site's error log says which.".into(),
        501..=599 => format!("The site's server answered with an error ({n}). Try again in a minute, then ask your host."),
        _ => return None,
    })
}

/// Why an answer is of no use: PHP's own error if it is in there, or what its status says.
pub fn why_not(reply: &Reply) -> String {
    let n = reply.status;
    if let Some(said) = php_said(&reply.body) {
        return format!(
            "PHP on the site stopped with an error ({n}): {}.",
            said.trim_end_matches('.')
        );
    }
    match n {
        200..=299 => "The site's answer wasn't one WP Sites HQ could read.".into(),
        _ => {
            explain_status(reply).unwrap_or_else(|| format!("The site refused the request ({n})."))
        }
    }
}

impl From<reqwest::Error> for NetError {
    fn from(source: reqwest::Error) -> Self {
        Self {
            message: explain(&source),
            source: Some(source),
        }
    }
}

/// GET `url` and return the HTTP status.
pub async fn get_status(client: &reqwest::Client, url: &str) -> Result<u16, NetError> {
    Ok(client.get(url).send().await?.status().as_u16())
}

fn explain(err: &reqwest::Error) -> &'static str {
    if let Some(tls) = rustls_error(err) {
        return match tls {
            rustls::Error::InvalidCertificate(
                CertificateError::Expired | CertificateError::ExpiredContext { .. },
            ) => EXPIRED,
            rustls::Error::InvalidCertificate(
                CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. },
            ) => "This site's certificate is for a different address.",
            rustls::Error::InvalidCertificate(_) => {
                "This site's certificate isn't trusted by your computer. For a local site (Studio, Local, mkcert), add its certificate authority to your system's trusted certificates."
            }
            _ => "Couldn't make a secure connection to this site.",
        };
    }
    if err.is_timeout() {
        "The site took too long to answer."
    } else if err.is_connect() {
        "Couldn't reach this site. Check the address and that the site is running."
    } else if err.is_builder() {
        "That address isn't a valid web address."
    } else {
        "The request to this site failed."
    }
}

/// Walk the error chain to the rustls error, if there is one.
fn rustls_error(err: &reqwest::Error) -> Option<&rustls::Error> {
    tls_cause(err)
}

pub(crate) fn tls_cause(err: &dyn std::error::Error) -> Option<&rustls::Error> {
    let mut cur: Option<&(dyn std::error::Error + 'static)> = err.source();
    while let Some(e) = cur {
        if let Some(tls) = e.downcast_ref::<rustls::Error>() {
            return Some(tls);
        }
        // io::Error::source() skips the wrapped error, so step into it directly.
        cur = match e.downcast_ref::<std::io::Error>() {
            Some(io) => io
                .get_ref()
                .map(|inner| inner as &(dyn std::error::Error + 'static)),
            None => e.source(),
        };
    }
    None
}

#[cfg(test)]
mod tests {
    #[test]
    fn php_fatal_is_php_s_own_line_not_words_about_it() {
        let html = b"<br />\n<b>Fatal error</b>:  Failed opening required 'x.php' in <b>Unknown</b> on line <b>0</b><br />";
        assert!(php_fatal(html));
        assert!(php_fatal(
            b"PHP Fatal error:  Uncaught Error in /a.php on line 3"
        ));
        assert!(!php_fatal(
            b"<p>A <b>Fatal error</b>: is what PHP prints when a script stops.</p>"
        ));
        assert!(!php_fatal(b"<html>home</html>"));
    }

    use super::*;
    use std::sync::Arc;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;
    use tokio_rustls::rustls::ServerConfig;
    use tokio_rustls::rustls::pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer};

    #[test]
    fn a_change_waits_longer_than_a_read() {
        let http = client().unwrap();
        let wait = |retry| {
            with_wait(http.post("https://example.test/"), retry)
                .build()
                .unwrap()
                .timeout()
                .copied()
        };
        assert_eq!(wait(Retry::Write), Some(WRITE_WAIT));
        assert_eq!(wait(Retry::ReadOnly), None, "reads keep the client's 30 s");
    }

    #[tokio::test]
    async fn self_signed_site_is_not_trusted_in_plain_words() {
        let ck = rcgen::generate_simple_self_signed(vec!["localhost".to_string()]).unwrap();
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(ck.signing_key.serialize_der()));
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_no_client_auth()
            .with_single_cert(vec![ck.cert.der().clone()], key)
            .unwrap();
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.unwrap();
            if let Ok(mut tls) = acceptor.accept(tcp).await {
                let _ = tls.write_all(b"HTTP/1.1 200 OK\r\n\r\n").await;
            }
        });

        let err = get_status(&client().unwrap(), &format!("https://localhost:{port}/"))
            .await
            .unwrap_err();
        assert!(
            err.message
                .starts_with("This site's certificate isn't trusted"),
            "{err} / {:?}",
            err.source
        );
    }

    /// A local server that answers `status` and records how many requests ran at once.
    async fn server(
        status: u16,
        delay: Duration,
    ) -> (
        String,
        Arc<std::sync::atomic::AtomicUsize>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (now, peak, total) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicUsize::new(0)),
        );
        let (p, t) = (peak.clone(), total.clone());
        let app = axum::Router::new().fallback(move || {
            let (now, peak, total) = (now.clone(), peak.clone(), total.clone());
            async move {
                total.fetch_add(1, Ordering::SeqCst);
                let n = now.fetch_add(1, Ordering::SeqCst) + 1;
                peak.fetch_max(n, Ordering::SeqCst);
                tokio::time::sleep(delay).await;
                now.fetch_sub(1, Ordering::SeqCst);
                (axum::http::StatusCode::from_u16(status).unwrap(), "x")
            }
        });
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        (url, p, t)
    }

    #[tokio::test]
    async fn two_per_site_and_eight_overall() {
        use std::sync::atomic::Ordering;
        let (url, peak, _) = server(200, Duration::from_millis(50)).await;
        let limits = Arc::new(Limits::default());
        let http = client().unwrap();
        let one_site: Vec<_> = (0..10)
            .map(|_| {
                let (l, h, u) = (limits.clone(), http.clone(), url.clone());
                tokio::spawn(async move { send(&l, "a", Retry::ReadOnly, || h.get(&u)).await })
            })
            .collect();
        for t in one_site {
            assert_eq!(t.await.unwrap().unwrap().status, 200);
        }
        assert_eq!(peak.load(Ordering::SeqCst), PER_SITE);

        peak.store(0, Ordering::SeqCst);
        let many: Vec<_> = (0..40)
            .map(|i| {
                let (l, h, u) = (limits.clone(), http.clone(), url.clone());
                tokio::spawn(async move {
                    send(&l, &format!("site{}", i % 20), Retry::ReadOnly, || {
                        h.get(&u)
                    })
                    .await
                })
            })
            .collect();
        for t in many {
            t.await.unwrap().unwrap();
        }
        assert_eq!(peak.load(Ordering::SeqCst), GLOBAL);
    }

    #[tokio::test]
    async fn only_reads_are_retried() {
        use std::sync::atomic::Ordering;
        let (url, _, total) = server(503, Duration::ZERO).await;
        let limits = Limits::default();
        let http = client().unwrap();

        let reply = send(&limits, "a", Retry::Write, || http.post(&url))
            .await
            .unwrap();
        assert_eq!((reply.status, total.load(Ordering::SeqCst)), (503, 1));

        total.store(0, Ordering::SeqCst);
        let reply = send(&limits, "a", Retry::ReadOnly, || http.post(&url))
            .await
            .unwrap();
        assert_eq!(
            (reply.status, total.load(Ordering::SeqCst)),
            (503, TRIES as usize)
        );
        assert!(explain_status(&reply).unwrap().contains("(503)"));
    }

    #[tokio::test]
    async fn redirects_to_another_host_are_not_followed() {
        use axum::{Router, http::HeaderMap, response::Redirect, routing::get};
        use std::future::IntoFuture;
        use std::sync::atomic::{AtomicUsize, Ordering};
        let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
        // Another host: localhost is not 127.0.0.1 to the redirect policy.
        let away = format!("http://localhost:{}/", other.local_addr().unwrap().port());
        let seen = Arc::new(AtomicUsize::new(0));
        let s = seen.clone();
        tokio::spawn(
            axum::serve(
                other,
                Router::new().route(
                    "/",
                    get(move |h: HeaderMap| async move {
                        if h.contains_key("x-cm-authorization") {
                            s.fetch_add(1, Ordering::SeqCst);
                        }
                        "away"
                    }),
                ),
            )
            .into_future(),
        );
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", site.local_addr().unwrap());
        tokio::spawn(
            axum::serve(
                site,
                Router::new()
                    .route(
                        "/away",
                        get(move || async move { Redirect::temporary(&away) }),
                    )
                    .route("/here", get(|| async { Redirect::temporary("/ok") }))
                    .route("/ok", get(|| async { "ok" })),
            )
            .into_future(),
        );
        let http = client().unwrap();
        let get = |path: &str| {
            http.get(format!("{base}{path}"))
                .header("X-CM-Authorization", "Bearer secret")
                .send()
        };
        assert_eq!(get("/here").await.unwrap().text().await.unwrap(), "ok");
        assert_eq!(get("/away").await.unwrap().status(), 307);
        assert_eq!(seen.load(Ordering::SeqCst), 0);
    }

    /// A port that refuses connections: one the OS just gave out and freed. A bound but
    /// never-listening socket would be safer from reuse, but macOS drops its SYNs (a timeout).
    fn closed_port() -> u16 {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    }

    #[tokio::test]
    async fn a_write_that_never_left_is_marked_so() {
        let port = closed_port();
        let http = client().unwrap();
        let err = send(&Limits::default(), "a", Retry::Write, || {
            http.post(format!("http://127.0.0.1:{port}/"))
        })
        .await
        .unwrap_err();
        assert!(err.never_sent());
    }

    #[test]
    fn rate_limits_and_firewalls_in_plain_words() {
        let reply = |status, ct: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(reqwest::header::CONTENT_TYPE, ct.parse().unwrap());
            Reply {
                status,
                headers,
                body: Vec::new(),
            }
        };
        assert!(
            explain_status(&reply(429, "text/plain"))
                .unwrap()
                .contains("limiting")
        );
        assert!(
            explain_status(&reply(403, "text/html"))
                .unwrap()
                .contains("firewall")
        );
        assert!(explain_status(&reply(200, "text/html")).is_none());
    }

    #[test]
    fn every_error_of_a_server_is_told_as_what_it_is_with_its_number() {
        let reply = |status, body: &str| Reply {
            status,
            headers: HeaderMap::new(),
            body: body.as_bytes().to_vec(),
        };
        for (status, body, says) in [
            (413, "", "a request this large (413)"),
            (500, "", "an error of its own (500)"),
            (501, "", "answered with an error (501)"),
            (
                502,
                "<h1>Bad Gateway</h1>",
                "no answer in time, or none it could use (502)",
            ),
            (503, "", "maintenance or overloaded (503)"),
            (
                503,
                "<h1>Briefly unavailable for scheduled maintenance.</h1>",
                "maintenance or overloaded (503)",
            ),
            (504, "", "no answer in time, or none it could use (504)"),
            (522, "", "answered with an error (522)"),
        ] {
            let r = reply(status, body);
            let said = explain_status(&r).unwrap();
            assert!(said.contains(says) && !said.contains("irewall"), "{said}");
            assert_eq!(why_not(&r), said);
        }
        // Only what a firewall wrote itself is one.
        for body in [
            "<script src=/cdn-cgi/challenge-platform/x.js>",
            "Generated by Wordfence",
            "Sucuri WebSite Firewall",
        ] {
            assert!(why_not(&reply(503, body)).contains("firewall or security check"));
        }
        assert_eq!(why_not(&reply(403, "")), FIREWALL);
        assert_eq!(
            why_not(&reply(410, "")),
            "The site refused the request (410)."
        );
        assert!(why_not(&reply(200, "hello")).contains("wasn't one WP Sites HQ could read"));
        // PHP's own words are worth more than the number, whatever that is.
        let fatal = "<br />\n<b>Fatal error</b>:  Allowed memory size of 9 bytes exhausted in <b>/srv/x.php</b> on line <b>3</b><br />\n";
        for status in [200, 500, 503] {
            assert_eq!(
                why_not(&reply(status, fatal)),
                format!(
                    "PHP on the site stopped with an error ({status}): Fatal error: Allowed memory size of 9 bytes exhausted in /srv/x.php on line 3."
                )
            );
        }
        let long = format!("PHP Fatal error: {} on line 3", "x".repeat(5000));
        assert!(why_not(&reply(500, &long)).len() < 400);
    }

    #[test]
    fn a_403_from_a_firewall_names_the_usual_causes_and_our_own_stay_as_they_are() {
        let reply = |ct: &str, body: &str| {
            let mut headers = HeaderMap::new();
            headers.insert(reqwest::header::CONTENT_TYPE, ct.parse().unwrap());
            Reply {
                status: 403,
                headers,
                body: body.as_bytes().to_vec(),
            }
        };
        for firewall in [
            reply("text/html", "<h1>Forbidden</h1>"),
            reply("text/plain", ""),
            reply("application/json", r#"{"blocked":true,"reason":"bad bot"}"#),
        ] {
            assert_eq!(explain_status(&firewall).as_deref(), Some(FIREWALL));
        }
        for ours in [
            reply(
                "application/json",
                r#"{"code":"rest_forbidden","message":"Sorry, you are not allowed to do that."}"#,
            ),
            reply(
                "application/json",
                r#"{"code":"cm_scope_denied","message":"This connection can't change plugins."}"#,
            ),
            reply("application/json", r#"{"error":"access_denied"}"#),
        ] {
            assert!(!blocked(&ours));
            assert_eq!(explain_status(&ours), None);
        }
    }

    #[test]
    fn a_folder_password_belongs_to_its_site_and_below() {
        let f = Folders::default();
        f.set("http://a.test/staging", "u", "p");
        let at = |u: &str| f.header(&reqwest::Url::parse(u).unwrap()).is_some();
        assert!(at("https://a.test/staging"));
        assert!(at("https://A.test/staging/wp-json/x?y=1"));
        assert!(!at("https://a.test/stagingx"));
        assert!(!at("https://a.test/"));
        assert!(!at("https://a.test:8080/staging"));
        assert!(!at("https://b.test/staging"));
        assert_eq!(f.username("https://a.test/staging").as_deref(), Some("u"));
        f.remove("https://a.test/staging");
        assert!(!at("https://a.test/staging"));
    }

    /// A site behind a folder password that echoes both headers, and can send a
    /// request on to another host, which records any Authorization it gets.
    #[tokio::test]
    async fn the_folder_password_goes_in_authorization_and_never_to_another_host() {
        use axum::{Router, http::HeaderMap, response::Redirect, routing::get};
        use std::future::IntoFuture;
        let other = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let away = format!("http://localhost:{}/", other.local_addr().unwrap().port());
        let leaked = Arc::new(Mutex::new(Vec::<String>::new()));
        let l = leaked.clone();
        tokio::spawn(
            axum::serve(
                other,
                Router::new().route(
                    "/",
                    get(move |h: HeaderMap| async move {
                        for name in ["authorization", "x-cm-authorization"] {
                            if let Some(v) = h.get(name) {
                                l.lock().unwrap().push(v.to_str().unwrap().to_string());
                            }
                        }
                        "away"
                    }),
                ),
            )
            .into_future(),
        );
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", site.local_addr().unwrap());
        let echo = |h: HeaderMap| async move {
            let get = |n| h.get(n).map_or("-", |v| v.to_str().unwrap()).to_string();
            format!("{} | {}", get("authorization"), get("x-cm-authorization"))
        };
        tokio::spawn(
            axum::serve(
                site,
                Router::new().route("/echo", get(echo)).route(
                    "/away",
                    get(move || async move { Redirect::temporary(&away) }),
                ),
            )
            .into_future(),
        );
        let limits = Limits::default();
        limits.folders.set(&base, "staging", "let me in");
        let folder = "Basic c3RhZ2luZzpsZXQgbWUgaW4=";
        let http = client().unwrap();
        let said = |rb| async { limits.execute(rb).await.unwrap().text().await.unwrap() };

        let url = format!("{base}/echo");
        assert_eq!(said(http.get(&url)).await, format!("{folder} | Anonymous"));
        assert_eq!(
            said(http.get(&url).bearer_auth("tok")).await,
            format!("{folder} | Bearer tok")
        );
        assert_eq!(
            said(http.get(&url).basic_auth("admin", Some("app pw"))).await,
            format!("{folder} | Basic YWRtaW46YXBwIHB3")
        );
        // Without a folder password nothing moves.
        limits.folders.remove(&base);
        assert_eq!(
            said(http.get(&url).bearer_auth("tok")).await,
            "Bearer tok | -"
        );
        limits.folders.set(&base, "staging", "let me in");

        // The visitor client follows a redirect to another host; the site client doesn't.
        let away = format!("{base}/away");
        assert_eq!(said(probe().unwrap().get(&away)).await, "away");
        let r = limits
            .execute(http.get(&away).bearer_auth("tok"))
            .await
            .unwrap();
        assert_eq!(r.status(), 307);
        // The no-credential marker may follow a redirect; it isn't a secret.
        assert!(
            leaked.lock().unwrap().iter().all(|v| v == NO_CREDENTIAL),
            "{:?}",
            leaked.lock().unwrap()
        );
    }

    #[tokio::test]
    async fn a_folder_prompt_is_told_apart_from_wordpress() {
        use axum::{Router, http::StatusCode, routing::get};
        use std::future::IntoFuture;
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", site.local_addr().unwrap());
        let prompt = [("www-authenticate", "Basic realm=\"Staging\"")];
        tokio::spawn(
            axum::serve(
                site,
                Router::new()
                    .route("/page", get(move || async move { (StatusCode::UNAUTHORIZED, prompt, "<h1>401</h1>") }))
                    .route("/empty", get(move || async move { (StatusCode::UNAUTHORIZED, prompt) }))
                    .route("/wp", get(move || async move {
                        (StatusCode::UNAUTHORIZED, prompt, r#"{"code":"rest_not_logged_in"}"#)
                    })),
            )
            .into_future(),
        );
        let (limits, http) = (Limits::default(), client().unwrap());
        let get = |path: &str| {
            let url = format!("{base}{path}");
            let (l, h) = (&limits, &http);
            async move { send(l, "a", Retry::ReadOnly, || h.get(&url)).await }
        };
        let err = get("/page").await.unwrap_err();
        assert_eq!(err.message, FOLDER_NEEDED);
        assert!(err.never_sent());
        assert_eq!(get("/empty").await.unwrap_err().message, FOLDER_NEEDED);
        assert_eq!(get("/wp").await.unwrap().status, 401);
        limits.folders.set(&base, "staging", "wrong");
        assert_eq!(get("/page").await.unwrap_err().message, FOLDER_WRONG);
    }

    /// A plugin older than 1.0.6 behind a folder password: WordPress tries the folder
    /// password as an application password, or ignores the app's own in X-CM-Authorization.
    #[tokio::test]
    async fn an_old_plugin_behind_a_folder_password_is_named() {
        use axum::{Router, http::HeaderMap, http::StatusCode, routing::get};
        use std::future::IntoFuture;
        let site = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", site.local_addr().unwrap());
        let refuse = |code: &'static str| {
            move |h: HeaderMap| async move {
                let x = h
                    .get("x-cm-authorization")
                    .map_or("-", |v| v.to_str().unwrap())
                    .to_string();
                (
                    StatusCode::UNAUTHORIZED,
                    format!(r#"{{"code":"{code}","x":"{x}"}}"#),
                )
            }
        };
        tokio::spawn(
            axum::serve(
                site,
                Router::new()
                    .route("/user", get(refuse("invalid_username")))
                    .route("/out", get(refuse("rest_not_logged_in"))),
            )
            .into_future(),
        );
        let (limits, http) = (Limits::default(), client().unwrap());
        limits.folders.set(&base, "staging", "let me in");
        let get = |path: &str, auth: Option<&'static str>| {
            let url = format!("{base}{path}");
            let (l, h) = (&limits, &http);
            async move {
                send(l, "a", Retry::ReadOnly, || {
                    let rb = h.get(&url);
                    match auth {
                        Some(a) => rb.header(AUTHORIZATION, a),
                        None => rb,
                    }
                })
                .await
            }
        };
        let old = |r: Result<Reply, NetError>| r.unwrap_err().message == FOLDER_OLD_PLUGIN;
        // No credential of ours (X-CM-Authorization: Anonymous), yet an application password was tried.
        assert!(old(get("/user", None).await));
        // Our application password was ignored.
        assert!(old(get("/out", Some("Basic YTpi")).await));
        // A wrong application password, or a signed-out route, is WordPress's own answer.
        let r = get("/user", Some("Basic YTpi")).await.unwrap();
        assert_eq!(
            (
                r.status,
                r.json::<serde_json::Value>().unwrap()["x"].clone()
            ),
            (401, "Basic YTpi".into())
        );
        assert_eq!(get("/out", None).await.unwrap().status, 401);
        assert_eq!(get("/out", Some("Bearer t")).await.unwrap().status, 401);
        // Without a folder password nothing is reworded.
        limits.folders.remove(&base);
        assert!(get("/out", Some("Basic YTpi")).await.is_ok());
    }

    #[tokio::test]
    async fn closed_port_says_could_not_reach() {
        let port = closed_port();
        let err = get_status(&client().unwrap(), &format!("http://127.0.0.1:{port}/"))
            .await
            .unwrap_err();
        assert!(err.message.starts_with("Couldn't reach this site"), "{err}");
    }
}
