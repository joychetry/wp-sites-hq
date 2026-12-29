// SPDX-License-Identifier: GPL-3.0-or-later
//! A fake WordPress site for tests: Classic Monks' OAuth server as the plugin
//! runs it (rotating refresh tokens, reuse revokes the grant), its MCP endpoint,
//! the home page and feed, and the core REST routes Basic mode uses.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::{Form, Query, Request, State as Ax};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, delete, get, post};
use axum::{Json, Router};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde_json::json;
use sha2::{Digest, Sha256};

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    #[default]
    Normal,
    ServerError,
    Hang,
}

type OnShop = Box<dyn FnOnce(&mut State) + Send>;

pub struct State {
    pub base: String,
    /// The connector's backup tools, and what they read.
    pub backup: Option<crate::backup::fake::Site>,
    /// The answer to this tool, restore step or "home" waits until the test lets it go.
    holds: Vec<(&'static str, tokio::sync::watch::Receiver<bool>)>,
    /// So many answers waited.
    pub held: usize,
    /// The restore file is at a request, so it does no other, and how often it said so.
    at_work: bool,
    pub said_busy: usize,
    pub refreshes: usize,
    pub revoked: usize,
    pub refresh: Refresh,
    pub mcp_off: bool,
    /// Another plugin (Novamira) answers the generic well-known addresses.
    pub novamira: bool,
    /// The connector that steps around it: WWW-Authenticate on 401, its documents at
    /// resource-specific addresses, and an issuer with a path.
    pub new_connector: bool,
    /// The old connector also answers the resource-specific document, by prefix.
    pub prefix_answers: bool,
    /// The host answers /.well-known/ with its own 404 page and any other dot-folder with
    /// a 403, before WordPress runs (LiteSpeed, nginx dot-path deny).
    pub host_blocks_dots: bool,
    /// The connector serves its discovery documents as REST routes too.
    pub rest_discovery: bool,
    /// Plain permalinks: REST only answers on `?rest_route=`, `/wp-json/` is a 404 page.
    pub plain_permalinks: bool,
    /// Where the sign-in server says its token endpoint is, if not its own.
    pub token_endpoint: Option<String>,
    /// What `get-hq-status` and core REST report.
    pub wp_version: String,
    /// What the feed's generator says; `None` hides it, as many sites do.
    pub feed_version: Option<String>,
    /// Released Classic Monks: no `get-hq-status`.
    pub no_hq: bool,
    /// Namespaces installed plugins add to the REST index (`classic-monks/v1`, `wp-sites-hq/v1`).
    pub namespaces: Vec<&'static str>,
    /// The REST index is behind a login wall (an HTML page).
    pub index_blocked: bool,
    /// The REST index lists the MCP route although discovery can't reach it (a security plugin in the way).
    pub mcp_listed: bool,
    pub operator: bool,
    /// The host drops the Authorization header.
    pub strip_authorization: bool,
    /// The hosting's folder password (user, password): every address asks for it
    /// in Authorization, and the connector then reads the app's own credential
    /// from X-CM-Authorization only.
    pub folder_password: Option<(String, String)>,
    /// Requests the folder password turned away.
    pub folder_refused: usize,
    /// A security plugin that checks the user early: behind the folder password, a
    /// REST request without X-CM-Authorization has the folder password tried as an
    /// application password, and fails with 401 invalid_username.
    pub early_user_check: bool,
    /// A firewall plugin (BBQ Firewall) answers every request with its own 403 page.
    pub firewall: bool,
    /// The firewall answers only addresses that contain one of these with its 403 page.
    pub firewall_on: Vec<&'static str>,
    /// The host refuses every POST with a 403 page.
    pub no_posts: bool,
    /// The home page sends visitors here.
    pub home_location: Option<String>,
    /// The home page doesn't name its REST root, and isn't WordPress at all when the index is gone too.
    pub no_link: bool,
    /// The REST index says which ways to sign in it takes: application passwords or not.
    pub app_passwords: Option<bool>,
    /// The site's title, as the REST index gives it.
    pub title: String,
    /// Every request, in order: method, address, and whether it carried a credential.
    pub requests: Vec<(String, String, bool)>,
    /// The MCP endpoint answers this to everyone, with this body.
    pub mcp_says: Option<(u16, String)>,
    pub home_status: u16,
    /// PHP prints a fatal error on every page and still answers 200 (display_errors on).
    pub php_fatal: bool,
    pub app_password: String,
    pub mcp_calls: usize,
    /// Bearer tokens the MCP endpoint saw in Authorization and X-CM-Authorization.
    pub seen_x_cm: usize,
    /// Plugins as `get-site-snapshot` lists them; Basic mode's REST shows the same ones.
    pub plugins: Vec<serde_json::Value>,
    pub needs_credentials: bool,
    /// This tool fails, as an update that couldn't be installed.
    pub fail_tool: Option<String>,
    /// Classic Monks before M10: no safe update tools.
    pub no_safe_tools: bool,
    /// The next safe update fails to load, and the site puts the old version back.
    pub update_fatals: bool,
    /// The next update breaks the home page in a way only a visitor sees.
    pub update_breaks_home: bool,
    /// The next update writes this to the error log.
    pub log_on_update: Option<String>,
    /// Pages besides the home page: status (0 drops the connection) and PHP error.
    pub pages: HashMap<String, (u16, String)>,
    /// Runs once, when a visitor loads /shop/: something that happens while the pages are checked.
    pub on_shop: Option<OnShop>,
    /// The next update does this to a page: path, status, PHP error.
    pub update_breaks: Option<(&'static str, u16, &'static str)>,
    /// Putting the earlier version back leaves the page broken.
    pub put_back_is_no_help: bool,
    /// Only the WordPress update does it.
    pub core_breaks_only: bool,
    /// The site puts a plugin back itself (`update_fatals`), and this breaks all the same.
    pub breaks_when_rolled_back: Option<(&'static str, u16, &'static str)>,
    /// The tool that fails breaks this on its way.
    pub fail_breaks: Option<(&'static str, u16, &'static str)>,
    /// So many page loads after the next update are dropped.
    pub hang_ups_after_update: u32,
    hang_ups: u32,
    /// How the broken page was before.
    before_break: Option<(String, u16, String)>,
    /// The host blocks the site's calls to itself.
    pub loopback_blocked: bool,
    /// Every page answers this to anyone but the site itself.
    pub refuses_visitors: Option<u16>,
    /// After this tool runs, the site stops answering MCP.
    pub mcp_gone_after: Option<String>,
    /// This tool does its work, and its answer never arrives.
    pub lose_answer: Option<String>,
    /// This tool does its work, and its answer is empty: something ended PHP on the way.
    pub empty_answer: Option<String>,
    /// Tools this connector doesn't have.
    pub no_tools: Vec<&'static str>,
    pub themes: Vec<serde_json::Value>,
    pub core_update: Option<String>,
    /// Core files that differ from WordPress.org's.
    pub modified_core: Vec<String>,
    /// The site's error log, a line each.
    pub error_log: Vec<String>,
    /// Every tool called, with its arguments.
    pub calls: Vec<(String, serde_json::Value)>,
    /// Posts, pages and books as WordPress stores them (`content` is the raw body).
    pub posts: Vec<serde_json::Value>,
    /// `{ id, taxonomy, name }`.
    pub terms: Vec<serde_json::Value>,
    pub media: Vec<serde_json::Value>,
    /// install-zip uploads under way, by upload id.
    pub uploads: HashMap<String, Vec<u8>>,
    pub zip_kinds: Vec<String>,
    /// The file name an upload-media or replace-media upload started with.
    upload_name: String,
    /// Classic Monks before M8: no install-zip.
    pub no_zip_tool: bool,
    /// `overwrite` as the upload's first chunk sent it.
    zip_overwrite: bool,
    /// No WooCommerce: no store tools.
    pub no_woo: bool,
    /// AgentedSEO is on the site, its abilities listed through Classic Monks.
    pub agentedseo: bool,
    /// WooCommerce products as `list-products` gives them.
    pub products: Vec<serde_json::Value>,
    /// `{ id, post_id, date, title, content }`, oldest first.
    pub revisions: Vec<serde_json::Value>,
    next_id: i64,
    saves: u32,
    /// Saving rewrites block comments, as a filter on a site might.
    pub mangle_blocks: bool,
    /// Classic Monks from before M6: no content tools.
    pub no_content_tools: bool,
    /// `{ id, username, email, name, role }`.
    pub users: Vec<serde_json::Value>,
    /// `{ id, post_id, post_title, author, email, content, date, status, parent }`;
    /// status as core REST says it: hold, approved, spam, trash.
    pub comments: Vec<serde_json::Value>,
    /// Classic Monks' on/off features and the ones WP Sites HQ can't change.
    pub features: serde_json::Map<String, serde_json::Value>,
    pub locked: Vec<String>,
    pub settings: serde_json::Map<String, serde_json::Value>,
    /// Activity log rows, newest first, each with what undoing it puts back.
    pub activity: Vec<serde_json::Value>,
    /// The ACF group every entry shows: a required text, an email and a group.
    pub acf: serde_json::Value,
    pub approvals: Vec<serde_json::Value>,
    /// Users a password reset email went to.
    pub resets: Vec<i64>,
    /// Classic Monks Pro's own tools (site_tools.rs) and what they work on.
    pub pro: bool,
    pub links: Vec<serde_json::Value>,
    /// The email log, newest first, and the numbers of those sent again.
    pub emails: Vec<serde_json::Value>,
    pub mails: Vec<i64>,
    pub tasks: Vec<Task>,
    /// Tasks that ran: hook and arguments as they came.
    pub ran: Vec<(String, String)>,
    pub snippets: Vec<serde_json::Value>,
    /// These tools say their part of Pro is turned off.
    pub module_off: Vec<&'static str>,
    /// The task tools don't find a task by the arguments they told.
    pub task_gone: bool,
    /// This tool fails and says this, on the site's own log too.
    pub fail_with: Option<(&'static str, String)>,
    /// The site's clock, when it isn't this computer's.
    pub site_time: Option<i64>,
    /// Classic Monks as released (2.5.0): user, comment and feature tools only.
    pub released: bool,
    /// `get-hq-status`'s plugin running the connector (name, version) and the
    /// connector's version and copies; the connector library's shape.
    pub hq_plugin: serde_json::Value,
    pub hq_connector: serde_json::Value,
    /// The login link create-login-link hands out.
    pub login_link: Option<String>,
    /// Code -> (PKCE challenge, client).
    codes: HashMap<String, (String, String)>,
    clients: u32,
    /// Grant (token family) -> the client it was given to.
    families: HashMap<u32, String>,
    /// Refresh token -> (spent, family).
    refresh_tokens: HashMap<String, (bool, u32)>,
    /// Access token -> family.
    pub access_tokens: HashMap<String, u32>,
    /// Client id -> the name it registered with.
    client_names: HashMap<String, String>,
    /// The human ticks "operator" on the consent page for AI agents' grant too.
    pub agent_operator: bool,
    /// Tools the site knows but doesn't offer to the agents' grant.
    pub no_agent_tools: Vec<&'static str>,
    /// Tools that ran with the agents' grant.
    pub agent_calls: Vec<String>,
    /// Changes by AI agents' grant waiting for approval: (op id, tool, arguments).
    pub pending: Vec<(i64, String, serde_json::Value)>,
    /// Approved on the site, not run yet.
    approved: Vec<(String, serde_json::Value)>,
}

/// A scheduled task, its arguments in the site's own words.
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub hook: String,
    pub at: i64,
    pub args: String,
    pub schedule: String,
}

impl Default for State {
    fn default() -> Self {
        Self {
            base: String::new(),
            backup: None,
            holds: vec![],
            held: 0,
            at_work: false,
            said_busy: 0,
            refreshes: 0,
            revoked: 0,
            refresh: Refresh::Normal,
            mcp_off: false,
            novamira: false,
            new_connector: false,
            prefix_answers: false,
            host_blocks_dots: false,
            rest_discovery: false,
            plain_permalinks: false,
            token_endpoint: None,
            wp_version: "7.1.3".into(),
            feed_version: Some("7.1.3".into()),
            no_hq: false,
            namespaces: Vec::new(),
            index_blocked: false,
            mcp_listed: false,
            operator: true,
            strip_authorization: false,
            folder_password: None,
            folder_refused: 0,
            early_user_check: false,
            firewall: false,
            firewall_on: Vec::new(),
            no_posts: false,
            home_location: None,
            no_link: false,
            app_passwords: None,
            title: "Test Site".into(),
            requests: Vec::new(),
            mcp_says: None,
            home_status: 200,
            php_fatal: false,
            app_password: "abcd efgh ijkl mnop qrst uvwx".into(),
            mcp_calls: 0,
            seen_x_cm: 0,
            plugins: vec![json!({
                "plugin": "woocommerce/woocommerce.php", "name": "WooCommerce", "version": "10.2.0",
                "active": true, "auto_update": false, "update": "10.3.0",
            })],
            needs_credentials: false,
            fail_tool: None,
            no_safe_tools: false,
            update_fatals: false,
            update_breaks_home: false,
            log_on_update: None,
            pages: HashMap::new(),
            on_shop: None,
            update_breaks: None,
            put_back_is_no_help: false,
            core_breaks_only: false,
            breaks_when_rolled_back: None,
            fail_breaks: None,
            hang_ups_after_update: 0,
            hang_ups: 0,
            before_break: None,
            loopback_blocked: false,
            refuses_visitors: None,
            mcp_gone_after: None,
            lose_answer: None,
            empty_answer: None,
            no_tools: Vec::new(),
            themes: vec![json!({
                "stylesheet": "twentytwentyfive", "name": "Twenty Twenty-Five", "version": "1.2",
                "active": true, "auto_update": false, "update": null, "kept_version": null,
            })],
            core_update: None,
            modified_core: Vec::new(),
            error_log: Vec::new(),
            calls: Vec::new(),
            posts: Vec::new(),
            terms: vec![json!({ "id": 1, "taxonomy": "category", "name": "Uncategorized" })],
            media: Vec::new(),
            revisions: Vec::new(),
            uploads: HashMap::new(),
            zip_kinds: Vec::new(),
            upload_name: String::new(),
            no_zip_tool: false,
            zip_overwrite: false,
            no_woo: false,
            agentedseo: false,
            products: vec![
                json!({ "id": 61, "name": "Sourdough", "type": "simple", "status": "publish", "sku": "SD-1", "price": "4.50", "regular_price": "4.50", "sale_price": "", "stock_status": "instock", "manage_stock": true, "stock_quantity": 9, "permalink": "https://shop.test/sourdough" }),
                json!({ "id": 62, "name": "Rye", "type": "simple", "status": "publish", "sku": "", "price": "3.00", "regular_price": "3.50", "sale_price": "3.00", "stock_status": "instock", "manage_stock": true, "stock_quantity": 1, "permalink": "https://shop.test/rye" }),
            ],
            next_id: 100,
            saves: 0,
            mangle_blocks: false,
            no_content_tools: false,
            users: vec![
                json!({ "id": 1, "username": "admin", "email": "admin@example.com", "name": "Admin", "role": "administrator" }),
                json!({ "id": 2, "username": "sam", "email": "sam@example.com", "name": "Sam Shop", "role": "shop_manager" }),
            ],
            comments: vec![
                json!({ "id": 7, "post_id": 5, "post_title": "Hello world", "author": "Ana", "email": "ana@example.com", "content": "Lovely <b>bread</b>.", "date": "2026-10-28 09:00:00", "status": "hold", "parent": 0 }),
                json!({ "id": 8, "post_id": 5, "post_title": "Hello world", "author": "Bo", "email": "bo@example.com", "content": "First!", "date": "2026-10-27 09:00:00", "status": "approved", "parent": 0 }),
            ],
            features: [
                ("enable_svg_support", false),
                ("enable_maintenance_mode", false),
                ("enable_unplaced_thing", true),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), json!(v)))
            .collect(),
            locked: vec!["enable_maintenance_mode".into()],
            settings: [
                ("auto_resize_quality", json!(82)),
                ("limit_post_revisions", json!("default")),
            ]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
            activity: Vec::new(),
            acf: json!([{ "key": "group_t", "title": "Details", "fields": [
                { "key": "field_tag", "name": "tagline", "label": "Tagline", "type": "text", "required": true, "editable": true, "settings": {}, "value": "Fresh daily" },
                { "key": "field_mail", "name": "contact", "label": "Contact", "type": "email", "required": false, "editable": true, "settings": {}, "value": "" },
                { "key": "field_flex", "name": "rows", "label": "Rows", "type": "flexible_content", "required": false, "editable": false, "settings": {}, "value": null },
            ] }]),
            approvals: vec![
                json!({ "op_id": 31, "tool": "delete-post", "client_label": "Claude [agent]", "user": "admin", "created_at": "2026-10-28 09:10:00", "expires_in": 600, "approve_url": "/wp-admin/admin.php?page=cm-ai-approve&op=31", "input": { "post_id": 12 }, "preview": { "id": 12, "title": "Hello world" } }),
            ],
            resets: Vec::new(),
            pro: false,
            links: vec![],
            emails: vec![],
            mails: vec![],
            tasks: vec![],
            ran: vec![],
            snippets: vec![],
            module_off: vec![],
            task_gone: false,
            fail_with: None,
            site_time: None,
            released: false,
            hq_plugin: json!({ "name": "Classic Monks Pro", "version": "2.6.0-dev" }),
            hq_connector: json!({ "version": "1.1.0", "hosts": [
                { "name": "Classic Monks Pro", "version": "2.6.0-dev", "connector": "1.1.0" },
                { "name": "WP Sites HQ", "version": "1.0.0", "connector": "1.1.0" },
            ] }),
            login_link: None,
            codes: HashMap::new(),
            clients: 0,
            families: HashMap::new(),
            refresh_tokens: HashMap::new(),
            access_tokens: HashMap::new(),
            client_names: HashMap::new(),
            agent_operator: false,
            no_agent_tools: Vec::new(),
            agent_calls: Vec::new(),
            pending: Vec::new(),
            approved: Vec::new(),
        }
    }
}

