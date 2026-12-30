// SPDX-License-Identifier: GPL-3.0-or-later
//! WP Sites HQ core.

pub mod activity;
pub mod agents;
pub mod alerts;
pub mod backup;
pub mod blocks;
pub mod business;
pub mod changes;
pub mod channels;
pub mod check;
pub mod connect;
pub mod content;
pub mod control;
pub mod fleet;
pub mod history;
pub mod icons;
pub mod ipc;
pub mod lock;
pub mod media;
pub mod monitor;
pub mod net;
pub mod oauth;
pub mod onboarding;
pub mod packages;
pub mod paths;
pub mod people;
pub mod pictures;
pub mod report;
pub mod report_schedule;
pub mod rules;
pub mod safe_update;
pub mod security;
pub mod seo;
pub mod shop;
pub mod site_tools;
pub mod sites;
pub mod store;
pub mod surroundings;
#[cfg(test)]
mod testsite;
pub mod vault;
pub mod wporg;

pub use keyring_core::CredentialStore;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::{Notify, RwLock, broadcast, oneshot};

/// Version of the core, shared by the app and the CLI.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error(transparent)]
    Lock(#[from] lock::LockError),
    #[error(transparent)]
    Store(#[from] store::StoreError),
    #[error("couldn't set up the data folder: {0}")]
    Io(#[from] std::io::Error),
    #[error("{0}")]
    TakeOver(String),
}

/// What changed, for the window to reload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Changed {
    /// Added, removed, checked or edited.
    Sites,
    /// What a site runs: plugins, themes, updates.
    Inventory,
    /// A job started, moved on or finished, or an agent proposed one.
    Jobs,
    /// A row was added to WP Sites HQ's activity log.
    Activity,
    /// A site's security scan finished.
    Security,
    /// Home pages were loaded, or a domain or PageSpeed result came in.
    Monitors,
    /// An alert opened, changed or is over, or a window may tell what waited.
    Alerts,
    /// A place alerts are sent to was changed, or something was sent there.
    Channels,
    /// A backup began, moved on or ended.
    Backups,
    /// A report's schedule was changed, or a scheduled report was made, moved on or sent.
    Reports,
    /// The app was started again: bring its window forward.
    Show,
}

impl Changed {
    /// The window event name.
    pub fn event(self) -> &'static str {
        match self {
            Changed::Sites => "sites-changed",
            Changed::Inventory => "inventory-changed",
            Changed::Jobs => "jobs-changed",
            Changed::Activity => "activity-changed",
            Changed::Security => "security-changed",
            Changed::Monitors => "monitors-changed",
            Changed::Alerts => "alerts-changed",
            Changed::Channels => "channels-changed",
            Changed::Backups => "backups-changed",
            Changed::Reports => "reports-changed",
            Changed::Show => "app-show",
        }
    }
}

#[derive(Clone)]
pub struct Options {
    /// Started by `wpshq core` (or by the CLI for itself), not by the app.
    /// Only a headless core stops when asked over the socket.
    pub headless: bool,
    /// Where the master key lives, or why there is none. Read on first use,
    /// so a core that never touches a secret never touches the keychain.
    pub keychain: Result<Arc<CredentialStore>, String>,
    pub feeds: security::Feeds,
    /// How long to wait before each new try of a home page that didn't load.
    pub retry_after: [Duration; 2],
    /// The same for a page that doesn't answer right after a change to the site.
    pub page_retry_after: [Duration; 2],
    /// What update rules read the time from.
    pub clock: rules::Clock,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            headless: false,
            keychain: Err("no system keychain was given to the core".into()),
            feeds: security::Feeds::default(),
            retry_after: if cfg!(test) {
                [Duration::from_millis(20); 2]
            } else {
                [Duration::from_secs(20), Duration::from_secs(40)]
            },
            page_retry_after: if cfg!(test) {
                [Duration::from_millis(20); 2]
            } else {
                [Duration::from_secs(10), Duration::from_secs(20)]
            },
            clock: rules::Clock::default(),
        }
    }
}

