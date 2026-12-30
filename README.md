# WP Sites HQ

Every WordPress site you run, in one app on your computer. Free, open source,
nothing to host.

Updates, plugins, themes, content, people, monitoring, backups, client reports and AI
agents for 3 to 300 WordPress sites, from one desktop app on macOS, Windows and
Linux. No account, no cloud, no per-site price: your list of sites and their sign-ins stay
on your computer ([privacy](PRIVACY.md)).

Website: [wpsiteshq.com](https://wpsiteshq.com). Status: 0.7.2 beta.

![The Overview: what needs you across every site](docs/images/overview.webp)

<p>
  <img src="docs/images/sites.webp" alt="Sites: every site with its status, WordPress version and connection" width="49%">
  <img src="docs/images/updates.webp" alt="Updates: every waiting update across the sites, reviewed before it runs" width="49%">
</p>

## Install

Download the installer for your computer (macOS, Windows, Linux) from the
[latest release](https://github.com/joychetry/wp-sites-hq/releases/latest).
To update a site, back it up and go back to an earlier version, it also needs the free
[WP Sites HQ plugin](https://github.com/joychetry/wp-sites-hq-plugin/releases/latest).
The builds aren't code-signed yet, so macOS and Windows warn you the first time;
[the install guide](docs/install.md) shows the one-time steps (macOS Open
Anyway, Windows SmartScreen, Linux AppImage, .deb and .rpm). The app updates
itself from GitHub Releases, and checks each update's signature first.

### macOS says Apple could not verify WP Sites HQ

The macOS build is ad-hoc signed, not signed by an Apple-registered developer,
so the first open is blocked once. To open it:

1. Drag **WP Sites HQ** from the `.dmg` into **Applications** and open it.
   When macOS says it could not verify the app, click **Done**.
2. Open **System Settings > Privacy & Security**, scroll down to **Security**
   and click **Open Anyway** next to "WP Sites HQ was blocked". Confirm with
   your password or Touch ID.

If macOS instead says "WP Sites HQ is damaged and can't be opened" (older
builds, or a download that lost its signature), the app isn't damaged. Click
**Cancel** (not "Move to Bin"), then run this in **Terminal** and open it again:

```bash
xattr -cr "/Applications/WP Sites HQ.app"
```

This removes the "downloaded from the internet" mark macOS put on the app.
If it still won't open, run
`codesign -dv "/Applications/WP Sites HQ.app" 2>&1 | head -5` and include
what it prints in an [issue](https://github.com/joychetry/wp-sites-hq/issues).

Your sites need WordPress 7.1 or newer. With the WP Sites HQ plugin a site can be updated, rolled
back and backed up. [Classic Monks](https://classicmonks.com) adds its features and settings, and Classic
Monks Pro adds Site tools and Store. A site without a plugin connects in Basic mode (an application
password) with fewer tools.

The first start takes you through one site: it finds out how to connect, reads it
once and shows what needs you. No site to hand? Look around with demo sites, which
are made up and send nothing. Coming from another tool? Import your list from a CSV
file or a MainWP export. When a site doesn't connect, **Find out why** goes through each step and says what
to do.

Documentation: [docs/site](docs/site/src/introduction.md) (build it with `mdbook serve docs/site`).

## Build from source

- `crates/core`: store, vault, network, core lock, local socket, sites (OAuth and Basic mode)
- `crates/cli`: the `wpshq` command (`wpshq doctor`, `wpshq core`, `wpshq status`, `wpshq run`, `wpshq mcp`)
- `crates/app`: the desktop app (Tauri 2)
- `crates/report`: the pages of a client report, as a PDF and a web page
- `ui/`: the app's web UI (React + TypeScript)

```sh
scripts/sidecar.sh               # once after cloning: the app needs the wpshq command beside it
cargo test --workspace
(cd ui && npm ci && npm test)
cargo run -p monks-cli -- doctor https://example.com
ui/node_modules/.bin/tauri dev   # the app, from the repo root
scripts/bundle.sh                # installers for this computer, in target/release/bundle
```

Linux needs the WebKitGTK 4.1 development packages for the app. See
[CONTRIBUTING.md](CONTRIBUTING.md) for the checks every change passes.

## AI apps (`wpshq mcp`)

`wpshq mcp` is an MCP server on stdio for Claude Code, Claude Desktop, Cursor
and VS Code. It reaches every site through the running app (or starts a core
without a window), always as an agent:

```sh
claude mcp add wp-sites-hq -- wpshq mcp
```

or in an MCP config file: `{"mcpServers": {"wp-sites-hq": {"command": "wpshq", "args": ["mcp"]}}}`.

Five tools: `sites_list`, `site_describe`, `run_ability`, `plan_changes`,
`plan_status`. Agents read every site that is connected through a plugin. Tools that other plugins add run
with the agents' own sign-in, also to read. A change on one site needs AI agent
access for that site (turned on in the app, under AI), and the site asks you first when it replaces or deletes
something. Updates and rollbacks, on one site or many, and changes on many sites become a plan that runs only
after you confirm it in the app; no tool can confirm it. Agents can't back up or restore a site.
[More about it](docs/site/src/ai.md).

Building on Linux: [docs/dev-linux.md](docs/dev-linux.md).

## Safety and monitoring

- **Safe updates.** Each site's home page, and up to five pages you pick, are loaded
  before and after every plugin, theme and WordPress update, by the site itself and
  from your computer. A plugin or theme that breaks one is put back and the page is
  loaded again before the job says "Rolled back". WordPress itself can't be put back;
  the job says what broke and stops the other WordPress updates.
- **Pictures before and after.** Your own Chrome, Edge, Chromium or Brave takes a picture of the same
  pages around an update, and the app says which sites look different. You compare them and decide.
- **Security.** Once a day each site's WordPress, plugins and themes are looked up
  in [WPVulnerability](https://www.wpvulnerability.net) (free, no key).
  WordPress counts as one problem on each site, with the full list a click away. The same
  answers show plugins WordPress.org closed or nobody released for two years.
  On sites with a current plugin, files are compared with WordPress.org's checksums.
- **Monitoring.** Every 5 minutes each home page is loaded (up or down, how fast,
  certificate expiry); domains are looked up over RDAP once a day; Google
  PageSpeed runs on request for public sites (no key, so Google's shared daily
  limit applies). A site is down only after three failed tries in about a minute;
  401, 403 and 429 are up with a note, and nothing counts while this computer is
  offline. Closing the window keeps WP Sites HQ in the tray, still checking. Settings can start it with
  this computer (off by default).
- **Update rules.** Ignore an update, let new versions wait up to 30 days, or let updates run only between the
  hours you choose.
- **Backups.** A site's files and database, copied to this computer and encrypted. The
  next one stores only what is new. That is read back from the disk each time, and
  each backup says what isn't in it. You can leave out file types and folders. On a schedule if you like, and before an update. You decide how many are
  kept. **Restore** puts a site back as it was, with 24 hours to undo it. That works for a site that is down or
  empty too, and for a network of sites ([the guide](docs/site/src/backups.md)).
- **Alerts.** The bell lists what needs you until it is fixed: a site that is down, a known
  vulnerability, a certificate or domain close to its end, a site to sign in to
  again, an update that broke a page, a missed update window, backups that fail, a report that waits for you.
  Each is told with a desktop notice while the app runs. Settings turns each kind on or off, and can send
  the same alerts by email, Slack, Discord or Telegram.

## Content and business

- **Content.** Schedule entries, edit custom fields, put an earlier version back,
  bring entries back from the trash, change many entries at once, and publish one
  post on several sites in one job. Ctrl K searches every site's posts and pages,
  plus your sites, plugins, themes and clients.
- **Plugins and themes.** Install one from WordPress.org, from a zip on your computer (the site needs a
  current plugin for that), or a saved bundle of plugins in one go.
- **Media, users and comments.** Upload, replace and describe files, add and change users, and answer or
  approve comments.
- **Clients and costs.** Give sites to clients, track what each site costs you and
  what clients pay, and export or import the whole list (JSON or CSV, never
  passwords).
- **Store.** A WooCommerce site's revenue, orders and low stock, and its products'
  prices and stock, changed as a job (Classic Monks Pro).
- **Site tools.** Broken links, failed emails, scheduled tasks and code snippets from
  every site with Classic Monks Pro, in one place: replace a link and undo it, send
  an email again, run or delete a task.
- **Reports.** Classic Monks' own reports per site, on the Classic Monks page (pages not found, searches,
  unused media, logins, two-factor), and a monthly report per client: a PDF and
  a web page with uptime, speed, updates, security, posts, shop sales and searches,
  in plain sentences. See the pages before you save, choose what is in them, add
  your own words, and use your logo, name and colour (or a client's own). Have one made
  each month, look at it, and send it from your own email; after the first one it can go
  by itself, but never twice and never with something missing.
- **Search numbers, off by default.** Google Search Console through your own Google
  OAuth client (read-only, stored encrypted), and AgentedSEO on sites that have
  it. Turn either on in Settings.

## More

- [Changelog](CHANGELOG.md)
- [Contributing](CONTRIBUTING.md)
- [Security](SECURITY.md): report problems privately
- [Privacy](PRIVACY.md)

## Licence

GPL-3.0-or-later. See `LICENSE`. Copyright (C) 2026 GoodMonks Solutions.