type Shared = Arc<Mutex<State>>;

pub struct TestSite {
    pub url: String,
    state: Shared,
}

impl TestSite {
    /// Answers to `what` wait from now on, until this says true or goes away.
    pub fn hold(&self, what: &'static str) -> tokio::sync::watch::Sender<bool> {
        let (go, gate) = tokio::sync::watch::channel(false);
        let mut s = self.state();
        s.holds = vec![(what, gate)];
        s.held = 0;
        go
    }

    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let state: Shared = Arc::new(Mutex::new(State {
            base: url.clone(),
            ..Default::default()
        }));
        let oauth = "/wp-json/classic-monks/v1/oauth";
        let app = Router::new()
            .route(
                "/.well-known/oauth-protected-resource",
                get(protected_resource),
            )
            .route(
                "/.well-known/oauth-authorization-server",
                get(server_metadata),
            )
            .route(
                "/.well-known/oauth-protected-resource/wp-json/classic-monks/v1/mcp",
                get(cm_protected_resource),
            )
            .route(
                "/.well-known/oauth-authorization-server/classic-monks/v1",
                get(cm_server_metadata),
            )
            .route(
                &format!("{oauth}/protected-resource"),
                get(rest_protected_resource),
            )
            .route(
                &format!("{oauth}/server-metadata"),
                get(rest_server_metadata),
            )
            .route(&format!("{oauth}/register"), post(register))
            .route(&format!("{oauth}/authorize"), get(authorize))
            .route(&format!("{oauth}/token"), post(token))
            .route(&format!("{oauth}/revoke"), post(revoke))
            // Plain-permalink REST: no route here, as WordPress says for an unknown rest_route.
            .route("/", get(home).post(|| async { StatusCode::NOT_FOUND }))
            .route("/wp-json/classic-monks/v1/mcp", post(mcp))
            .route("/wp-json/", get(rest_index))
            .route("/wp-json/wp/v2/users/me", get(users_me))
            .route(
                "/wp-json/wp-abilities/v1/abilities/core/get-environment-info/run",
                get(environment),
            )
            .route(
                "/wp-json/wp/v2/plugins",
                get(rest_plugins).post(rest_install),
            )
            .route(
                "/wp-json/wp/v2/plugins/{*plugin}",
                post(rest_set_status).merge(delete(rest_delete)),
            )
            .route("/wp-json/wp/v2/themes", get(rest_themes))
            .route("/wp-json/wp/v2/{base}", any(rest_content))
            .route("/wp-json/wp/v2/{base}/{id}", any(rest_content))
            .route("/img.png", get(image))
            .route(
                "/huge.png",
                get(|| async {
                    (
                        [(header::CONTENT_TYPE, "image/png")],
                        vec![0u8; 26 * 1024 * 1024],
                    )
                }),
            )
            .route(
                "/page.html",
                get(|| async { ([(header::CONTENT_TYPE, "text/html")], "<p>hi") }),
            )
            .route("/{name}", post(restore_file).fallback(page))
            .fallback(page)
            .with_state(state.clone());
        // Outside the router, so a rewritten `?rest_route=` is routed afresh.
        let app = Router::new()
            .fallback_service(app)
            .layer(middleware::from_fn_with_state(state.clone(), host));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { url, state }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }
}

impl State {
    /// The sign-in server's name: the new connector gives it a path.
    pub fn issuer(&self) -> String {
        if self.new_connector {
            format!("{}/classic-monks/v1", self.base)
        } else {
            self.base.clone()
        }
    }

    /// A sign-in given out before this site was started, as an older app has it.
    pub fn gave(&mut self, access: Option<&str>, refresh: &str, client_name: &str) {
        let family = self.families.len() as u32 + 1;
        let client = format!("cmc_test_{family}");
        self.client_names
            .insert(client.clone(), client_name.to_string());
        self.families.insert(family, client);
        self.refresh_tokens
            .insert(refresh.to_string(), (false, family));
        if let Some(access) = access {
            self.access_tokens.insert(access.to_string(), family);
        }
    }

    /// Grants that still have a live refresh token.
    pub fn live_grants(&self) -> usize {
        let mut live: Vec<u32> = self
            .refresh_tokens
            .values()
            .filter(|(spent, _)| !spent)
            .map(|(_, f)| *f)
            .collect();
        live.sort_unstable();
        live.dedup();
        live.len()
    }

    /// A person approves every waiting change on the site's approve page.
    pub fn approve_all(&mut self) {
        let pending = std::mem::take(&mut self.pending);
        self.approved
            .extend(pending.into_iter().map(|(_, tool, args)| (tool, args)));
    }

    /// Grant families given to AI agents' client that still work.
    pub fn agent_grants(&self) -> usize {
        let mut live: Vec<u32> = self
            .access_tokens
            .values()
            .copied()
            .filter(|f| self.is_agent(*f))
            .collect();
        live.sort_unstable();
        live.dedup();
        live.len()
    }

    /// The owner removes AI agents' connection on the site.
    pub fn end_agent_grants(&mut self) {
        let agents: Vec<u32> = self
            .families
            .keys()
            .copied()
            .filter(|f| self.is_agent(*f))
            .collect();
        for f in agents {
            self.revoke_family(f);
        }
    }

    fn is_agent(&self, family: u32) -> bool {
        self.families
            .get(&family)
            .and_then(|c| self.client_names.get(c))
            .is_some_and(|n| n == crate::oauth::AGENT_CLIENT_NAME)
    }

    /// What a page answers, and the PHP error behind it.
    fn page(&self, path: &str) -> (u16, String) {
        if path != "/" {
            return self
                .pages
                .get(path)
                .cloned()
                .unwrap_or((404, String::new()));
        }
        let fatal = if self.home_status >= 500 {
            "PHP Fatal error: Uncaught Error in ABSPATH/wp-content/plugins/x/x.php on line 3"
        } else {
            ""
        };
        (self.home_status, fatal.into())
    }

    fn set_page(&mut self, path: &str, status: u16, fatal: &str) {
        if path == "/" {
            self.home_status = status;
        } else {
            self.pages.insert(path.into(), (status, fatal.into()));
        }
    }

    fn break_page(&mut self) {
        self.hang_ups = std::mem::take(&mut self.hang_ups_after_update);
        if self.core_breaks_only {
            return;
        }
        if let Some((path, status, fatal)) = self.update_breaks.take() {
            let (was, why) = self.page(path);
            self.before_break = Some((path.into(), was, why));
            self.set_page(path, status, fatal);
        }
    }

    fn mend_page(&mut self) {
        if !self.put_back_is_no_help
            && let Some((path, status, fatal)) = self.before_break.take()
        {
            self.set_page(&path, status, &fatal);
        }
    }

    fn revoke_family(&mut self, family: u32) {
        self.refresh_tokens.retain(|_, (_, f)| *f != family);
        self.access_tokens.retain(|_, f| *f != family);
    }
}

fn mcp_url(base: &str) -> String {
    format!("{base}/wp-json/classic-monks/v1/mcp")
}

fn oauth_error(status: StatusCode, error: &str, description: &str) -> Response {
    (
        status,
        Json(json!({ "error": error, "error_description": description })),
    )
        .into_response()
}

/// What mc-a served on every address once (a stale Studio auto_prepend_file), with status 200.
const PHP_FATAL: &str = "<br />\n<b>Fatal error</b>:  Failed opening required '/tmp/prepend.php' (include_path='.:') in <b>Unknown</b> on line <b>0</b><br />\n";

/// What the web server does before WordPress sees the request.
async fn host(Ax(s): Ax<Shared>, mut req: Request, next: Next) -> Response {
    let (blocks, plain) = {
        let mut s = s.lock().unwrap();
        let own = ["authorization", "x-cm-authorization"].iter().any(|h| {
            let v = req.headers().get(*h).and_then(|v| v.to_str().ok());
            v.is_some_and(|v| v != "Anonymous")
        });
        s.requests
            .push((req.method().to_string(), req.uri().to_string(), own));
        if let Some((user, pass)) = s.folder_password.clone() {
            let want = format!(
                "Basic {}",
                base64::engine::general_purpose::STANDARD.encode(format!("{user}:{pass}"))
            );
            let h = req.headers_mut();
            if h.get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()) != Some(&want) {
                s.folder_refused += 1;
                return (
                    StatusCode::UNAUTHORIZED,
                    [
                        (header::WWW_AUTHENTICATE, "Basic realm=\"Staging\""),
                        (header::CONTENT_TYPE, "text/html"),
                    ],
                    "<h1>401 Authorization Required</h1>",
                )
                    .into_response();
            }
            h.remove(header::AUTHORIZATION);
            let rest = req.uri().path().starts_with("/wp-json/")
                || req.uri().query().is_some_and(|q| q.contains("rest_route="));
            let h = req.headers_mut();
            if s.early_user_check && rest && !h.contains_key("x-cm-authorization") {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "code": "invalid_username", "message": "Unknown username. Check again or try your email address.", "data": { "status": 401 } })),
                )
                    .into_response();
            }
            // The connector (MCP, or a plugin namespace for Basic mode) hands WordPress
            // the credential from X-CM-Authorization; WordPress alone never reads it.
            let plugin = s
                .namespaces
                .iter()
                .any(|n| *n == "wp-sites-hq/v1" || *n == "classic-monks/v1");
            if let Some(own) = h.remove("x-cm-authorization")
                && own
                    .to_str()
                    .is_ok_and(|v| v.starts_with("Bearer ") || (plugin && v.starts_with("Basic ")))
            {
                h.insert(header::AUTHORIZATION, own);
            }
        }
        let at = req.uri().to_string();
        if s.firewall
            || s.firewall_on.iter().any(|part| at.contains(part))
            || (s.no_posts && req.method() == "POST")
        {
            return (
                StatusCode::FORBIDDEN,
                [(header::CONTENT_TYPE, "text/html")],
                "<h1>403 Forbidden</h1>",
            )
                .into_response();
        }
        (s.host_blocks_dots, s.plain_permalinks)
    };
    let page = |status| {
        (
            status,
            [(header::CONTENT_TYPE, "text/html")],
            "<h1>Oops</h1>",
        )
            .into_response()
    };
    let path = req.uri().path();
    if blocks && path.starts_with("/.well-known/") {
        return page(StatusCode::NOT_FOUND);
    }
    if blocks && path.split('/').any(|seg| seg.starts_with('.')) {
        return page(StatusCode::FORBIDDEN);
    }
    if plain && path.starts_with("/wp-json/") {
        return page(StatusCode::NOT_FOUND);
    }
    let route = reqwest::Url::parse(&format!("http://h{}", req.uri()))
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "rest_route")
                .map(|(_, v)| v.into_owned())
        });
    if let Some(route) = route.filter(|_| plain) {
        *req.uri_mut() = format!("/wp-json{route}").parse().unwrap();
    }
    next.run(req).await
}

async fn rest_protected_resource(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if !s.rest_discovery {
        return no_route();
    }
    our_protected_resource(&s)
}

async fn rest_server_metadata(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if !s.rest_discovery {
        return no_route();
    }
    our_server_metadata(&s)
}

/// WordPress's answer for a REST route nobody registered.
fn no_route() -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({ "code": "rest_no_route" })),
    )
        .into_response()
}

async fn protected_resource(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if s.novamira {
        return Json(json!({
            "resource": format!("{}/wp-json/novamira/v1/mcp", s.base),
            "authorization_servers": [s.base],
        }))
        .into_response();
    }
    our_protected_resource(&s)
}

async fn cm_protected_resource(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if !s.new_connector && !s.prefix_answers {
        return StatusCode::NOT_FOUND.into_response();
    }
    our_protected_resource(&s)
}

fn our_protected_resource(s: &State) -> Response {
    if s.php_fatal {
        return PHP_FATAL.into_response();
    }
    if s.mcp_off {
        return (
            StatusCode::NOT_FOUND,
            [(header::CONTENT_TYPE, "text/html")],
            "<p>Not found",
        )
            .into_response();
    }
    Json(json!({
        "resource": mcp_url(&s.base),
        "authorization_servers": [s.issuer()],
        "resource_name": "Test Site",
    }))
    .into_response()
}

async fn server_metadata(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if s.novamira {
        return Json(json!({
            "issuer": s.base,
            "authorization_endpoint":
                format!("{}/wp-admin/admin.php?page=novamira-oauth-authorize", s.base),
            "token_endpoint": format!("{}/wp-json/novamira/v1/oauth/token", s.base),
            "code_challenge_methods_supported": ["S256"],
        }))
        .into_response();
    }
    our_server_metadata(&s)
}