/// One site grant's refresh runs at a time.
type RefreshLock = Arc<tokio::sync::Mutex<()>>;

/// The one core for a data folder: owns the lock, the database and the socket.
pub struct Core {
    pub home: PathBuf,
    pub store: Mutex<store::Store>,
    pub headless: bool,
    /// Token refreshes sent to sites since start.
    pub refreshes: AtomicU64,
    /// When an AI app (or the CLI) last asked the core for something, unix seconds; 0 for never.
    pub agent_seen: AtomicU64,
    keychain: Result<Arc<CredentialStore>, String>,
    vault: Mutex<Option<Arc<vault::Vault>>>,
    http: reqwest::Client,
    /// Loads home pages for monitoring, and keeps their certificates.
    probe: reqwest::Client,
    feeds: security::Feeds,
    retry_after: [Duration; 2],
    page_retry_after: [Duration; 2],
    clock: rules::Clock,
    /// When the queue last looked at the clock.
    looked_at: AtomicI64,
    /// The sites each job is changing now.
    running: Mutex<HashMap<i64, fleet::Running>>,
    watch: Arc<Mutex<monitor::Watch>>,
    /// One check of a site's home page at a time; others wait for its answer.
    check_locks: Mutex<HashMap<i64, RefreshLock>>,
    /// How much each site was up, counted at its newest check.
    shares: Mutex<monitor::Counted>,
    /// One question whether this computer is online at a time.
    asking: tokio::sync::Mutex<()>,
    limits: net::Limits,
    refresh_locks: Mutex<HashMap<(i64, connect::Grant), RefreshLock>>,
    /// One job at a time changes a site, so one job's safe-update check never sees another's.
    site_locks: Mutex<HashMap<i64, RefreshLock>>,
    sign_in: Mutex<Option<oneshot::Sender<()>>>,
    /// The last connection check, running or done.
    checking: Mutex<Option<check::Kept>>,
    changed: broadcast::Sender<Changed>,
    /// Rounds over many sites under way; each brings the alerts up to date at its end.
    batches: AtomicUsize,
    /// The first rounds after `start_background` still to finish, before anything is told.
    starting: AtomicUsize,
    /// Something may wait to be sent to a channel.
    outbox: Arc<Notify>,
    /// One round of sending at a time.
    sending: tokio::sync::Mutex<()>,
    /// A message couldn't leave because nothing on the internet answered.
    cut_off: AtomicBool,
    backups: backup::Backups,
    reports: report_schedule::Making,
    pictures: pictures::Pictures,
    /// What the Site tools page was shown, so a change is made to that and nothing else.
    listed: Mutex<site_tools::Listed>,
    /// The Telegram bot whose chat is being chosen.
    telegram: Mutex<Option<channels::telegram::Setup>>,
    shutdown: Notify,
    /// Site work holds a read guard; `finish` takes the write guard.
    work: RwLock<()>,
    socket: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// One WordPress.org icon lookup at a time.
    wporg: tokio::sync::Mutex<()>,
    // Declared last so it is released after everything else.
    _lock: lock::CoreLock,
}