async fn cm_server_metadata(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if !s.new_connector {
        return StatusCode::NOT_FOUND.into_response();
    }
    our_server_metadata(&s)
}

fn our_server_metadata(s: &State) -> Response {
    let (base, token) = (s.base.clone(), s.token_endpoint.clone());
    let o = format!("{base}/wp-json/classic-monks/v1/oauth");
    Json(json!({
        "issuer": s.issuer(),
        "authorization_endpoint": format!("{o}/authorize"),
        "token_endpoint": token.unwrap_or(format!("{o}/token")),
        "registration_endpoint": format!("{o}/register"),
        "revocation_endpoint": format!("{o}/revoke"),
        "code_challenge_methods_supported": ["S256"],
    }))
    .into_response()
}

/// A new client for every sign-in, as dynamic client registration does.
async fn register(Ax(s): Ax<Shared>, Json(body): Json<serde_json::Value>) -> Response {
    assert_eq!(body["redirect_uris"], json!(crate::oauth::REDIRECT_URIS));
    let mut s = s.lock().unwrap();
    s.clients += 1;
    let id = format!("cmc_test_{}", s.clients);
    let name = body["client_name"].as_str().unwrap_or_default().to_string();
    s.client_names.insert(id.clone(), name);
    (StatusCode::CREATED, Json(json!({ "client_id": id }))).into_response()
}

/// Stands in for the consent page: approves at once and goes back to the app.
async fn authorize(Ax(s): Ax<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    let mut s = s.lock().unwrap();
    // The connector sends anyone to the consent page, which says what's wrong once signed in.
    if !q["client_id"].starts_with("cmc_test_") {
        let to = format!("{}/wp-login.php", s.base);
        return (StatusCode::FOUND, [(header::LOCATION, to)]).into_response();
    }
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["resource"], mcp_url(&s.base));
    let code = crate::oauth::random_token(16);
    s.codes.insert(
        code.clone(),
        (q["code_challenge"].clone(), q["client_id"].clone()),
    );
    let mut back = reqwest::Url::parse(&q["redirect_uri"]).unwrap();
    // As the connector does: a loopback return matches a registered one whatever its port.
    let mut bare = back.clone();
    bare.set_port(None).unwrap();
    assert!(
        crate::oauth::REDIRECT_URIS.contains(&bare.as_str()),
        "unregistered return address {back}"
    );
    back.query_pairs_mut()
        .append_pair("code", &code)
        .append_pair("state", &q["state"])
        .append_pair("iss", &s.issuer());
    let mut h = HeaderMap::new();
    h.insert(header::LOCATION, back.as_str().parse().unwrap());
    (StatusCode::FOUND, h).into_response()
}

fn issue(s: &mut State, family: u32) -> Response {
    let (access, refresh) = (
        format!("cmat_{}", crate::oauth::random_token(32)),
        format!("cmrt_{}", crate::oauth::random_token(32)),
    );
    s.access_tokens.insert(access.clone(), family);
    s.refresh_tokens.insert(refresh.clone(), (false, family));
    Json(json!({
        "access_token": access,
        "token_type": "Bearer",
        "expires_in": 3600,
        "refresh_token": refresh,
    }))
    .into_response()
}

async fn token(Ax(shared): Ax<Shared>, Form(f): Form<HashMap<String, String>>) -> Response {
    if shared.lock().unwrap().php_fatal {
        return PHP_FATAL.into_response();
    }
    let mode = shared.lock().unwrap().refresh;
    if f["grant_type"] == "refresh_token" {
        match mode {
            Refresh::ServerError => {
                return (StatusCode::INTERNAL_SERVER_ERROR, "boom").into_response();
            }
            Refresh::Hang => {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                return StatusCode::GATEWAY_TIMEOUT.into_response();
            }
            Refresh::Normal => {}
        }
    }
    let mut s = shared.lock().unwrap();
    assert_eq!(f["resource"], mcp_url(&s.base));
    match f["grant_type"].as_str() {
        "authorization_code" => {
            let Some((challenge, client)) = s.codes.remove(&f["code"]) else {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "Code used.");
            };
            let got = URL_SAFE_NO_PAD.encode(Sha256::digest(f["code_verifier"].as_bytes()));
            if got != challenge {
                return oauth_error(StatusCode::BAD_REQUEST, "invalid_grant", "PKCE failed.");
            }
            let family = s.families.len() as u32 + 1;
            s.families.insert(family, client);
            issue(&mut s, family)
        }
        "refresh_token" => match s.refresh_tokens.get(&f["refresh_token"]).copied() {
            Some((false, family)) => {
                s.refresh_tokens
                    .insert(f["refresh_token"].clone(), (true, family));
                s.refreshes += 1;
                issue(&mut s, family)
            }
            Some((true, family)) => {
                s.revoke_family(family);
                oauth_error(
                    StatusCode::BAD_REQUEST,
                    "invalid_grant",
                    "This refresh token was already used, so the whole grant was revoked. Connect again.",
                )
            }
            None => oauth_error(
                StatusCode::BAD_REQUEST,
                "invalid_grant",
                "The refresh token is invalid or expired.",
            ),
        },
        _ => oauth_error(StatusCode::BAD_REQUEST, "unsupported_grant_type", "No."),
    }
}

async fn revoke(Ax(s): Ax<Shared>, Form(f): Form<HashMap<String, String>>) -> Response {
    let mut s = s.lock().unwrap();
    // Only the client the grant was given to may revoke it.
    if let Some(&(_, family)) = s.refresh_tokens.get(&f["token"])
        && s.families.get(&family) == Some(&f["client_id"])
    {
        s.revoked += 1;
        s.revoke_family(family);
    }
    StatusCode::OK.into_response()
}

async fn home(Ax(s): Ax<Shared>, Query(q): Query<HashMap<String, String>>) -> Response {
    held(&s, "home").await;
    let mut s = s.lock().unwrap();
    if s.backup.as_ref().is_some_and(|b| b.maintenance) {
        return (StatusCode::SERVICE_UNAVAILABLE, "Briefly unavailable").into_response();
    }
    if q.contains_key("feed") {
        let generator = s
            .feed_version
            .as_ref()
            .map(|v| format!("<generator>https://wordpress.org/?v={v}</generator>"))
            .unwrap_or_default();
        return format!("<?xml version=\"1.0\"?><rss><channel>{generator}</channel></rss>")
            .into_response();
    }
    if s.php_fatal {
        return PHP_FATAL.into_response();
    }
    if let Some(refused) = s.refuses_visitors {
        return StatusCode::from_u16(refused).unwrap().into_response();
    }
    if let Some(to) = s.home_location.clone() {
        return (StatusCode::MOVED_PERMANENTLY, [(header::LOCATION, to)]).into_response();
    }
    if s.no_link {
        return "<html>home</html>".into_response();
    }
    if s.home_status == 0 || s.hang_ups > 0 {
        s.hang_ups = s.hang_ups.saturating_sub(1);
        drop(s);
        hang_up();
    }
    let link = format!("<{}/wp-json/>; rel=\"https://api.w.org/\"", s.base);
    let body = if s.home_status >= 500 {
        "<html>There has been a critical error on this website.</html>"
    } else {
        "<html>home</html>"
    };
    (
        StatusCode::from_u16(s.home_status).unwrap(),
        [(header::LINK, link)],
        body,
    )
        .into_response()
}

/// Close the connection without an answer. Quiet: a panic hook would print.
fn hang_up() -> ! {
    std::panic::resume_unwind(Box::new("hang up"))
}

async fn held(s: &Shared, name: &str) {
    let gate = {
        let mut s = s.lock().unwrap();
        let gate = s.holds.iter().find(|h| h.0 == name).map(|h| h.1.clone());
        s.held += usize::from(gate.is_some());
        gate
    };
    if let Some(mut g) = gate {
        let _ = g.wait_for(|go| *go).await;
    }
}

/// A restore file, while there is one of that name.
async fn restore_file(
    Ax(s): Ax<Shared>,
    axum::extract::Path(name): axum::extract::Path<String>,
    headers: axum::http::HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let ask: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    if std::mem::replace(&mut s.lock().unwrap().at_work, true) {
        s.lock().unwrap().said_busy += 1;
        return Json(json!({ "error": "busy", "at": "", "number": 0 })).into_response();
    }
    // A task of its own: like PHP it goes on when whoever asked is gone.
    let site = s.clone();
    let work = tokio::spawn(async move {
        held(&site, ask["do"].as_str().unwrap_or_default()).await;
        site.lock().unwrap().at_work = false;
    });
    let _ = work.await;
    let (status, said) = {
        let mut s = s.lock().unwrap();
        let base = s.base.clone();
        let secret = headers.get("x-wpshq-restore");
        let secret = secret.and_then(|h| h.to_str().ok()).unwrap_or_default();
        match s.backup.as_mut() {
            Some(b) => b.knock(&name, secret, &body, &base),
            None => (404, serde_json::Value::Null),
        }
    };
    match status {
        0 => hang_up(),
        200 => Json(said).into_response(),
        _ => StatusCode::from_u16(status).unwrap().into_response(),
    }
}

/// Any other page of the site.
async fn page(Ax(s): Ax<Shared>, req: Request) -> Response {
    let (status, body) = {
        let mut s = s.lock().unwrap();
        if req.uri().path() == "/shop/"
            && let Some(f) = s.on_shop.take()
        {
            f(&mut s);
        }
        let (mut status, fatal) = s.page(req.uri().path());
        if s.hang_ups > 0 {
            s.hang_ups -= 1;
            status = 0;
        }
        let status = match s.refuses_visitors {
            Some(refused) if status != 404 => refused,
            _ => status,
        };
        // A fatal that shows only halfway down the page, as display_errors prints it.
        let body = if status == 200 && !fatal.is_empty() {
            format!("<html>{}{PHP_FATAL}", "<p>shop</p>".repeat(9000))
        } else if s.pro {
            "<html><head><link rel='shortlink' href='https://x.test/?p=5' /></head>page</html>"
                .into()
        } else {
            "<html>page</html>".into()
        };
        (status, body)
    };
    if status == 0 {
        hang_up();
    }
    (StatusCode::from_u16(status).unwrap(), body).into_response()
}

/// The grant family of a token the request carries, if one is live.
fn bearer(s: &mut State, h: &HeaderMap) -> Option<u32> {
    let mut ok = None;
    for name in ["authorization", "x-cm-authorization"] {
        if name == "authorization" && s.strip_authorization {
            continue;
        }
        let Some(token) = h
            .get(name)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
        else {
            continue;
        };
        if name == "x-cm-authorization" {
            s.seen_x_cm += 1;
        }
        ok = ok.or(s.access_tokens.get(token).copied());
    }
    ok
}

async fn mcp(Ax(s): Ax<Shared>, h: HeaderMap, sent: String) -> Response {
    let Ok(req) = serde_json::from_str::<serde_json::Value>(&sent) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    held(&s, req["params"]["name"].as_str().unwrap_or_default()).await;
    let mut s = s.lock().unwrap();
    if s.backup.as_ref().is_some_and(|b| b.maintenance) {
        return (StatusCode::SERVICE_UNAVAILABLE, "Briefly unavailable").into_response();
    }
    if s.php_fatal {
        return PHP_FATAL.into_response();
    }
    if s.mcp_off {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some((status, body)) = s.mcp_says.clone() {
        return (StatusCode::from_u16(status).unwrap(), body).into_response();
    }
    let Some(family) = bearer(&mut s, &h) else {
        let mut h = HeaderMap::new();
        if s.new_connector {
            let doc = format!(
                "Bearer realm=\"WordPress\", resource_metadata=\"{}/.well-known/oauth-protected-resource/wp-json/classic-monks/v1/mcp\"",
                s.base
            );
            h.insert(header::WWW_AUTHENTICATE, doc.parse().unwrap());
        }
        return (
            StatusCode::UNAUTHORIZED,
            h,
            Json(json!({ "code": "cm_mcp_unauthorized" })),
        )
            .into_response();
    };
    s.mcp_calls += 1;
    let agent = s.is_agent(family);
    let operator = if agent { s.agent_operator } else { s.operator };
    let result = match req["method"].as_str() {
        Some("tools/list") => {
            let mut tools = vec![
                json!({ "name": "get-posts", "annotations": { "readOnlyHint": true } }),
                json!({ "name": "update-post", "annotations": { "readOnlyHint": false, "destructiveHint": false } }),
            ];
            let content = CONTENT_TOOLS.iter().filter(|_| !s.no_content_tools);
            let people = PEOPLE_TOOLS
                .iter()
                .filter(|(n, _)| !s.released || RELEASED_PEOPLE_TOOLS.contains(n));
            let safe = SAFE_TOOLS.iter().filter(|_| !s.no_safe_tools);
            let business = BUSINESS_TOOLS.iter().filter(|(n, _)| !s.no_woo || !WOO_TOOLS.contains(n));
            for (name, read_only) in PLUGIN_TOOLS.iter().chain(safe).chain(content).chain(people).chain(business) {
                if (s.no_zip_tool && *name == "install-zip") || s.no_tools.contains(name) {
                    continue;
                }
                tools.push(json!({ "name": name, "annotations": { "readOnlyHint": read_only } }));
            }
            for (name, read_only) in PRO_TOOLS.iter().filter(|(n, _)| s.pro && !s.no_tools.contains(n)) {
                tools.push(json!({ "name": name, "annotations": { "readOnlyHint": read_only } }));
            }
            // As the connector says it: they are not marked as only reading.
            if s.backup.is_some() && operator {
                for name in crate::backup::fake::TOOLS {
                    tools.push(json!({ "name": name, "annotations": { "readOnlyHint": false } }));
                }
            }
            if !s.no_hq {
                tools.push(json!({ "name": "get-hq-status", "annotations": { "readOnlyHint": true } }));
            }
            if s.agentedseo {
                for (name, _) in SEO_TOOLS {
                    tools.push(json!({ "name": name, "annotations": { "readOnlyHint": true } }));
                }
            }
            json!({ "tools": tools })
        }
        Some("tools/call")
            if operator
                && s.backup.is_some()
                && crate::backup::fake::TOOLS.iter().any(|t| req["params"]["name"] == *t) =>
        {
            let tool = req["params"]["name"].as_str().unwrap_or_default();
            let base = s.base.clone();
            let site = s.backup.as_mut().expect("just seen");
            match site.answer(tool, &req["params"]["arguments"], &base) {
                Ok(result) => result,
                Err(status) => {
                    drop(s);
                    if status == 0 {
                        hang_up();
                    }
                    return (StatusCode::from_u16(status).unwrap(), "the host's own page").into_response();
                }
            }
        }
        Some("tools/call") if req["params"]["name"] == "get-hq-status" && !s.no_hq => {
            let status = json!({
                "plugin": s.hq_plugin,
                "connector": s.hq_connector,
                "wordpress": { "version": s.wp_version, "environment": "local" },
                "php": { "version": "8.4.26" },
                "mcp": { "approvals": true },
                "modules": { "ai": true, "woocommerce": true, "bricks": false },
                "connection": { "operator": operator, "scope": "full" },
                "pending_approvals": 0,
            });
            json!({ "content": [{ "type": "text", "text": status.to_string() }], "structuredContent": status })
        }
        Some("tools/call")
            if agent && s.no_agent_tools.iter().any(|n| req["params"]["name"] == *n) =>
        {
            let err = format!("Unknown tool: {}", req["params"]["name"].as_str().unwrap_or_default());
            return Json(json!({ "jsonrpc": "2.0", "id": req["id"], "error": { "code": -32602, "message": err } })).into_response();
        }
        Some("tools/call")
            if PLUGIN_TOOLS
                .iter()
                .chain(SAFE_TOOLS)
                .chain(CONTENT_TOOLS)
                .chain(PEOPLE_TOOLS)
                .chain(BUSINESS_TOOLS)
                .chain(SEO_TOOLS)
                .chain(PRO_TOOLS.iter().filter(|_| s.pro))
                .chain(&[("get-posts", true), ("update-post", false)])
                .any(|(n, _)| req["params"]["name"] == *n) =>
        {
            let name = req["params"]["name"].as_str().unwrap_or_default().to_string();
            let args = req["params"]["arguments"].clone();
            let read_only = PLUGIN_TOOLS
                .iter()
                .chain(SAFE_TOOLS)
                .chain(CONTENT_TOOLS)
                .chain(PEOPLE_TOOLS)
                .chain(BUSINESS_TOOLS)
                .chain(SEO_TOOLS)
                .chain(PRO_TOOLS)
                .any(|(n, r)| *n == name && *r)
                || name == "get-posts";
            // Classic Monks' approval gate: a change by a grant that isn't the operator waits.
            if !operator && !read_only {
                let call = (name.clone(), args.clone());
                if let Some(i) = s.approved.iter().position(|a| *a == call) {
                    s.approved.remove(i);
                } else {
                    let op = 40 + s.pending.len() as i64;
                    s.pending.push((op, name, args));
                    let url = format!("{}/wp-admin/admin.php?page=cm-ai-approve&op={op}", s.base);
                    let err = json!({
                        "error": format!("This change needs approval. Ask the user to open {url} and approve it, then call the same tool again with exactly the same arguments."),
                        "code": "cm_approval_required", "op_id": op, "approve_url": url,
                    });
                    return Json(json!({ "jsonrpc": "2.0", "id": req["id"], "result": {
                        "content": [{ "type": "text", "text": err.to_string() }], "structuredContent": err, "isError": true,
                    } })).into_response();
                }
            }
            s.calls.push((name.clone(), args.clone()));
            if agent {
                s.agent_calls.push(name.clone());
            }
            let out = if s.fail_tool.as_deref() == Some(name.as_str()) {
                if let Some((path, status, fatal)) = s.fail_breaks.take() {
                    s.set_page(path, status, fatal);
                }
                Err("The update could not be installed.".to_string())
            } else if s.module_off.iter().any(|t| *t == name) {
                let err = json!({ "error": "Turn on \"Enable Broken Link Detection\" under Core first.", "code": "cm_module_disabled" });
                return Json(json!({ "jsonrpc": "2.0", "id": req["id"], "result": {
                    "content": [{ "type": "text", "text": err.to_string() }], "structuredContent": err, "isError": true,
                } })).into_response();
            } else if s.task_gone && ["run-cron-event", "delete-cron-event"].contains(&name.as_str()) {
                let err = json!({ "error": "Use list-cron-events.", "code": "cm_cron_event_not_found" });
                return Json(json!({ "jsonrpc": "2.0", "id": req["id"], "result": {
                    "content": [{ "type": "text", "text": err.to_string() }], "structuredContent": err, "isError": true,
                } })).into_response();
            } else if let Some((_, why)) = s.fail_with.clone().filter(|(t, _)| *t == name) {
                s.log(&name, args.clone(), json!({}));
                s.activity[0]["status"] = "error".into();
                s.activity[0]["can_undo"] = false.into();
                s.activity[0]["summary"] = why.clone().into();
                Err(why)
            } else if PRO_TOOLS.iter().any(|(n, _)| *n == name) {
                pro_tool(&mut s, &name, &args, &sent)
            } else if SAFE_TOOLS.iter().any(|(n, _)| *n == name) {
                Ok(safe_tool(&s, &name, &args))
            } else if PLUGIN_TOOLS.iter().any(|(n, _)| *n == name) {
                plugin_tool(&mut s, &name, &args)
            } else if PEOPLE_TOOLS.iter().any(|(n, _)| *n == name) {
                people_tool(&mut s, &name, &args)
            } else if SEO_TOOLS.iter().any(|(n, _)| *n == name) {
                Ok(match name.as_str() {
                    "agentedseo_get-capabilities" => json!({ "version": "0.3.0" }),
                    "agentedseo_get-page-stats" => json!({
                        "totals": { "clicks": 320, "impressions": 9100, "position": 11.2 },
                        "pages": [{ "url": "/menu", "clicks": 200 }, { "url": "/", "clicks": 120 }],
                    }),
                    _ => json!({ "issues": [{ "code": "META_TITLE_MISSING", "severity": "error" }, { "code": "ALT_MISSING", "severity": "warning" }] }),
                })
            } else if BUSINESS_TOOLS.iter().any(|(n, _)| *n == name) {
                Ok(business_tool(&mut s, &name, &args))
            } else {
                content_tool(&mut s, &name, &args)
            };
            if s.mcp_gone_after.as_deref() == Some(name.as_str()) {
                s.mcp_gone_after = None;
                s.mcp_off = true;
            }
            if s.lose_answer.as_deref() == Some(name.as_str()) {
                s.lose_answer = None;
                drop(s);
                hang_up();
            }
            if s.empty_answer.as_deref() == Some(name.as_str()) {
                s.empty_answer = None;
                return StatusCode::OK.into_response();
            }
            match out {
                Ok(v) => json!({ "content": [{ "type": "text", "text": v.to_string() }], "structuredContent": v }),
                Err(e) => {
                    let err = json!({ "error": e });
                    json!({ "content": [{ "type": "text", "text": err.to_string() }], "structuredContent": err, "isError": true })
                }
            }
        }
        Some("tools/call") => {
            let err = json!({ "error": "Unknown tool", "code": "x" });
            json!({ "content": [{ "type": "text", "text": err.to_string() }], "structuredContent": err, "isError": true })
        }
        _ => return Json(json!({ "jsonrpc": "2.0", "id": req["id"], "error": { "code": -32601, "message": "Method not found" } })).into_response(),
    };
    let mut said = json!({ "jsonrpc": "2.0", "id": req["id"], "result": result }).to_string();
    // A task's arguments are in the answer as the site wrote them, not as serde_json would.
    for (i, t) in s.tasks.iter().enumerate() {
        said = said.replace(&format!("\"@args{i}@\""), &t.args);
        let in_text = serde_json::Value::from(t.args.clone()).to_string();
        said = said.replace(
            &format!("\\\"@args{i}@\\\""),
            &in_text[1..in_text.len() - 1],
        );
    }
    let mut out = ([(header::CONTENT_TYPE, "application/json")], said).into_response();
    if let Some(at) = s.site_time {
        let at = jiff::Timestamp::from_second(at).unwrap();
        let at = jiff::fmt::rfc2822::DateTimePrinter::new()
            .timestamp_to_rfc9110_string(&at)
            .unwrap();
        out.headers_mut().insert(header::DATE, at.parse().unwrap());
    }
    out
}

fn basic_ok(s: &State, h: &HeaderMap) -> bool {
    let want = format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("admin:{}", s.app_password))
    );
    !s.strip_authorization
        && h.get("authorization").and_then(|v| v.to_str().ok()) == Some(want.as_str())
}

fn not_logged_in() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(
            json!({ "code": "rest_not_logged_in", "message": "You are not currently logged in." }),
        ),
    )
        .into_response()
}

async fn users_me(Ax(s): Ax<Shared>, h: HeaderMap) -> Response {
    let s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        if h.contains_key("authorization") && !s.strip_authorization {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "code": "incorrect_password", "message": "The provided password is an invalid application password." })),
            )
                .into_response();
        }
        return not_logged_in();
    }
    Json(json!({
        "id": 1,
        "username": "admin",
        "name": "admin",
        "roles": ["administrator"],
        "capabilities": { "manage_options": true, "activate_plugins": true, "install_plugins": true, "edit_posts": true },
    }))
    .into_response()
}

async fn environment(Ax(s): Ax<Shared>, h: HeaderMap) -> Response {
    let s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    Json(json!({ "environment": "local", "php_version": "8.4.26", "wp_version": s.wp_version }))
        .into_response()
}

async fn rest_index(Ax(s): Ax<Shared>) -> Response {
    let s = s.lock().unwrap();
    if s.index_blocked {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::CONTENT_TYPE, "text/html")],
            "<p>Log in",
        )
            .into_response();
    }
    let mut ns = vec!["wp/v2", "wp-abilities/v1"];
    ns.extend(&s.namespaces);
    let mut routes = serde_json::Map::new();
    if s.mcp_listed {
        routes.insert("/classic-monks/v1/mcp".into(), json!({}));
    }
    let mut index = json!({ "name": s.title, "namespaces": ns, "routes": routes });
    if let Some(on) = s.app_passwords {
        index["authentication"] = if on {
            json!({ "application-passwords": { "endpoints": {} } })
        } else {
            json!([])
        };
    }
    Json(index).into_response()
}

/// The plugin tools the fake site has, and whether each only reads.
const PLUGIN_TOOLS: &[(&str, bool)] = &[
    ("get-site-snapshot", true),
    ("list-plugin-versions", true),
    ("update-plugin", false),
    ("rollback-plugin", false),
    ("activate-plugin", false),
    ("deactivate-plugin", false),
    ("uninstall-plugin", false),
    ("set-plugin-auto-update", false),
    ("install-plugin", false),
    ("install-zip", false),
    ("update-theme", false),
    ("update-core", false),
    ("update-translations", false),
    ("restore-previous-version", false),
];

/// Classic Monks' safe update helpers (M10), all read-only.
/// Hidden with them: checksums, which Classic Monks Free lacks.
const SAFE_TOOLS: &[(&str, bool)] = &[
    ("get-http-status", true),
    ("get-error-log-since", true),
    ("verify-core-checksums", true),
    ("verify-plugin-checksums", true),
];

fn safe_tool(s: &State, name: &str, args: &serde_json::Value) -> serde_json::Value {
    if name == "verify-core-checksums" {
        return json!({ "verifiable": true, "files_checked": 1000, "modified": s.modified_core, "missing": [], "added": [] });
    }
    if name == "verify-plugin-checksums" {
        return json!({ "verifiable": args["plugin_file"] != "premium/premium.php", "modified": [], "missing": [], "added": [] });
    }
    if name == "get-http-status" {
        if s.loopback_blocked {
            return json!({ "url": s.base, "status": 0, "ok": false, "ms": 40, "fatal": null,
                "error": "cURL error 7: Failed to connect", "maintenance": false });
        }
        let (status, fatal) = s.page(args["path"].as_str().unwrap_or("/"));
        return json!({ "url": s.base, "status": status, "ok": status < 400 && fatal.is_empty(), "ms": 40,
            "fatal": (!fatal.is_empty()).then_some(fatal),
            "error": (status == 0).then_some("cURL error 52: Empty reply"), "maintenance": false });
    }
    let from = args["offset"]
        .as_u64()
        .map_or(s.error_log.len(), |o| o as usize);
    let lines = &s.error_log[from.min(s.error_log.len())..];
    json!({ "available": true, "offset": s.error_log.len(), "lines": lines,
        "fatal": lines.iter().filter(|l| l.contains("PHP Fatal error")).count(), "warnings": 0 })
}

fn plugin_tool(
    s: &mut State,
    name: &str,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let file = args["plugin_file"]
        .as_str()
        .or(args["plugin"].as_str())
        .unwrap_or_default()
        .to_string();
    if name == "get-site-snapshot" {
        return Ok(json!({
            "core": { "version": s.wp_version, "update": s.core_update },
            "plugins": s.plugins,
            "themes": s.themes,
            "updates": { "translations": [] },
            "filesystem": { "needs_credentials": s.needs_credentials },
        }));
    }
    if name == "install-zip" {
        // Chunks add up under an upload id; the last one "installs" a plugin named after the file.
        let data = base64::engine::general_purpose::STANDARD
            .decode(args["data"].as_str().unwrap_or_default())
            .map_err(|_| "data is not valid base64.")?;
        if args["upload_id"].is_null() {
            s.zip_overwrite = args["overwrite"] == true;
        }
        let id = args["upload_id"].as_str().unwrap_or("u1").to_string();
        let got = s.uploads.entry(id.clone()).or_default();
        if args["offset"].as_u64().unwrap_or(0) as usize != got.len() {
            return Err(
                "The site has a different number of bytes; send the chunk at that offset.".into(),
            );
        }
        got.extend(data);
        if args["done"] != true {
            return Ok(json!({ "upload_id": id, "received": got.len() }));
        }
        let bytes = s.uploads.remove(&id).unwrap_or_default();
        if !bytes.starts_with(b"PK") {
            return Err("This file is not a zip.".into());
        }
        s.zip_kinds
            .push(args["kind"].as_str().unwrap_or("plugin").to_string());
        let slug = "mc-hello";
        let there = s
            .plugins
            .iter()
            .any(|p| p["plugin"] == "mc-hello/mc-hello.php");
        if there && !s.zip_overwrite {
            return Err("A plugin with this folder is already installed. Send overwrite: true to replace it.".into());
        }
        if there {
            s.break_page();
        }
        s.plugins.retain(|p| p["plugin"] != "mc-hello/mc-hello.php");
        s.plugins.push(json!({ "plugin": format!("{slug}/{slug}.php"), "name": "MC Hello", "version": "1.0", "active": true, "auto_update": false, "update": null }));
        return Ok(
            json!({ "kind": "plugin", "slug": slug, "name": "MC Hello", "version": "1.0", "plugin": format!("{slug}/{slug}.php"), "activated": true, "replaced": there }),
        );
    }
    if name == "install-plugin" {
        let slug = args["slug"]
            .as_str()
            .ok_or("Only WordPress.org slugs here.")?;
        s.plugins.push(json!({ "plugin": format!("{slug}/{slug}.php"), "name": slug, "version": "1.0", "active": args["activate"] == true, "auto_update": false, "update": null }));
        return Ok(json!({ "installed": true, "message": "Installed." }));
    }
    if name == "update-translations" {
        return Ok(json!({ "updated": true, "message": "Translations updated." }));
    }
    if name == "update-core" {
        let Some(offered) = s.core_update.take() else {
            return Ok(json!({ "updated": false, "message": "WordPress is up to date." }));
        };
        if args["version"].as_str().is_some_and(|v| v != offered) {
            let e = format!(
                "WordPress.org does not offer {} for this site. Offered: {offered}",
                args["version"].as_str().unwrap_or_default()
            );
            s.core_update = Some(offered);
            return Err(e);
        }
        let from = std::mem::replace(&mut s.wp_version, offered.clone());
        s.core_breaks_only = false;
        s.break_page();
        return Ok(json!({ "updated": true, "previous_version": from, "version": offered }));
    }
    if name == "update-theme" || name == "restore-previous-version" {
        return versioned_tool(s, name, args);
    }
    let i = s
        .plugins
        .iter()
        .position(|p| p["plugin"] == file.as_str())
        .ok_or("That plugin isn't installed.")?;
    if name == "update-plugin"
        && let Some(refused) = drifted(&s.plugins[i], args)
    {
        return Ok(refused);
    }
    let p = &mut s.plugins[i];
    Ok(match name {
        "list-plugin-versions" => json!({
            "plugin": file,
            "installed": p["version"],
            "versions": [{ "version": "10.3.0" }, { "version": "10.2.0" }, { "version": "10.1.0" }],
        }),
        "update-plugin" if p["update"].is_string() && args["safe"] == true && s.update_fatals => {
            s.update_fatals = false;
            let folder = file.split('/').next().unwrap_or_default();
            let reason = format!(
                "The home page answered 500 after the update: PHP Fatal error: Uncaught Error: Call to undefined function boom() in ABSPATH/wp-content/plugins/{folder}/{folder}.php on line 4"
            );
            let out = json!({ "updated": false, "rolled_back": true, "reason": reason, "previous_version": p["version"], "version": p["version"],
                "message": format!("The update broke the site, so the previous version was put back. {reason}") });
            if let Some((path, status, fatal)) = s.breaks_when_rolled_back.take() {
                s.set_page(path, status, fatal);
            }
            out
        }
        "update-plugin" if p["update"].is_string() => {
            let previous = p["version"].clone();
            p["version"] = p["update"].take();
            p["kept_version"] = previous.clone();
            let out = json!({ "updated": true, "previous_version": previous, "version": p["version"], "message": "Updated.",
                "checked": args["safe"] == true, "rolled_back": false });
            if s.update_breaks_home {
                s.home_status = 500;
            }
            if let Some(line) = s.log_on_update.take() {
                s.error_log.push(line);
            }
            s.break_page();
            out
        }
        "update-plugin" => json!({ "updated": false, "message": "This plugin is up to date." }),
        "rollback-plugin" => {
            let from = p["version"].clone();
            p["version"] = args["version"].clone();
            p["update"] = from.clone();
            if s.update_breaks_home {
                s.update_breaks_home = false;
                s.home_status = 200;
            }
            s.mend_page();
            json!({ "plugin": file, "from": from, "to": args["version"], "message": "Rolled back." })
        }
        "activate-plugin" | "deactivate-plugin" => {
            p["active"] = json!(name == "activate-plugin");
            json!({ "active": p["active"] })
        }
        "set-plugin-auto-update" => {
            p["auto_update"] = args["enabled"].clone();
            json!({ "enabled": args["enabled"] })
        }
        "uninstall-plugin" => {
            s.plugins.remove(i);
            json!({ "uninstalled": true })
        }
        _ => unreachable!("not a plugin tool: {name}"),
    })
}