impl Core {
    /// Take the lock, open the database, then start answering on the socket.
    /// Needs a Tokio runtime.
    pub async fn start(home: &Path, opts: Options) -> Result<Arc<Self>, CoreError> {
        paths::ensure_private_dir(home)?;
        let home = home.canonicalize()?;
        let lock = lock::CoreLock::acquire(&home)?;
        let store = store::Store::open(&paths::database(&home))?;
        let http = net::client().map_err(std::io::Error::other)?;
        let probe = net::probe().map_err(std::io::Error::other)?;
        let core = Arc::new(Self {
            home,
            store: Mutex::new(store),
            headless: opts.headless,
            refreshes: AtomicU64::new(0),
            agent_seen: AtomicU64::new(0),
            keychain: opts.keychain.clone(),
            vault: Mutex::new(None),
            http,
            probe,
            feeds: opts.feeds.clone(),
            retry_after: opts.retry_after,
            page_retry_after: opts.page_retry_after,
            clock: opts.clock.clone(),
            looked_at: AtomicI64::new(0),
            running: Mutex::new(HashMap::new()),
            watch: Default::default(),
            check_locks: Mutex::new(HashMap::new()),
            shares: Mutex::default(),
            asking: tokio::sync::Mutex::new(()),
            limits: net::Limits::default(),
            refresh_locks: Mutex::new(HashMap::new()),
            site_locks: Mutex::new(HashMap::new()),
            sign_in: Mutex::new(None),
            checking: Mutex::new(None),
            changed: broadcast::channel(16).0,
            batches: AtomicUsize::new(0),
            starting: AtomicUsize::new(0),
            outbox: Default::default(),
            sending: tokio::sync::Mutex::new(()),
            cut_off: AtomicBool::new(false),
            backups: Default::default(),
            reports: Default::default(),
            pictures: Default::default(),
            listed: Default::default(),
            telegram: Mutex::new(None),
            shutdown: Notify::new(),
            work: RwLock::new(()),
            socket: Mutex::new(None),
            wporg: tokio::sync::Mutex::new(()),
            _lock: lock,
        });
        core.load_folders();
        let socket = ipc::bind(&core.home, Arc::downgrade(&core)).await?;
        *core.socket.lock().unwrap() = Some(socket);
        Ok(core)
    }

    /// Start, or ask a running headless core to finish its work and exit,
    /// then start. A running app is never stopped: its error is returned.
    pub async fn start_or_take_over(home: &Path, opts: Options) -> Result<Arc<Self>, CoreError> {
        match Self::start(home, opts.clone()).await {
            Err(CoreError::Lock(lock::LockError::AlreadyRunning { .. })) => {}
            other => return other,
        }
        ipc::call(home, "core.shutdown", serde_json::Value::Null)
            .await
            .map_err(|e| CoreError::TakeOver(e.to_string()))?;
        // The headless core finishes in-flight site work before it lets go.
        for _ in 0..300 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            match Self::start(home, opts.clone()).await {
                Err(CoreError::Lock(lock::LockError::AlreadyRunning { .. })) => continue,
                other => return other,
            }
        }
        Err(CoreError::TakeOver(
            "The WP Sites HQ core running in the background didn't stop in time. Try again.".into(),
        ))
    }

    /// Resolves when a socket client asked this (headless) core to stop.
    pub async fn shutdown_requested(&self) {
        self.shutdown.notified().await;
    }

    /// Wait for in-flight site work to finish and refuse new work.
    pub async fn finish(&self) {
        self.end_pictures();
        std::mem::forget(self.work.write().await);
    }

    /// Like `finish`, but only when no site work is running now: `None` while
    /// something runs. Dropping the guard lets work start again.
    pub fn try_finish(&self) -> Option<tokio::sync::RwLockWriteGuard<'_, ()>> {
        let work = self.work.try_write().ok();
        work.filter(|_| !self.backups_move() && !self.restore_runs())
    }

    /// Hold while doing site work, so `finish` waits for it.
    pub(crate) async fn working(&self) -> tokio::sync::RwLockReadGuard<'_, ()> {
        self.work.read().await
    }

    /// Fires after sites, their inventory or a job change.
    pub fn subscribe(&self) -> broadcast::Receiver<Changed> {
        self.changed.subscribe()
    }

    pub(crate) fn request_shutdown(&self) {
        self.shutdown.notify_one();
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        self.end_pictures();
        if let Some(socket) = self.socket.get_mut().unwrap().take() {
            socket.abort();
        }
    }
}