/// `expect_version` that isn't what is offered: nothing changes.
fn drifted(p: &serde_json::Value, args: &serde_json::Value) -> Option<serde_json::Value> {
    let (want, offered) = (args["expect_version"].as_str()?, p["update"].as_str()?);
    (want != offered).then(|| {
        json!({ "updated": false, "offered": offered,
            "message": format!("Version {offered} is offered now, not {want}, so nothing was changed.") })
    })
}

/// update-theme, and restore-previous-version for both kinds (connector 1.1.0).
fn versioned_tool(
    s: &mut State,
    name: &str,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let theme = name == "update-theme" || args["type"] == "theme";
    let id = args["id"].as_str().or(args["stylesheet"].as_str());
    let (list, key) = if theme {
        (&mut s.themes, "stylesheet")
    } else {
        (&mut s.plugins, "plugin")
    };
    let p = list
        .iter_mut()
        .find(|p| p[key].as_str() == id)
        .ok_or("It isn't installed.")?;
    let from = p["version"].clone();
    if name == "update-theme" {
        if !p["update"].is_string() {
            return Ok(json!({ "updated": false, "message": "This theme is up to date." }));
        }
        if let Some(refused) = drifted(p, args) {
            return Ok(refused);
        }
        p["version"] = p["update"].take();
        p["kept_version"] = from.clone();
        let out = json!({ "updated": true, "previous_version": from, "version": p["version"],
            "checked": args["safe"] == true, "rolled_back": false });
        s.break_page();
        return Ok(out);
    }
    if !p["kept_version"].is_string() || p["kept_version"] != args["version"] {
        return Err(format!(
            "This site has no earlier copy of {}.",
            p["name"].as_str().unwrap_or("it")
        ));
    }
    p["version"] = p["kept_version"].take();
    p["update"] = from.clone();
    let off = p["auto_update"] == true;
    p["auto_update"] = json!(false);
    let out = json!({ "type": args["type"], "id": id, "from": from, "to": p["version"],
        "auto_update_turned_off": off, "message": format!("Version {} is back.", p["version"].as_str().unwrap_or_default()) });
    if s.update_breaks_home {
        s.update_breaks_home = false;
        s.home_status = 200;
    }
    s.mend_page();
    Ok(out)
}

/// Core REST plugins: files without `.php`, status active or inactive.
async fn rest_plugins(Ax(s): Ax<Shared>, h: HeaderMap) -> Response {
    let s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    let list: Vec<_> = s
        .plugins
        .iter()
        .map(|p| {
            json!({
                "plugin": p["plugin"].as_str().unwrap_or_default().trim_end_matches(".php"),
                "name": p["name"],
                "version": p["version"],
                "status": if p["active"] == true { "active" } else { "inactive" },
            })
        })
        .collect();
    Json(list).into_response()
}

async fn rest_themes(Ax(s): Ax<Shared>, h: HeaderMap) -> Response {
    if !basic_ok(&s.lock().unwrap(), &h) {
        return not_logged_in();
    }
    Json(json!([{ "stylesheet": "twentytwentyfive", "name": { "rendered": "Twenty Twenty-Five" }, "version": "1.2", "status": "active" }])).into_response()
}

async fn rest_install(
    Ax(s): Ax<Shared>,
    h: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let mut s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    let slug = body["slug"].as_str().unwrap_or_default();
    s.plugins.push(json!({ "plugin": format!("{slug}/{slug}.php"), "name": slug, "version": "1.0", "active": body["status"] == "active" }));
    StatusCode::CREATED.into_response()
}

fn rest_find(s: &State, plugin: &str) -> Option<usize> {
    s.plugins
        .iter()
        .position(|p| p["plugin"] == format!("{plugin}.php"))
}

async fn rest_set_status(
    Ax(s): Ax<Shared>,
    axum::extract::Path(plugin): axum::extract::Path<String>,
    h: HeaderMap,
    Json(body): Json<serde_json::Value>,
) -> Response {
    let mut s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    let Some(i) = rest_find(&s, &plugin) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    s.plugins[i]["active"] = json!(body["status"] == "active");
    StatusCode::OK.into_response()
}

async fn rest_delete(
    Ax(s): Ax<Shared>,
    axum::extract::Path(plugin): axum::extract::Path<String>,
    h: HeaderMap,
) -> Response {
    let mut s = s.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    match rest_find(&s, &plugin) {
        Some(i) if s.plugins[i]["active"] == true => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "code": "rest_cannot_delete_active_plugin", "message": "Deactivate the plugin before deleting it." })),
        )
            .into_response(),
        Some(i) => {
            s.plugins.remove(i);
            StatusCode::OK.into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The content tools of Classic Monks with M6, and whether each only reads.
const CONTENT_TOOLS: &[(&str, bool)] = &[
    ("list-post-types", true),
    ("get-post-by-id", true),
    ("get-terms", true),
    ("get-media", true),
    ("create-post", false),
    ("delete-post", false),
    ("import-media-from-url", false),
    ("get-post-meta", true),
    ("list-revisions", true),
    ("restore-revision", false),
    ("untrash-post", false),
    ("upload-media", false),
    ("update-media", false),
    ("replace-media", false),
    ("restore-replaced-media", false),
    ("trash-media", false),
    ("restore-media", false),
    ("get-acf-fields", true),
    ("update-acf-fields", false),
];

/// (name, plural, singular, REST base, taxonomies)
const TYPES: &[(&str, &str, &str, &str, &[&str])] = &[
    ("post", "Posts", "Post", "posts", &["category"]),
    ("page", "Pages", "Page", "pages", &[]),
    ("cm_book", "Books", "Book", "books", &["cm_genre"]),
];
/// (name, label, REST base, hierarchical)
const TAXES: &[(&str, &str, &str, bool)] = &[
    ("category", "Categories", "categories", true),
    ("cm_genre", "Genres", "genres", false),
];

fn type_of_base(base: &str) -> Option<&'static str> {
    TYPES.iter().find(|t| t.3 == base).map(|t| t.0)
}

fn tax_of_base(base: &str) -> Option<&'static str> {
    TAXES.iter().find(|t| t.2 == base).map(|t| t.0)
}

pub(crate) const DOT_PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, 0x49, 0x48, 0x44, 0x52,
];

async fn image() -> Response {
    ([(header::CONTENT_TYPE, "image/png")], DOT_PNG).into_response()
}

impl State {
    fn new_id(&mut self) -> i64 {
        self.next_id += 1;
        self.next_id
    }

    /// A term id for an id or a name, adding names that are new.
    fn term(&mut self, taxonomy: &str, r: &serde_json::Value) -> Result<i64, String> {
        if let Some(id) = r.as_i64() {
            return self
                .terms
                .iter()
                .any(|t| t["id"] == id && t["taxonomy"] == taxonomy)
                .then_some(id)
                .ok_or(format!("There is no term {id}."));
        }
        let name = r.as_str().unwrap_or_default();
        if let Some(t) = self
            .terms
            .iter()
            .find(|t| t["taxonomy"] == taxonomy && t["name"] == name)
        {
            return Ok(t["id"].as_i64().unwrap());
        }
        let id = self.new_id();
        self.terms
            .push(json!({ "id": id, "taxonomy": taxonomy, "name": name }));
        Ok(id)
    }

    /// Create (no id) or change an entry from Classic Monks' fields.
    fn save(&mut self, id: Option<i64>, ty: &str, f: &serde_json::Value) -> Result<i64, String> {
        let mut terms = serde_json::Map::new();
        for (tax, refs) in f["terms"].as_object().into_iter().flatten() {
            let ids = refs
                .as_array()
                .into_iter()
                .flatten()
                .map(|r| self.term(tax, r))
                .collect::<Result<Vec<_>, _>>()?;
            terms.insert(tax.clone(), json!(ids));
        }
        self.saves += 1;
        let modified = format!("2026-10-28 10:00:{:02}", self.saves);
        let id = match id {
            Some(id) => id,
            None => {
                let id = self.new_id();
                self.posts.push(json!({
                    "id": id, "type": ty, "title": "", "status": "draft", "content": "",
                    "date": modified, "terms": {}, "featured": 0, "builder": null, "meta": {},
                }));
                id
            }
        };
        let mangle = self.mangle_blocks;
        let rev = self.new_id();
        let p = self
            .posts
            .iter_mut()
            .find(|p| p["id"] == id)
            .ok_or("Post not found.")?;
        if !p["title"].as_str().unwrap_or_default().is_empty() {
            self.revisions.push(json!({
                "id": rev, "post_id": id, "date": p["modified"], "title": p["title"], "content": p["content"],
            }));
        }
        if !f["content"].is_null() && !p["builder"].is_null() {
            return Err(
                "This page is built with Elementor, which keeps the body in its own data.".into(),
            );
        }
        for (k, v) in [
            ("title", "title"),
            ("status", "status"),
            ("content", "content"),
            ("featured_image", "featured"),
        ] {
            if !f[k].is_null() {
                p[v] = f[k].clone();
            }
        }
        if mangle && let Some(c) = p["content"].as_str() {
            p["content"] = c.replace("wp:paragraph", "wp:html").into();
        }
        for (tax, ids) in terms {
            p["terms"][tax] = ids;
        }
        if let Some(date) = f["date"].as_str() {
            p["date"] = date.into();
        }
        for k in [
            "slug",
            "excerpt",
            "author",
            "parent",
            "menu_order",
            "template",
            "password",
        ] {
            if !f[k].is_null() {
                p[k] = f[k].clone();
            }
        }
        // WordPress schedules a published entry with a date after now.
        if p["status"] == "publish" && p["date"].as_str().unwrap_or_default() > modified.as_str() {
            p["status"] = "future".into();
        }
        for (k, v) in f["meta"].as_object().into_iter().flatten() {
            if v.is_null() {
                p["meta"].as_object_mut().map(|m| m.remove(k));
            } else {
                p["meta"][k] = v.clone();
            }
        }
        p["modified"] = modified.into();
        Ok(id)
    }

    fn named(&self, ids: &serde_json::Value) -> Vec<serde_json::Value> {
        ids.as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| self.terms.iter().find(|t| t["id"] == *id))
            .map(|t| json!({ "id": t["id"], "name": t["name"], "slug": "" }))
            .collect()
    }

    fn cm_post(&self, p: &serde_json::Value) -> serde_json::Value {
        let ty = TYPES.iter().find(|t| p["type"] == t.0).unwrap();
        let terms: serde_json::Map<_, _> =
            ty.4.iter()
                .map(|tax| (tax.to_string(), json!(self.named(&p["terms"][*tax]))))
                .collect();
        let featured = p["featured"].as_i64().unwrap_or_default();
        json!({
            "id": p["id"], "type": p["type"], "title": p["title"], "status": p["status"], "content": p["content"],
            "date": p["date"], "modified": p["modified"], "permalink": format!("{}/?p={}", self.base, p["id"]),
            "featured_image_id": featured,
            "featured_image": (featured > 0).then(|| format!("{}/img.png", self.base)),
            "terms": terms, "builder": p["builder"], "slug": p["slug"].as_str().unwrap_or_default(),
            "excerpt": p["excerpt"].as_str().unwrap_or_default(), "author_id": p["author"].as_i64().unwrap_or(1), "author": "admin",
            "parent": p["parent"].as_i64().unwrap_or_default(), "menu_order": p["menu_order"].as_i64().unwrap_or_default(),
            "template": p["template"].as_str().unwrap_or_default(), "password": p["password"].as_str().unwrap_or_default(),
            "preview_link": format!("{}/?p={}&preview=true", self.base, p["id"]),
        })
    }

    fn rest_post(&self, p: &serde_json::Value) -> serde_json::Value {
        let ty = TYPES.iter().find(|t| p["type"] == t.0).unwrap();
        let date = |v: &serde_json::Value| v.as_str().unwrap_or_default().replacen(' ', "T", 1);
        let rendered = if p["builder"] == "bricks" {
            "<div class=\"brxe-section\"></div>"
        } else {
            ""
        };
        let mut v = json!({
            "id": p["id"], "type": p["type"], "status": p["status"], "link": format!("{}/?p={}", self.base, p["id"]),
            "title": { "raw": p["title"], "rendered": p["title"] },
            "content": { "raw": p["content"], "rendered": rendered },
            "date": date(&p["date"]), "modified": date(&p["modified"]), "featured_media": p["featured"],
            "_embedded": { "author": [{ "name": "admin" }] }, "slug": p["slug"].as_str().unwrap_or_default(),
            "excerpt": { "raw": p["excerpt"].as_str().unwrap_or_default() }, "author": p["author"].as_i64().unwrap_or(1),
            "parent": p["parent"].as_i64().unwrap_or_default(), "menu_order": p["menu_order"].as_i64().unwrap_or_default(),
            "template": p["template"].as_str().unwrap_or_default(), "password": p["password"].as_str().unwrap_or_default(),
        });
        for tax in ty.4 {
            let base = TAXES.iter().find(|t| t.0 == *tax).unwrap().2;
            v[base] = if p["terms"][*tax].is_array() {
                p["terms"][*tax].clone()
            } else {
                json!([])
            };
        }
        v
    }

    fn list(&self, ty: &str, status: &str, search: &str) -> Vec<serde_json::Value> {
        let statuses: Vec<&str> = status.split(',').collect();
        self.posts
            .iter()
            .rev()
            .filter(|p| p["type"] == ty && statuses.iter().any(|s| p["status"] == *s))
            .filter(|p| p["title"].as_str().unwrap_or_default().contains(search))
            .cloned()
            .collect()
    }

    fn add_media(&mut self, url: &str, mime: &str, alt: &str) -> serde_json::Value {
        let id = self.new_id();
        let file = url.rsplit('/').next().unwrap_or_default();
        let m = json!({ "id": id, "title": format!("image-{id}"), "url": url, "mime_type": mime, "alt_text": alt, "date": "2026-10-28 10:00:00",
            "caption": "", "description": "", "file_name": file, "author": "Joy", "author_id": 1, "file_size": 0, "width": 0, "height": 0,
            "thumbnail": url, "status": "inherit", "backup": null });
        self.media.insert(0, m.clone());
        m
    }
}

fn content_tool(
    s: &mut State,
    name: &str,
    a: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    let post = |s: &State| {
        s.posts
            .iter()
            .find(|p| p["id"] == a["post_id"])
            .cloned()
            .ok_or("Post not found.".to_string())
    };
    Ok(match name {
        "list-post-types" => json!({ "post_types": TYPES.iter().map(|t| json!({
            "name": t.0, "label": t.1, "singular": t.2, "hierarchical": t.0 == "page",
            "supports": ["title", "editor", "thumbnail"], "can_publish": true, "can_delete": true,
            "taxonomies": t.4.iter().map(|x| {
                let tax = TAXES.iter().find(|y| y.0 == *x).unwrap();
                json!({ "name": tax.0, "label": tax.1, "hierarchical": tax.3, "can_add": true })
            }).collect::<Vec<_>>(),
        })).collect::<Vec<_>>() }),
        "get-posts" => {
            let all = s.list(
                a["post_type"].as_str().unwrap_or("post"),
                a["status"].as_str().unwrap_or("publish,draft"),
                a["search"].as_str().unwrap_or_default(),
            );
            let (off, lim) = (
                a["offset"].as_u64().unwrap_or(0) as usize,
                a["limit"].as_u64().unwrap_or(10) as usize,
            );
            let posts: Vec<_> = all.iter().skip(off).take(lim).map(|p| json!({
                "id": p["id"], "title": p["title"], "status": p["status"], "type": p["type"], "date": p["date"],
                "modified": p["modified"], "author": "Joy", "permalink": format!("{}/?p={}", s.base, p["id"]),
                "slug": p["slug"].as_str().unwrap_or_default(),
            })).collect();
            json!({ "posts": posts, "total": all.len() })
        }
        "get-post-by-id" => {
            let mut v = s.cm_post(&post(s)?);
            if a["choices"] == true {
                let parents: Vec<_> = s
                    .posts
                    .iter()
                    .filter(|p| p["type"] == v["type"] && p["id"] != v["id"] && v["type"] == "page")
                    .map(|p| json!({ "id": p["id"], "title": p["title"] }))
                    .collect();
                v["choices"] = json!({ "authors": [{ "id": 1, "name": "admin" }, { "id": 2, "name": "Sam" }],
                    "parents": parents, "templates": { "page-wide.php": "Wide" } });
            }
            v
        }
        "get-acf-fields" => {
            post(s)?;
            json!({ "post_id": a["post_id"], "groups": s.acf, "refs": { "media": {}, "posts": {}, "terms": {}, "users": {} } })
        }
        "update-acf-fields" => {
            post(s)?;
            let fields = s.acf[0]["fields"].as_array_mut().unwrap();
            let mut errors = vec![];
            for (k, v) in a["fields"].as_object().into_iter().flatten() {
                let f = fields
                    .iter()
                    .find(|f| f["key"] == *k || f["name"] == *k)
                    .ok_or(format!("{k} is not an ACF field of this entry."))?;
                if f["editable"] == false {
                    return Err(format!(
                        "{} ({}) can only be changed in WordPress.",
                        f["label"].as_str().unwrap(),
                        f["type"].as_str().unwrap()
                    ));
                }
                let text = v.as_str().unwrap_or_default();
                if f["required"] == true && text.is_empty() {
                    errors.push(format!(
                        "{} value is required",
                        f["label"].as_str().unwrap()
                    ));
                } else if f["type"] == "email" && !text.is_empty() && !text.contains('@') {
                    errors.push(format!("Contact: '{text}' is not a valid email address"));
                }
            }
            if !errors.is_empty() {
                return Err(errors.join("\n"));
            }
            let mut old = serde_json::Map::new();
            let mut values = serde_json::Map::new();
            for (k, v) in a["fields"].as_object().into_iter().flatten() {
                let f = fields
                    .iter_mut()
                    .find(|f| f["key"] == *k || f["name"] == *k)
                    .unwrap();
                old.insert(f["key"].as_str().unwrap().into(), f["value"].clone());
                f["value"] = v.clone();
                values.insert(f["key"].as_str().unwrap().into(), v.clone());
            }
            s.log("update-acf-fields", a.clone(), json!({ "fields": old }));
            json!({ "post_id": a["post_id"], "updated": values.keys().collect::<Vec<_>>(), "values": values })
        }
        "get-terms" => {
            let search = a["search"].as_str().unwrap_or_default();
            let terms: Vec<_> = s
                .terms
                .iter()
                .filter(|t| {
                    t["taxonomy"] == a["taxonomy"] && t["name"].as_str().unwrap().contains(search)
                })
                .cloned()
                .collect();
            json!({ "terms": terms })
        }
        "create-post" => {
            json!({ "id": s.save(None, a["post_type"].as_str().unwrap_or("post"), a)? })
        }
        "update-post" => {
            let ty = post(s)?["type"].as_str().unwrap().to_string();
            json!({ "post_id": s.save(a["post_id"].as_i64(), &ty, a)? })
        }
        "delete-post" => {
            s.save(a["post_id"].as_i64(), "", &json!({ "status": "trash" }))?;
            json!({ "deleted": true, "message": "Post moved to trash." })
        }
        "get-post-meta" => json!({ "post_id": a["post_id"], "meta": post(s)?["meta"] }),
        "list-revisions" => {
            let list: Vec<_> = s.revisions.iter().rev().filter(|r| r["post_id"] == a["post_id"])
                .map(|r| json!({ "id": r["id"], "date": r["date"], "author": "Joy", "title": r["title"] }))
                .collect();
            json!({ "post_id": a["post_id"], "revisions": list })
        }
        "restore-revision" => {
            let r = s
                .revisions
                .iter()
                .find(|r| r["id"] == a["revision_id"])
                .cloned()
                .ok_or("Revision not found.")?;
            let ty = s
                .posts
                .iter()
                .find(|p| p["id"] == r["post_id"])
                .ok_or("Post not found.")?["type"]
                .as_str()
                .unwrap()
                .to_string();
            s.save(
                r["post_id"].as_i64(),
                &ty,
                &json!({ "title": r["title"], "content": r["content"] }),
            )?;
            json!({ "post_id": r["post_id"], "revision_id": r["id"], "message": "Restored the revision." })
        }
        "untrash-post" => {
            if post(s)?["status"] != "trash" {
                return Err("This post is not in the trash.".into());
            }
            s.save(a["post_id"].as_i64(), "", &json!({ "status": "draft" }))?;
            json!({ "post_id": a["post_id"], "status": "draft", "message": "Restored from the trash as a draft." })
        }
        "get-media" => {
            let kind = a["mime_type"].as_str().unwrap_or_default();
            let month = a["month"].as_str().unwrap_or_default();
            let search = a["search"].as_str().unwrap_or_default();
            let list: Vec<_> = s
                .media
                .iter()
                .filter(|m| m["status"] != "trash")
                .filter(|m| m["mime_type"].as_str().unwrap().starts_with(kind))
                .filter(|m| m["date"].as_str().unwrap().starts_with(month))
                .filter(|m| m["title"].as_str().unwrap().contains(search))
                .filter(|m| a["id"].is_null() || m["id"] == a["id"])
                .map(|m| {
                    let mut m = m.clone();
                    m["usage"] = if a["usage"] == true {
                        0.into()
                    } else {
                        serde_json::Value::Null
                    };
                    m
                })
                .collect();
            json!({ "media": list, "total": list.len(), "upload_limit": 2_097_152,
                "allowed_types": { "jpg|jpeg|jpe": "image/jpeg", "png": "image/png", "pdf": "application/pdf" } })
        }
        "upload-media" | "replace-media" => {
            // The chunk protocol of upload-media, replace-media and install-zip.
            let data = base64::engine::general_purpose::STANDARD
                .decode(a["data"].as_str().unwrap_or_default())
                .map_err(|_| "data is not valid base64.")?;
            let key = a["upload_id"].as_str().unwrap_or("m1").to_string();
            if a["upload_id"].is_null() {
                s.uploads.insert(key.clone(), Vec::new());
                s.upload_name = a["filename"].as_str().unwrap_or_default().to_string();
            }
            let got = s
                .uploads
                .get_mut(&key)
                .ok_or("This upload is unknown or expired.")?;
            if a["offset"].as_u64().unwrap_or(0) as usize != got.len() {
                return Err(
                    "The site has a different number of bytes; send the chunk at that offset."
                        .into(),
                );
            }
            got.extend(data);
            if a["done"] != true {
                return Ok(json!({ "upload_id": key, "received": got.len() }));
            }
            let bytes = s.uploads.remove(&key).unwrap_or_default();
            let file = s.upload_name.clone();
            let mime = if file.ends_with(".png") {
                "image/png"
            } else if file.ends_with(".pdf") {
                "application/pdf"
            } else {
                "image/jpeg"
            };
            if name == "upload-media" {
                let url = format!("{}/wp-content/uploads/2026/10/{file}", s.base);
                let m = s.add_media(&url, mime, a["alt"].as_str().unwrap_or_default());
                let i = s.media.iter().position(|x| x["id"] == m["id"]).unwrap();
                s.media[i]["file_size"] = bytes.len().into();
                if let Some(t) = a["title"].as_str().filter(|t| !t.is_empty()) {
                    s.media[i]["title"] = t.into();
                }
                return Ok(
                    json!({ "upload_id": key, "received": bytes.len(), "attachment_id": m["id"], "url": url, "mime_type": mime }),
                );
            }
            let m = s
                .media
                .iter_mut()
                .find(|m| m["id"] == a["id"])
                .ok_or("Attachment not found.")?;
            m["backup"] = m["file_size"].clone();
            m["file_size"] = bytes.len().into();
            m["mime_type"] = mime.into();
            json!({ "id": a["id"], "url": m["url"], "has_backup": true })
        }
        "update-media" => {
            let m = s
                .media
                .iter_mut()
                .find(|m| m["id"] == a["id"])
                .ok_or("Attachment not found.")?;
            for (from, to) in [
                ("alt", "alt_text"),
                ("title", "title"),
                ("caption", "caption"),
                ("description", "description"),
            ] {
                if let Some(v) = a.get(from) {
                    m[to] = v.clone();
                }
            }
            json!({ "id": a["id"] })
        }
        "restore-replaced-media" => {
            let m = s
                .media
                .iter_mut()
                .find(|m| m["id"] == a["id"])
                .ok_or("Attachment not found.")?;
            if m["backup"].is_null() {
                return Err("This item has no earlier file to put back.".into());
            }
            let now = m["file_size"].clone();
            m["file_size"] = m["backup"].clone();
            m["backup"] = now;
            json!({ "id": a["id"], "has_backup": true })
        }
        "trash-media" | "restore-media" => {
            if a["ids"]
                .as_array()
                .is_some_and(|ids| ids.contains(&json!(0)))
            {
                return Err("The site broke on this part.".into());
            }
            let back = name == "restore-media";
            let (mut done, mut skipped) = (Vec::new(), Vec::new());
            for id in a["ids"].as_array().into_iter().flatten() {
                match s.media.iter_mut().find(|m| m["id"] == *id) {
                    None => skipped.push(json!({ "id": id, "reason": "not_an_attachment" })),
                    Some(m) if (m["status"] == "trash") != back => {
                        skipped.push(json!({ "id": id, "reason": if back { "not_in_trash" } else { "already_trashed" } }))
                    }
                    Some(m) => {
                        m["status"] = if back { "inherit" } else { "trash" }.into();
                        done.push(id.clone());
                    }
                }
            }
            json!({ if back { "restored" } else { "trashed" }: done, "skipped": skipped, "retention_days": 30 })
        }
        "import-media-from-url" => {
            let m = s.add_media(
                a["url"].as_str().unwrap_or_default(),
                "image/png",
                a["alt"].as_str().unwrap_or_default(),
            );
            json!({ "attachment_id": m["id"], "url": m["url"], "mime_type": "image/png", "filename": "img.png" })
        }
        _ => unreachable!("not a content tool: {name}"),
    })
}

/// A media item as core REST's edit context gives it.
fn rest_media(m: &serde_json::Value) -> serde_json::Value {
    json!({ "id": m["id"], "title": { "raw": m["title"] }, "source_url": m["url"], "mime_type": m["mime_type"], "alt_text": m["alt_text"],
        "caption": { "raw": m["caption"] }, "description": { "raw": m["description"] }, "date": "2026-10-28T10:00:00",
        "media_details": { "filesize": m["file_size"] } })
}

/// Core REST for content: types, taxonomies, posts by REST base, terms and media.
async fn rest_content(
    Ax(shared): Ax<Shared>,
    axum::extract::Path(path): axum::extract::Path<Vec<String>>,
    method: axum::http::Method,
    Query(q): Query<HashMap<String, String>>,
    h: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let mut s = shared.lock().unwrap();
    if !basic_ok(&s, &h) {
        return not_logged_in();
    }
    let (base, id) = (
        path[0].as_str(),
        path.get(1).and_then(|i| i.parse::<i64>().ok()),
    );
    let json_body: serde_json::Value = serde_json::from_slice(&body).unwrap_or_default();
    let ok = |v: serde_json::Value| Json(v).into_response();
    let created = |v: serde_json::Value| (StatusCode::CREATED, Json(v)).into_response();
    let missing = || {
        (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "rest_post_invalid_id", "message": "Invalid post ID." })),
        )
            .into_response()
    };
    match (base, id, method.as_str()) {
        ("types", None, "GET") => {
            let mut out = serde_json::Map::new();
            out.insert(
                "attachment".into(),
                json!({ "name": "Media", "rest_base": "media", "taxonomies": [] }),
            );
            for t in TYPES.iter().filter(|t| t.0 != "cm_book") {
                out.insert(t.0.into(), json!({ "name": t.1, "labels": { "singular_name": t.2 }, "rest_base": t.3, "taxonomies": t.4, "hierarchical": t.0 == "page", "supports": { "title": true, "editor": true } }));
            }
            ok(out.into())
        }
        ("taxonomies", None, "GET") => ok(TAXES
            .iter()
            .map(|t| {
                (
                    t.0.to_string(),
                    json!({ "slug": t.0, "name": t.1, "rest_base": t.2, "hierarchical": t.3 }),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()),
        ("media", None, "GET") => {
            if q.get("page").is_some_and(|p| p != "1") {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "code": "rest_post_invalid_page_number" })),
                )
                    .into_response();
            }
            let list: Vec<_> = s.media.iter().map(rest_media).collect();
            let mut r = ok(list.clone().into());
            r.headers_mut()
                .insert("x-wp-total", list.len().to_string().parse().unwrap());
            r
        }
        ("media", None, "POST") => {
            let mime = h
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let named = h
                .get(header::CONTENT_DISPOSITION)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|d| d.contains("filename=\""));
            if !named || body.as_ref() != DOT_PNG {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({ "code": "rest_upload_no_data", "message": "No data supplied." })),
                )
                    .into_response();
            }
            let url = format!("{}/wp-content/uploads/img.png", s.base);
            let m = s.add_media(&url, &mime, q.get("alt_text").map_or("", String::as_str));
            created(
                json!({ "id": m["id"], "title": { "rendered": m["title"] }, "source_url": url, "mime_type": mime, "alt_text": m["alt_text"], "date": "2026-10-28T10:00:00" }),
            )
        }
        ("media", Some(id), "GET") => match s.media.iter().find(|m| m["id"] == id) {
            Some(m) => ok(json!({ "id": id, "source_url": m["url"] })),
            None => missing(),
        },
        ("media", Some(id), "POST") => match s.media.iter_mut().find(|m| m["id"] == id) {
            Some(m) => {
                for (from, to) in [
                    ("alt_text", "alt_text"),
                    ("title", "title"),
                    ("caption", "caption"),
                    ("description", "description"),
                ] {
                    if let Some(v) = json_body.get(from) {
                        m[to] = v.clone();
                    }
                }
                ok(rest_media(m))
            }
            None => missing(),
        },
        (b, None, "GET") if tax_of_base(b).is_some() => {
            let tax = tax_of_base(b).unwrap();
            let search = q.get("search").cloned().unwrap_or_default();
            let include: Vec<String> = q
                .get("include")
                .map(|i| i.split(',').map(String::from).collect())
                .unwrap_or_default();
            let list: Vec<_> = s
                .terms
                .iter()
                .filter(|t| {
                    t["taxonomy"] == tax
                        && t["name"]
                            .as_str()
                            .unwrap()
                            .to_lowercase()
                            .contains(&search.to_lowercase())
                })
                .filter(|t| include.is_empty() || include.contains(&t["id"].to_string()))
                .map(|t| json!({ "id": t["id"], "name": t["name"] }))
                .collect();
            ok(list.into())
        }
        (b, None, "POST") if tax_of_base(b).is_some() => {
            let tax = tax_of_base(b).unwrap();
            let id = s.term(tax, &json_body["name"]).unwrap();
            created(json!({ "id": id, "name": json_body["name"] }))
        }
        ("users" | "comments", id, m) => rest_people(&mut s, base, id, m, &q, &json_body),
        (b, id, m) if type_of_base(b).is_some() => {
            let ty = type_of_base(b).unwrap();
            // Core REST fields to Classic Monks' (the store speaks those).
            let mut f = json!({ "title": json_body["title"], "status": json_body["status"], "content": json_body["content"], "featured_image": json_body["featured_media"], "terms": {},
                "date": json_body["date"].as_str().map(|d| d.replacen('T', " ", 1)), "slug": json_body["slug"], "excerpt": json_body["excerpt"],
                "author": json_body["author"], "parent": json_body["parent"], "menu_order": json_body["menu_order"], "template": json_body["template"],
                "password": json_body["password"] });
            for tax in TYPES.iter().find(|t| t.0 == ty).unwrap().4 {
                let base = TAXES.iter().find(|t| t.0 == *tax).unwrap().2;
                if json_body[base].is_array() {
                    f["terms"][*tax] = json_body[base].clone();
                }
            }
            match (id, m) {
                (None, "GET") => {
                    let all = s.list(
                        ty,
                        q.get("status").map_or("publish", String::as_str),
                        q.get("search").map_or("", String::as_str),
                    );
                    let page: Vec<_> = all.iter().take(20).map(|p| s.rest_post(p)).collect();
                    let mut r = Json(page).into_response();
                    r.headers_mut()
                        .insert("x-wp-total", all.len().to_string().parse().unwrap());
                    r
                }
                (None, "POST") => match s.save(None, ty, &f) {
                    Ok(id) => {
                        let p = s.posts.iter().find(|p| p["id"] == id).unwrap().clone();
                        created(s.rest_post(&p))
                    }
                    Err(e) => {
                        (StatusCode::BAD_REQUEST, Json(json!({ "message": e }))).into_response()
                    }
                },
                (Some(id), method) if s.posts.iter().any(|p| p["id"] == id && p["type"] == ty) => {
                    let saved = match method {
                        "POST" => s.save(Some(id), ty, &f),
                        "DELETE" => s.save(Some(id), ty, &json!({ "status": "trash" })),
                        _ => Ok(id),
                    };
                    if let Err(e) = saved {
                        return (StatusCode::BAD_REQUEST, Json(json!({ "message": e })))
                            .into_response();
                    }
                    let p = s.posts.iter().find(|p| p["id"] == id).unwrap().clone();
                    ok(s.rest_post(&p))
                }
                _ => missing(),
            }
        }
        _ => (
            StatusCode::NOT_FOUND,
            Json(json!({ "code": "rest_no_route", "message": "No route was found." })),
        )
            .into_response(),
    }
}

/// User, comment and Classic Monks tools, and whether each only reads.
const PEOPLE_TOOLS: &[(&str, bool)] = &[
    ("get-users", true),
    ("create-user", false),
    ("update-user", false),
    ("delete-user", false),
    ("send-password-reset", false),
    ("get-comments", true),
    ("moderate-comment", false),
    ("reply-to-comment", false),
    ("create-login-link", false),
    ("get-features", true),
    ("update-features", false),
    ("get-settings-schema", true),
    ("get-settings", true),
    ("update-settings", false),
    ("list-ai-activity", true),
    ("undo-operation", false),
    ("list-pending-approvals", true),
];
/// Classic Monks' reports, and the WooCommerce store tools (only with WooCommerce).
const BUSINESS_TOOLS: &[(&str, bool)] = &[
    ("get-404-report", true),
    ("get-search-report", true),
    ("get-unused-media-report", true),
    ("get-login-security-report", true),
    ("get-2fa-report", true),
    ("list-products", true),
    ("get-store-overview", true),
    ("update-products", false),
];
/// AgentedSEO's abilities as Classic Monks lists another plugin's.
const SEO_TOOLS: &[(&str, bool)] = &[
    ("agentedseo_get-capabilities", true),
    ("agentedseo_get-page-stats", true),
    ("agentedseo_get-audit-issues", true),
];
const WOO_TOOLS: &[&str] = &["list-products", "get-store-overview", "update-products"];

fn business_tool(s: &mut State, name: &str, a: &serde_json::Value) -> serde_json::Value {
    match name {
        "get-404-report" => json!({
            "count": 2,
            "urls": [
                { "id": 1, "url": "/old-menu", "hits": 14, "first_seen": "2026-10-01 08:00:00", "last_seen": "2026-10-27 18:00:00", "status": "new", "referrer": "https://google.com/" },
                { "id": 2, "url": "/wp-login.bak", "hits": 3, "first_seen": "2026-10-20 08:00:00", "last_seen": "2026-10-21 08:00:00", "status": "new", "referrer": "" },
            ],
            "top_referrers": [{ "referrer": "https://google.com/", "hits": 14 }],
        }),
        "get-search-report" => json!({
            "days": a["days"], "total_searches": 40, "zero_result_searches": 6,
            "top_searches": [{ "query": "gluten free", "searches": 12, "avg_results": 3.0 }],
            "zero_result_queries": [{ "query": "vegan cake", "searches": 4 }],
        }),
        "get-unused-media-report" => json!({
            "has_results": true, "scanned_at": "2026-10-26 09:00:00", "counts": { "unused": 3, "used": 40 }, "listed_size": 2_400_000,
            "items": [{ "id": 31, "title": "Old banner", "filename": "banner-2024.jpg", "mime": "image/jpeg", "size": 1_200_000, "status": "unused" }],
        }),
        "get-login-security-report" => json!({
            "days": a["days"], "lockdown_enabled": true, "period": { "attempts": 25, "lockouts": 2 },
            "top_ips": [{ "value": "203.0.113.9", "attempts": 20 }], "top_usernames": [{ "value": "admin", "attempts": 22 }],
            "all_time": { "total_attempts": 300, "total_lockouts": 12, "unique_ips": 40 }, "recent": [],
        }),
        "get-2fa-report" => json!({
            "methods": ["totp", "email"], "enforcement": { "enabled": true, "roles": ["administrator"], "grace_days": 7, "after_grace": "block" },
            "stats": { "total_users": 2, "users_with_2fa": 1, "totp_users": 1, "email_users": 0 },
            "roles": [{ "role": "administrator", "users": 1, "with_2fa": 1, "enforced": true }], "users": [], "recent_events": [],
        }),
        "list-products" => {
            let search = a["search"].as_str().unwrap_or_default().to_lowercase();
            let list: Vec<_> = s
                .products
                .iter()
                .filter(|p| p["name"].as_str().unwrap().to_lowercase().contains(&search))
                .cloned()
                .collect();
            json!({ "products": list, "total": list.len(), "pages": 1, "currency": "EUR" })
        }
        "get-store-overview" => json!({
            "currency": "EUR", "from": a["from"].as_str().unwrap_or("2026-09-28"), "to": a["to"].as_str().unwrap_or("2026-10-28"),
            "orders": 3, "revenue": "120.00", "average_order": "40.00", "by_status": { "completed": 2, "processing": 1, "refunded": 0 },
            "low_stock": [{ "id": 62, "name": "Rye", "stock_quantity": 1 }], "out_of_stock": 0, "processing": 1,
        }),
        _ => {
            let mut results = vec![];
            for item in a["products"].as_array().cloned().unwrap_or_default() {
                let Some(p) = s.products.iter_mut().find(|p| p["id"] == item["id"]) else {
                    results.push(json!({ "id": item["id"], "success": false, "updated_fields": [], "error": "No such product" }));
                    continue;
                };
                let mut fields = vec![];
                for key in [
                    "regular_price",
                    "sale_price",
                    "manage_stock",
                    "stock_quantity",
                ] {
                    if !item[key].is_null() {
                        p[key] = item[key].clone();
                        fields.push(key);
                    }
                }
                results
                    .push(json!({ "id": item["id"], "success": true, "updated_fields": fields }));
            }
            json!({ "results": results, "updated": results.len() })
        }
    }
}

/// Classic Monks Pro's lists (site_tools.rs), and whether each tool only reads.
const PRO_TOOLS: &[(&str, bool)] = &[
    ("get-broken-links", true),
    ("replace-broken-link", false),
    ("rescan-post-links", false),
    ("get-email-logs", true),
    ("get-email-stats", true),
    ("resend-email", false),
    ("list-cron-events", true),
    ("run-cron-event", false),
    ("delete-cron-event", false),
    ("list-snippets", true),
];

fn pro_tool(
    s: &mut State,
    name: &str,
    a: &serde_json::Value,
    sent: &str,
) -> Result<serde_json::Value, String> {
    #[derive(serde::Deserialize)]
    struct Sent {
        params: Params,
    }
    #[derive(serde::Deserialize)]
    struct Params {
        arguments: Args,
    }
    #[derive(serde::Deserialize)]
    struct Args {
        args: Option<Box<serde_json::value::RawValue>>,
    }
    let limit = a["limit"].as_u64().unwrap_or(20) as usize;
    if limit > 100 {
        return Err("limit must be 100 or less.".into());
    }
    let has = |v: &serde_json::Value, k: &str| {
        let want = a["search"].as_str().unwrap_or_default().to_lowercase();
        v[k].as_str()
            .unwrap_or_default()
            .to_lowercase()
            .contains(&want)
    };
    // The task with exactly these arguments, as WordPress looks one up by their hash.
    let exact = |s: &State| {
        let sent: Sent = serde_json::from_str(sent).ok()?;
        let raw = sent.params.arguments.args?;
        s.tasks.iter().position(|t| {
            a["hook"] == t.hook.as_str()
                && raw.get() == t.args
                && (a["timestamp"].is_null() || a["timestamp"] == t.at)
        })
    };
    Ok(match name {
        "get-broken-links" => {
            let all: Vec<_> = s
                .links
                .iter()
                .filter(|l| l["health"] == a["health"])
                .cloned()
                .collect();
            let from = a["offset"].as_u64().unwrap_or(0) as usize;
            let links: Vec<_> = all.iter().skip(from).take(limit).collect();
            json!({ "total": all.len(), "count": links.len(), "links": links })
        }
        "replace-broken-link" => {
            let i = s.links.iter().position(|l| l["id"] == a["link_id"]);
            let was = s.links.remove(i.ok_or("Broken link not found.")?);
            s.log(name, a.clone(), json!({ "link": was }));
            json!({ "post_id": 5, "old_url": was["url"], "new_url": a["new_url"], "occurrences": 2 })
        }
        "rescan-post-links" => {
            let page = format!("{}/shop/", s.base);
            json!({ "post_id": a["post_id"], "permalink": page, "broken_found": s.links.len(), "links": [] })
        }
        "get-email-logs" => {
            let list: Vec<_> = s
                .emails
                .iter()
                .filter(|e| a["status"].is_null() || e["status"] == a["status"])
                .filter(|e| has(e, "to") || has(e, "subject"))
                .take(limit)
                .collect();
            json!({ "count": list.len(), "logs": list })
        }
        "get-email-stats" => {
            let sent = s.emails.iter().filter(|e| e["status"] == "sent").count();
            let rate = if s.emails.is_empty() {
                0.0
            } else {
                100.0 * sent as f64 / s.emails.len() as f64
            };
            json!({ "total_logs": s.emails.len(), "success_rate": rate })
        }
        "resend-email" => {
            let e = s
                .emails
                .iter_mut()
                .find(|e| e["id"] == a["id"])
                .ok_or("Email log not found.")?;
            if e["status"] != "failed" {
                return Err("Only failed emails can be resent.".into());
            }
            e["status"] = "sent".into();
            let summary = json!({ "id": a["id"], "message": format!("Sent to {}", e["to"].as_str().unwrap()) });
            s.mails.push(a["id"].as_i64().unwrap());
            s.log(name, a.clone(), json!({}));
            s.activity[0]["can_undo"] = false.into();
            s.activity[0]["summary"] = summary.to_string().into();
            json!({ "id": a["id"], "status": "sent", "message": "Email sent successfully" })
        }
        "list-cron-events" => {
            let hook = a["hook"].as_str().unwrap_or_default().to_lowercase();
            let all: Vec<_> = s
                .tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.hook.to_lowercase().contains(&hook))
                .map(|(i, t)| json!({ "hook": t.hook, "timestamp": t.at, "schedule": t.schedule, "interval": 3600, "args": format!("@args{i}@") }))
                .collect();
            json!({ "total": all.len(), "events": all.iter().take(limit).collect::<Vec<_>>() })
        }
        "run-cron-event" => {
            let i = exact(s).ok_or("No scheduled event has this hook and these exact args.")?;
            s.ran
                .push((s.tasks[i].hook.clone(), s.tasks[i].args.clone()));
            json!({ "hook": a["hook"], "ran": true, "duration_ms": 3 })
        }
        "delete-cron-event" => {
            let i = exact(s)
                .ok_or("No scheduled event has this hook, these exact args and this timestamp.")?;
            let t = s.tasks.remove(i);
            s.log(
                name,
                a.clone(),
                json!({ "task": [t.hook, t.at, t.args, t.schedule] }),
            );
            json!({ "hook": a["hook"], "deleted": true })
        }
        "list-snippets" => {
            let all: Vec<_> = s.snippets.iter().filter(|x| has(x, "name")).collect();
            json!({ "total": all.len(), "snippets": all.iter().take(limit).collect::<Vec<_>>() })
        }
        _ => unreachable!("not one of Pro's tools: {name}"),
    })
}

/// What Classic Monks 2.5.0 has of those.
const RELEASED_PEOPLE_TOOLS: &[&str] = &[
    "get-users",
    "create-user",
    "update-user",
    "delete-user",
    "get-comments",
    "moderate-comment",
    "reply-to-comment",
    "get-features",
    "update-features",
];

impl State {
    fn log(&mut self, tool: &str, input: serde_json::Value, undo: serde_json::Value) {
        let id = self.activity.len() as i64 + 1;
        self.activity.insert(0, json!({
            "id": id, "created_at": "2026-10-28 10:00:00", "user": "admin", "source": "mcp",
            "client_label": "WP Sites HQ [operator]", "tool": tool, "status": "ok", "summary": "",
            "input": input, "can_undo": true, "undo": undo,
        }));
    }

    fn user(&self, id: &serde_json::Value) -> Option<usize> {
        self.users.iter().position(|u| u["id"] == *id)
    }
}

fn people_tool(
    s: &mut State,
    name: &str,
    a: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    Ok(match name {
        "get-users" => {
            let search = a["search"].as_str().unwrap_or_default();
            let list: Vec<_> = s
                .users
                .iter()
                .filter(|u| u["username"].as_str().unwrap().contains(search))
                .map(|u| json!({ "id": u["id"], "username": u["username"], "email": u["email"], "display_name": u["name"], "role": u["role"], "registered_date": "2026-01-02 03:04:05" }))
                .collect();
            let mut out = json!({ "users": list, "total": list.len() });
            if !s.released {
                out["roles"] = json!([{ "id": "administrator", "name": "Administrator" }, { "id": "shop_manager", "name": "Shop manager" }, { "id": "subscriber", "name": "Subscriber" }]);
            }
            out
        }
        "create-user" => {
            if a["role"] == "administrator" && a["confirm_admin_role"] != true {
                return Err("Ask the user to confirm.".into());
            }
            if s.users.iter().any(|u| u["username"] == a["username"]) {
                return Err("Sorry, that username already exists!".into());
            }
            let id = s.new_id();
            let role = a["role"].as_str().unwrap_or("subscriber");
            s.users.push(json!({ "id": id, "username": a["username"], "email": a["email"], "name": a["username"], "role": role }));
            json!({ "id": id, "username": a["username"], "email": a["email"], "role": role })
        }
        "update-user" => {
            let i = s.user(&a["user_id"]).ok_or("User not found.")?;
            if a["user_id"] == 1 {
                return Err("You cannot change your own role.".into());
            }
            let before = s.users[i]["role"].clone();
            s.users[i]["role"] = a["role"].clone();
            s.log("update-user", a.clone(), json!({ "role": before }));
            json!({ "user_id": a["user_id"], "changed": ["role"] })
        }
        "delete-user" => {
            let i = s.user(&a["user_id"]).ok_or("User not found.")?;
            if s.user(&a["reassign"]).is_none() || a["reassign"] == a["user_id"] {
                return Err("Choose a different, existing user to receive the content.".into());
            }
            s.users.remove(i);
            json!({ "user_id": a["user_id"], "reassign": a["reassign"], "deleted": true })
        }
        "send-password-reset" => {
            let i = s.user(&a["user_id"]).ok_or("User not found.")?;
            s.resets.push(a["user_id"].as_i64().unwrap());
            json!({ "user_id": a["user_id"], "sent": true, "email": s.users[i]["email"] })
        }
        "get-comments" => {
            let want = match a["status"].as_str().unwrap_or("approve") {
                "approve" => "approved",
                other => other,
            };
            let list: Vec<_> = s
                .comments
                .iter()
                .filter(|c| c["status"] == want)
                .map(|c| {
                    let mut c = c.clone();
                    c["author_email"] = c["email"].take();
                    c["status"] = json!(match c["status"].as_str().unwrap() {
                        "hold" => "unapproved",
                        other => other,
                    });
                    c
                })
                .collect();
            json!({ "comments": list, "total": list.len(), "returned": list.len() })
        }
        "moderate-comment" => {
            let id = &a["comment_ids"][0];
            let status = match a["action"].as_str().unwrap() {
                "approve" => "approved",
                "unapprove" => "hold",
                other => other,
            };
            let found = s.comments.iter_mut().find(|c| c["id"] == *id);
            let success = found.is_some();
            if let Some(c) = found {
                c["status"] = status.into();
            }
            json!({ "action": a["action"], "results": [{ "id": id, "success": success }], "updated": success as i32 })
        }
        "reply-to-comment" => {
            let parent = s
                .comments
                .iter()
                .find(|c| c["id"] == a["comment_id"])
                .cloned()
                .ok_or("Comment not found.")?;
            let id = s.new_id();
            s.comments.push(json!({ "id": id, "post_id": parent["post_id"], "post_title": parent["post_title"], "author": "admin", "email": "admin@example.com", "content": a["content"], "date": "2026-10-28 11:00:00", "status": "approved", "parent": parent["id"] }));
            json!({ "comment_id": id, "parent_id": parent["id"], "post_id": parent["post_id"], "status": "approved" })
        }
        "create-login-link" => {
            let link = s.login_link.clone().unwrap_or_else(|| {
                format!("{}/wp-login.php?action=cm_login_link&token=cmll_x", s.base)
            });
            json!({ "url": link, "expires_in": 60 })
        }
        "get-features" => {
            json!({ "count": s.features.len(), "features": s.features, "locked": s.locked })
        }
        "update-features" => {
            let mut undo = serde_json::Map::new();
            for (k, v) in a["features"].as_object().unwrap() {
                if s.locked.contains(k) {
                    return Err(format!("{k} can't be changed over MCP."));
                }
                undo.insert(
                    k.clone(),
                    s.features.get(k).cloned().unwrap_or(json!(false)),
                );
                s.features.insert(k.clone(), v.clone());
            }
            s.log("update-features", a.clone(), json!({ "features": undo }));
            json!({ "updated": a["features"] })
        }
        "get-settings-schema" => json!({ "summary": {}, "unplaced": [], "tabs": [
            { "key": "security", "label": "Security", "subtabs": [{ "key": "s", "label": "Protection", "fields": [
                { "name": "enable_maintenance_mode", "section": "Site", "label": "Maintenance Mode", "control": "checkbox", "write_with": "update-features", "locked": true },
            ] }] },
            { "key": "performance", "label": "Performance", "subtabs": [{ "key": "m", "label": "Media", "fields": [
                { "name": "enable_svg_support", "section": "Media", "label": "SVG Support", "description": "Upload SVG files.", "control": "checkbox", "write_with": "update-features" },
                { "name": "limit_post_revisions", "section": "Heartbeat", "label": "Limit Post Revisions", "control": "select", "enum": ["default", "disable", "1", 2], "default": "default", "hq_editable": true, "write_with": "update-settings" },
                { "name": "auto_resize_quality", "section": "Media", "label": "Image Quality (%)", "control": "number", "min": 1, "max": 100, "step": 1, "default": 82, "hq_editable": true, "write_with": "update-settings" },
                { "name": "cm_api_key", "section": "Media", "label": "Key", "control": "password", "secret": true, "hq_editable": true },
            ] }] },
        ] }),
        "get-settings" => {
            let mut out = serde_json::Map::new();
            for n in a["names"].as_array().unwrap() {
                let n = n.as_str().unwrap();
                out.insert(n.into(), s.settings.get(n).cloned().unwrap_or_default());
            }
            json!({ "settings": out, "secrets": {} })
        }
        "update-settings" => {
            let mut undo = serde_json::Map::new();
            for (k, v) in a["settings"].as_object().unwrap() {
                undo.insert(k.clone(), s.settings.get(k).cloned().unwrap_or_default());
                s.settings.insert(k.clone(), v.clone());
            }
            s.log("update-settings", a.clone(), json!({ "settings": undo }));
            json!({ "updated": a["settings"] })
        }
        "list-ai-activity" => {
            let tool = a["tool"].as_str().unwrap_or_default();
            let rows: Vec<_> = s
                .activity
                .iter()
                .filter(|r| tool.is_empty() || r["tool"] == tool)
                .take(a["per_page"].as_u64().unwrap_or(20) as usize)
                .cloned()
                .collect();
            json!({ "total": s.activity.len(), "page": 1, "per_page": 25, "rows": rows })
        }
        "undo-operation" => {
            let i = s
                .activity
                .iter()
                .position(|r| r["id"] == a["id"] && r["can_undo"] == true)
                .ok_or("Nothing to undo.")?;
            let row = s.activity[i].clone();
            for (k, v) in row["undo"]["features"].as_object().into_iter().flatten() {
                s.features.insert(k.clone(), v.clone());
            }
            if let Some(l) = row["undo"].get("link") {
                s.links.insert(0, l.clone());
            }
            if let Some(t) = row["undo"]["task"].as_array() {
                let word = |i: usize| t[i].as_str().unwrap().to_string();
                let (hook, args, schedule) = (word(0), word(2), word(3));
                s.tasks.push(Task {
                    hook,
                    at: t[1].as_i64().unwrap(),
                    args,
                    schedule,
                });
            }
            for (k, v) in row["undo"]["settings"].as_object().into_iter().flatten() {
                s.settings.insert(k.clone(), v.clone());
            }
            for (k, v) in row["undo"]["fields"].as_object().into_iter().flatten() {
                for f in s.acf[0]["fields"].as_array_mut().unwrap() {
                    if f["key"] == *k {
                        f["value"] = v.clone();
                    }
                }
            }
            s.activity[i]["status"] = "undone".into();
            s.activity[i]["can_undo"] = false.into();
            json!({ "undone": a["id"], "tool": row["tool"] })
        }
        "list-pending-approvals" => {
            let base = s.base.clone();
            let list: Vec<_> = s
                .approvals
                .iter()
                .map(|x| {
                    let mut x = x.clone();
                    x["approve_url"] =
                        format!("{base}{}", x["approve_url"].as_str().unwrap()).into();
                    x
                })
                .collect();
            json!({ "count": list.len(), "approvals": list })
        }
        _ => unreachable!("not a people tool: {name}"),
    })
}

/// Core REST `/wp/v2/users` and `/wp/v2/comments`.
fn rest_people(
    s: &mut State,
    base: &str,
    id: Option<i64>,
    method: &str,
    q: &HashMap<String, String>,
    body: &serde_json::Value,
) -> Response {
    let refuse = |code: &str, message: &str| {
        (
            StatusCode::BAD_REQUEST,
            Json(json!({ "code": code, "message": message })),
        )
            .into_response()
    };
    let rest_user = |u: &serde_json::Value| json!({ "id": u["id"], "username": u["username"], "email": u["email"], "name": u["name"], "roles": [u["role"]], "registered_date": "2026-01-02T03:04:05+00:00" });
    let rest_comment = |c: &serde_json::Value| {
        json!({
            "id": c["id"], "post": c["post_id"], "parent": c["parent"], "author_name": c["author"], "author_email": c["email"],
            "content": { "raw": c["content"], "rendered": format!("<p>{}</p>", c["content"].as_str().unwrap_or_default()) },
            "date": c["date"].as_str().unwrap_or_default().replacen(' ', "T", 1), "status": c["status"],
            "_embedded": { "up": [{ "id": c["post_id"], "title": { "rendered": c["post_title"] } }] },
        })
    };
    let with_total = |list: Vec<serde_json::Value>| {
        let mut r = Json(&list).into_response();
        r.headers_mut()
            .insert("x-wp-total", list.len().to_string().parse().unwrap());
        r
    };
    match (base, id, method) {
        ("users", None, "GET") => with_total(s.users.iter().map(rest_user).collect()),
        ("users", None, "POST") => {
            if body["password"].as_str().is_none_or(|p| p.len() < 20) {
                return refuse(
                    "rest_missing_callback_param",
                    "Missing parameter(s): password",
                );
            }
            let id = s.new_id();
            let role = body["roles"][0].as_str().unwrap_or("subscriber");
            let u = json!({ "id": id, "username": body["username"], "email": body["email"], "name": body["username"], "role": role });
            s.users.push(u.clone());
            (StatusCode::CREATED, Json(rest_user(&u))).into_response()
        }
        ("users", Some(id), m) => {
            let Some(i) = s.user(&json!(id)) else {
                return refuse("rest_user_invalid_id", "Invalid user ID.");
            };
            if m == "DELETE" {
                if q.get("force").map(String::as_str) != Some("true")
                    || q.get("reassign")
                        .and_then(|r| s.user(&json!(r.parse::<i64>().ok()?)))
                        .is_none()
                {
                    return refuse(
                        "rest_user_invalid_reassign",
                        "Invalid user ID for reassignment.",
                    );
                }
                let u = s.users.remove(i);
                return Json(json!({ "deleted": true, "previous": rest_user(&u) })).into_response();
            }
            if let Some(r) = body["roles"][0].as_str() {
                s.users[i]["role"] = r.into();
            }
            Json(rest_user(&s.users[i])).into_response()
        }
        ("comments", None, "GET") => {
            let want = q.get("status").map_or("approved", String::as_str);
            with_total(
                s.comments
                    .iter()
                    .filter(|c| c["status"] == want)
                    .map(rest_comment)
                    .collect(),
            )
        }
        ("comments", None, "POST") => {
            let id = s.new_id();
            let c = json!({ "id": id, "post_id": body["post"], "post_title": "Hello world", "author": "admin", "email": "admin@example.com", "content": body["content"], "date": "2026-10-28 11:00:00", "status": "approved", "parent": body["parent"] });
            s.comments.push(c.clone());
            (StatusCode::CREATED, Json(rest_comment(&c))).into_response()
        }
        ("comments", Some(id), m) => {
            let Some(c) = s.comments.iter_mut().find(|c| c["id"] == id) else {
                return refuse("rest_comment_invalid_id", "Invalid comment ID.");
            };
            c["status"] = match m {
                "DELETE" => json!("trash"),
                _ => body["status"].clone(),
            };
            let c = c.clone();
            Json(rest_comment(&c)).into_response()
        }
        _ => refuse("rest_no_route", "No route was found."),
    }
}
