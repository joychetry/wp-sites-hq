# Changelog

All notable changes to WP Sites HQ. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org).

## [Unreleased]

Backups you can restore, safer updates, alerts that reach you, and new client reports. If you come from 0.7.2: your sites, settings and history stay, and update the WP Sites HQ plugin on your sites too, for backups and for putting a theme back.

### New

**Backups**
- **Back up a site** to this computer, its files and its database, encrypted. Start one under **Backups**; the next one stores only what is new. **Continue** takes up one that stopped. It needs the WP Sites HQ plugin on the site.
- **Restore a backup:** the whole site, only its files, or only its database. The app first says what is new on the site since, such as orders and comments, and names the administrators who come back or go. It starts only after you type the site's name. Visitors see a maintenance page only while the site is switched.
- **Undo a restore** within 24 hours. If a restore stops on the way, the app reminds you at every start: continue, or put everything back.
- **What the site keeps in its caches goes too.** After a restore, and after undoing one, old settings and people who were removed don't come back from an object cache such as Redis. If the site's cache couldn't be cleared, the app says so and what to do.
- **Restore a site that is down or empty.** The app makes one file for you to put on it, and says where it goes. That also works for a site that isn't in the app any more. **Networks of sites** can be restored as a whole.
- **Leave files out of backups**, by the end of their name or by folder, for all sites or for one. `.zip` files stay out unless you change that. A backup says how many files it doesn't have and how large they are, and a restore says before it begins how many of them won't come back, with their names. It never deletes or replaces a file on the site that was left out. A file beside it that only keeps visitors out stays too. If the app doesn't know that file, or the backup has the folder without it, it goes, and the restore names the folder that may now be open to everybody.
- **On a schedule**, every day or every week. One that was missed while this computer was off is made once, when it is back. You decide how many are kept, and the app says how many will go before it deletes more than now.
- **Before an update**, when there is none of the last 24 hours, always, or never. If that backup fails, the site isn't updated, unless you choose to continue without one.
- **When a site answers with an error**, the app says which one, with its number: a broken plugin or file, no answer in time, maintenance, or a request that is too large. It names a firewall only when there is one, and shows PHP's own error if the site does.
- What is new in a backup is read back from the disk before it is called complete. Each names what isn't in it and why.
- **Recovery key.** The first backup makes one. Save it outside this computer: if the computer is lost, only that key opens your backups. With it another computer can open the backup folder, and [Restore by hand](https://github.com/joychetry/wp-sites-hq/blob/main/docs/restore-by-hand.md) says how to get a site back without the app.
- Choose the backup folder, or move it to another disk.
- After a restore of the database everybody logs in to WordPress again, with the passwords of the backup. A connection or an Application Password you ended since stays ended.

**Safer updates**
- **More pages are checked.** Under Sites, add up to five pages to check on each site, such as the shop. They are loaded before and after every plugin, theme and WordPress update. If one breaks, the plugin or theme is put back, and it is called rolled back only after the page was loaded again and works. Putting a theme back needs a current plugin on the site.
- **WordPress updates** run after a site's plugins and themes, one site at a time. If one breaks a site, the WordPress updates not yet started are not run. WordPress itself can't be put back; the app says what broke and can turn off the plugin behind it.
- **Pictures before and after an update.** Your own Chrome, Edge, Chromium or Brave takes a picture of each checked page, and the app says "Looks the same", "Small changes" or "Looks different" for each site. **Compare** shows both. The app never undoes an update because of a picture. They stay on this computer for 30 days, 500 MB at most, and Settings can turn them off or delete them.
- **Update rules.** Ignore one version or every version of a plugin or theme; WordPress one version at a time. Let new versions wait up to 30 days, except those that fix a known vulnerability. Let updates run only between the hours and on the days you choose. Set them in Settings for every site, or for one site under Sites.
- Updates says how many updates your rules hold, and **Show** lists them with the reason. They are left out of every count and every "Update" button. Outside your hours, updates are queued and start by themselves when the window opens, if WP Sites HQ is running. The app says when WordPress itself automatically updates something you hold back, and can turn that off for a plugin.
- **What's new** on each update: what changed between your version and the offered one, in the maker's own words, from WordPress.org.
- **Roll back a theme** to the version from before its last update, under Themes.
- If WP Sites HQ closes during a job, the next start says which changes were never sent, and looks at the site to say what a half-finished one left behind.

**Alerts**
- **The bell** at the top lists what needs you until it is fixed: a site that is down, a known vulnerability, a certificate or domain close to its end, a site that needs a new sign-in, an update that broke a page, a backup that failed, a report that waits. Each has a button to the place that fixes it.
- Each is told with a desktop notice, and new ones found together share one. A certificate is told at 14 days, 3 days and when it has ended; a domain at 30 days, 7 days and when it has ended. The first start after this update tells everything already open in one notice. **Notices** in Settings has a switch for each kind, and a test.
- **By email, Slack, Discord or Telegram** too, under **Alerts elsewhere** in Settings: your own mail server, a channel, or a Telegram bot of your own, and the kinds you choose for each. They leave from this computer, straight to your service, so only while it is on and WP Sites HQ runs. One that can't get out is tried again for a day. Passwords, webhook addresses and bot tokens are encrypted on this computer, are never shown again and are not in exports.
- **Start WP Sites HQ with this computer:** a switch in Settings, off by default. It starts in the tray without its window and begins checking.

**Client reports**
- **New from the ground up.** Pick a month and a client, and see the pages exactly as they will be saved: a summary in plain sentences, the month in figures, then each site with uptime by day, speed, updates, security, what was published, shop sales and Google searches. Choose what is in it, write a note and what you suggest next, and save a PDF and the same report as a web page.
- Logo, name, colour and contact line are set on the report itself, for every report or for one client.
- The PDFs can be searched, copied from and read with a screen reader, on A4 or US Letter.
- **Past reports** lists every report you saved. Make one again and it says which numbers have changed since.
- **A report every month.** Choose a day for a client, and last month's report is made then and waits under **To review**. See the very file that will be sent, and send it from your own mail account. After you have reviewed and sent one, the next ones can go by themselves. One with something missing waits for you and says what. A client gets a month's report once.

**Site tools**, for sites with Classic Monks Pro
- Broken links, emails, scheduled tasks and code snippets from every site, in one place.
- Replace a broken link and undo it, send a failed email again, run or delete a scheduled task. Snippets are listed and open in the site's Code Manager.

**Getting started**
- **First steps.** A new installation takes you through one site: it finds the way to connect that fits, reads the site for the first time, and shows what needs you. Every step can be skipped. A short setup list on Overview has the rest.
- **Demo sites.** Look around with five made-up sites. They are never saved and send nothing anywhere.
- **Import a list of sites** from a CSV file or a MainWP export. Only addresses, names, tags and clients are read; you then sign in to each site.
- **Connection check.** When adding a site fails, **Find out why** tries each step a connection needs, says what to do and has the button for it. **Copy the report** is for your host or a bug report. It has the site's address and no passwords.
- **What's new in version 1**: one page, once, for people who update.

**This app's own updates**
- **A copy before an update.** The first start of a version that changes the database keeps a copy of it as it was, so you can [go back](https://github.com/joychetry/wp-sites-hq/blob/main/docs/install.md#the-copy-from-before-an-update-and-going-back). Without room for the copy nothing is changed, and the app says how much it needs.

### Changes
- **AI agents can no longer update or roll back a single site with only the site's approval.** `run_ability` and `wpshq run` used to allow it; those updates skipped the app's checks. Updates and rollbacks now always go through `plan_changes`, and a person confirms them in the app. Other changes on one site work as before.
- **AI apps can never back up or restore a site,** and can't see, schedule or send reports. They keep to your update rules and can't change them: `held` in their answers says which rule stops a change. Of pictures they read only the words.
- **A site is called down only after three failed checks in a row,** over about a minute. Until then it says "Checking again" beside its last known state, sends no notice and counts nowhere.
- When this computer is offline, checks pause: no site is marked down and no notice is sent. To tell the two apart, the app makes one small request to WordPress.org when a site doesn't answer and no other site has (see PRIVACY.md).
- A home page that answers 404, 410 or most other 4xx errors now counts as down, with the reason in words. 401, 403 and 429 count as up with a note: a firewall or password may be blocking the check.
- An update installs only the version you reviewed. If another one is offered by then, nothing is changed and the app says so.
- A site whose host blocks its calls to itself can be updated: its pages are checked from this computer only, and the result says so.
- On Security, **Show all** at WordPress itself opens the full list of its known vulnerabilities and says which version your site is offered, and how many known vulnerabilities that one still has. When you remove or update a plugin with one, it shows as gone at once instead of after the next scan.
- Reports say what was not measured. A day this computer was off is shown as "Not measured", an update that was rolled back is not counted as made, and a site with less than a day of checks gets no uptime percentage. Files that differ from WordPress.org's copies are told to you beside the pages, not to the client.
- Each day's uptime and each security problem are kept for 25 months, so a report can cover any month since. Raw checks are still removed after 62 days.
- Report branding moved from Settings to the report. What you set before is kept.
- With hundreds of sites the app no longer stands still while sites are checked. The monitoring list of 300 sites took 3.5 seconds to read and now takes a fraction of a second.
- The number beside Sites in the sidebar is how many need you, not how many there are. Every number there now means the same.
- The search box finds pages, actions and the cards of Settings by the words you would type, such as "restore", "dark mode" or "recovery key".
- One word for one thing: a plugin or theme goes back with **Roll back**, "username" is one word, and what stopped goes on with **Continue**.
- Monitoring marks a certificate from 14 days before its end (was 30) and as urgent from 3 (was 7), as the alerts do. Domains stay at 30 and 7. Those close to their end are also in the Overview's To do.
- In a window narrower than 1200 pixels the details of what you pick are under the list, and come into view when you pick something. The first window fits a 1280 by 720 screen.
- Opening WP Sites HQ while it already runs brings its window forward. When it can't start, the window says first what is wrong and what helps.
- When a site shows another page after you logged in, the app says so after half a minute, and **Open the page again** goes back to the one that connects it.
- `wpshq doctor <address>` now also checks WordPress, the REST API, the plugin and its sign-in page, and fails when the address isn't a WordPress site it can connect.
- The installers for macOS and Windows carry the app's own artwork. On Linux, software centres show a proper description, and searching for "WordPress" finds the app.

### Fixes
- When no site could be read, Updates said that everything was up to date and Comments that none are waiting. They now say they can't be read, and why. Users says the same, and Store asks you to sign in instead of to install WooCommerce.
- A site is no longer called clear when part of its security scan had no usable answer. Security names what is missing.
- A vulnerability list or domain registry that was busy, or answered with nothing, could make a known problem or date disappear. What was last known now stays until there is a real answer.
- Security offered an update for a site you aren't signed in to. It now asks you to sign in first.
- Overview, Sites, the sidebar and Monitoring could disagree about whether a site was down. They now show the same check.
- A site that went down before the app was closed was announced again at the next start.
- In reports, letters outside Western European ones became question marks. Names in any writing show as they are now.
- Leaving **Agent access** or Settings while a sign-in waited in the browser made the app forget that it waits. It now still waits when you come back, and says how the sign-in ended wherever you are.
- Closing the dialog of a sign-in by going to another site's ends the first one, so it can't finish unseen.
- In a dialog, Enter in a text box is its main button, and Escape asks before it throws away what you typed.
- **Close without changes** in the review of an entry for several sites threw the entry away. It asks first now.
- When something is turned off in Classic Monks on a site, the message now says that it is there, and on which site.
- Settings said that you have the newest version before it had looked for one.
- With the keyboard, focus could fall out of a dialog when its content changed, or be nowhere after a dialog closed.
- In windows between 900 and 1300 pixels wide, tables squeezed the name to a few letters. Long names, addresses and versions ran out of their cards, and on AI they pushed the switches of Agent access out of sight. At 200% zoom, Plugins and Updates could scroll the whole page sideways.
- `wpshq doctor` no longer changes the database of an older version that may be running.
- With the AppImage, a browser or file manager opened from the app got the app's own library and theme settings, and could look wrong or not start. It now gets yours.

## [0.7.2] - 2026-12-27

A security fix for everyone who connects AI apps such as Claude or Cursor. Please update, and update the WP Sites HQ plugin on your sites to 0.4.2 too.

### Security
- **On some sites an AI app could make a change without the approval you have to give.** All earlier versions have this. It takes another plugin on the site that offers its own tools to AI apps, and an administrator who allowed that plugin for the app's connection. That is off unless somebody turned it on. Now AI apps use the tools of other plugins only with their own sign-in, never the app's, so the site's approvals always apply. If you never connected an AI app, this did not affect you.

### Changes
- AI apps need AI agent access for a site to use tools of other plugins there, also to read, for example a shop's orders. Turn it on under AI > Agent access. The site then has to allow that plugin for the connection "WP Sites HQ (AI agents)". In Classic Monks that is AI > MCP Server > Connections > Edit > Other plugins. The WP Sites HQ plugin on its own has no setting for this yet, so AI apps can't use such tools there. The tools of WP Sites HQ and Classic Monks work as before, and so does everything you do in the app yourself.

## [0.7.1] - 2026-12-27

An important security fix: the app now finds known vulnerabilities in WordPress itself.

### Fixes
- **Known vulnerabilities in WordPress itself are now found. Every earlier version missed all of them** and could call a site clear while its WordPress was not. Plugins and themes were not affected. Sites on an older WordPress will show a warning after this update: it was true before, the app just didn't say so. It counts as one problem on each site, with the update that settles it when the site offers one. Client reports you already saved are not changed.
- On Windows, WP Sites HQ could say "Access is denied" when it started just as its background process was stopping. It now waits a moment for it.

## [0.7.0] - 2026-12-23

Group Plugins and Themes by plugin or by site for large fleets, add sites behind the 8G Firewall, and stop listing updates to the version a site already has.

### New
- Plugins and Themes can now be grouped by plugin or by site, so long lists of sites stay readable without scrolling sideways. Pick Grid, By plugin or By site above the list; with more than 8 sites the screen opens grouped by plugin. (#47) Requested by denisgomesfranco.

### Fixes
- Sites protected by the 8G Firewall, or another firewall with the same rule, blocked adding the site because the sign-in address mentioned 127.0.0.1. The app now comes back to this computer over [::1] instead (#46). Reported by denisgomesfranco.
- After updating a plugin or theme whose own updater keeps offering the version you already have (seen with Admin and Site Enhancements Pro), Updates kept listing it as "9.5.3 → 9.5.3". An update is now only shown when the offered version is newer (#48). Reported by kwsim539.
- A site added in Basic mode that already has Classic Monks or the WP Sites HQ plugin no longer says the plugin is missing. It offers "Connect through the plugin" instead, and says so when the plugin is installed but turned off (wp-sites-hq-plugin#22). Reported by Davi-Gray.

## [0.6.0] - 2026-12-10

Add staging sites behind a folder password, and clearer help when a firewall or a switched-off connection blocks a site.

### New
- Add staging sites that the hosting protects with a folder password (the browser's username and password prompt before the site opens). Tick "This site has a folder password" when you add the site, or set, change and remove it later in the site's details. It's kept encrypted on this computer. If you forget it, the app now tells you the site is behind a folder password instead of failing, and a wrong one is named as such instead of asking you to sign in again. Needs WP Sites HQ plugin 0.4.0 or newer on the site; Classic Monks support follows in its next update. With an older plugin the app says to update it (#38). Requested by Medeon-68.

### Fixes
- When a security or firewall plugin on the site (such as BBQ Firewall, Wordfence or All In One WP Security) or the host's firewall blocks WP Sites HQ, the app now says so and names the usual causes, instead of saying the site has no WP Sites HQ connection or asking you to sign in again (#30). Reported by matcmsscot.
- When a site's connection is switched off in Classic Monks or the WP Sites HQ plugin, adding the site now tells you which switch to turn on and where to find it. Thanks to Ken Sim for reporting it.
- In a dialog such as Connect an AI app, a dropdown list opened off to the side, past the dialog's edge, and the dialog's content slid sideways. Lists now open right under their box.

## [0.5.3] - 2026-11-26

Fewer antivirus false alarms on Windows, and checkable downloads.

### Fixes
- Microsoft Defender could flag the Windows app as "Trojan:Win32/Bearfoos.A!ml", a machine-learning guess, not a known-malware match. The Windows app no longer carries a PowerShell launch script, which a library included for a Linux-on-Windows case the app never uses. It now opens links, reports and folders with Windows' own call.

### Downloads
- Every installer and update file now comes with a signed record from GitHub of the build that made it. Check a download with `gh attestation verify <file> -R joychetry/wp-sites-hq` (see docs/install.md, "Check a download").

## [0.5.2] - 2026-11-26

Connection fix for hosts that block `/.well-known/`, and one universal Mac build.

### Fixes
- Sites on hosts that block `/.well-known/` addresses (Hostinger and other LiteSpeed hosts, nginx rules that deny dot-folders) said "This site has no WP Sites HQ connection" even with the connector installed and on. The app now reads the sign-in details from the connector's REST address when `/.well-known/` is blocked, and on a site whose connector is too old for that, says the host is in the way and what to do (#25, #30). Reported by Mike Murphy. Needs the matching WP Sites HQ plugin or Classic Monks update on the site.
- One Mac download for every Mac: the app is now a universal build (Apple silicon and Intel), so Apple silicon Macs no longer end up on the Intel build under Rosetta, with macOS warning it won't work in a future version. Intel builds already installed move to the universal build on their next in-app update.

## [0.5.1] - 2026-11-21

Sign-in fixes: sites running Novamira, and sites whose caching plugin lost the sign-in code.

### Fixes
- Adding a site that also runs Novamira opened Novamira's consent screen and failed with "Missing Mcp-Session-Id header". The app now finds Classic Monks' own sign-in details and never signs in on another plugin's server (#23). Reported by Medeon-68, Miran Zgec and Manny Contales.
- When a site lost the sign-in code (usually a caching plugin), the browser said "WP Sites HQ is connected" while the app showed "The authorization code is invalid, expired or already used." The browser now says to go back to the app, and the app explains what happened and what to do (#26). Reported by William Hoffmann.

### Look
- Buttons match classicmonks.com: pill buttons with an arrow disc that slides on hover.

## [0.5.0] - 2026-11-12

The app drops the last of its old name and gets its new logo and icon.

### What changes
- New app identifier `com.goodmonks.wpsiteshq` (publisher Good Monks). On
  the first start, the app moves its data folder and its keychain key from
  the old identifier; the old key is deleted only after the new one reads
  back. Your sites, sign-ins and history stay.
- The `monks` command is gone: use `wpshq` (`wpshq mcp` for AI apps).
- Linux packages no longer replace the old package name, and the Windows
  installer no longer removes an install under the old name.
- Sites exports say `"wp_sites_hq": 1`; exports from older versions need
  that key renamed before import.
- New logo: the green Q mark and the WP Sites HQ wordmark replace the
  Classic Monks mark in the sidebar, the welcome card and the plugin badge.
  The sidebar no longer says "by Classic Monks". The Classic Monks page keeps
  its own mark.
- New app icon (Windows, macOS, Linux and the tray) and favicons.

## [0.4.1] - 2026-11-10

Fixes from the release test, a Classic Monks page like the plugin's own
dashboard, and search in Ctrl K.

### Search
- Search lives in the Ctrl K (Cmd K on a Mac) palette. The Search
  everything page is gone.
- A plugin, theme, client or post found there opens on its own page.

### Classic Monks
- One Controls view laid out like the plugin's dashboard, following each
  site's own tabs.
- A control shows only while the switch it depends on is on.
- All ten tabs fit at 1440 pixels wide, and messages no longer cover the
  Save bar.
- Changes are logged with the control's name, as plain sentences.

### Every page
- A page that hits an error now says so in the page, with the error text,
  Reload this page and Copy details. The sidebar and top bar keep working,
  and opening another page clears it.
- A lighter background behind the content in the light theme.
- Site and package names sort by number: Shop 2 comes before Shop 10.
- At 200% zoom, tables keep their name column and scroll sideways.
- Buttons are named by their words for screen readers, and tooltips use
  the app's own tip.
- Selected rows stand out in the dark theme.
- AI plans name the AI app that proposed them.

### Pages
- **Sites:** bulk actions count and act on only the selected sites that
  are shown. The site panel's Last check reason wraps.
- **Overview:** Needs attention and the sentence count the same sites as
  the top bar. Vulnerable plugins count plugins, not advisories. See all
  activity opens AI on its Activity tab.
- **Monitoring:** the table fits at 1280 pixels wide, a row's Check again
  checks only that site, more than three down sites show as a count, and
  one down site says when it went down. The page draws when no site is
  down.
- **Content and editor:** every post type shows in the toolbar. Trashed
  posts open read-only, and Save is always in reach.
- **Media:** a replacement waits for your OK before it runs, with Undo.
- **Comments:** approve with a reply, and Undo for spam and trash.
- **Users:** search as you type. An email address without @ is named as
  the problem, at the field.
- **Users and Comments:** more than three sites to sign in again are one
  note.
- **Clients:** deleting a cost asks first.
- **Settings:** Search Console turns on only after Save and connect.

### Sites with a PHP fatal error
- A site that shows a PHP fatal error page counts as down, even when it
  answers with status 200, and the check names the error.
- Such a page never costs a site its saved sign-in.

## [0.4.0] - 2026-10-31

The app is now WP Sites HQ. Same app, same data, new name.

### What stays
- Your sites, saved sign-ins, settings and history. The data folder and the
  keychain entry keep their old names, so you never sign in again because of
  the rename.
- No database change: you can go back to 0.3.2 by installing it.

### What changes
- The app, its windows, tray, installers and messages say WP Sites HQ. The
  publisher is Good Monks.
- The command is `wpshq` (`wpshq mcp` for AI apps). `monks` still works
  until 1.0 and prints a one-line note, except for `monks mcp`.
- Sites see the app as WP Sites HQ (sign-ins, User-Agent `WPSitesHQ`). Log
  rows from before the rename still read as You.
- Install the WP Sites HQ plugin fetches `wp-sites-hq.zip` from the new
  plugin repo. Sites that run the plugin under its old name keep working.
- The app icon stays the same until the new brand art is ready.

### Updating from the old name
- **Mac:** the update keeps the app where it is, so Finder may still call it
  by its old name. The Dock, menu bar and About say WP Sites HQ. Quit
  the app and rename it in Finder if you like; it keeps working either way.
- **Windows:** the update installs WP Sites HQ and removes the old install from
  Apps and the Start menu. If you put the old folder on PATH for
  `monks.exe`, use `%LOCALAPPDATA%\WP Sites HQ` now.
- **Linux:** the `wp-sites-hq` package replaces the old package. The
  AppImage updates in place and keeps its old file name.
- Moving each site's plugin to its new folder: update the old plugin on the
  site to 0.1.4, which offers the move in one click.

## [0.3.2] - 2026-10-30

Every screen looks and works the same way.

### Layout
- One page layout on every screen.
- One type scale across the app.
- Tabs that do not fit fold into a More menu.
- Calmer borders on selects and inputs.
- Search is the same height as the buttons next to it.
- Sites to show moved to the top bar.
- The sidebar footer stays pinned to the bottom.
- The side panel is always shown.

### Buttons and top bar
- Every button puts its words first and its icon on the right.
- The top bar button is now Check all sites.
- Short last-check and attention pills in the top bar.

### Speed and polish
- Pages load ahead of the click.
- Sharper site icons.
- Better column widths and spacing on Sites.

## [0.3.1] - 2026-10-29

The app keeps itself up to date.

### Updates
- The app checks for updates when it starts and every 6 hours, and you can
  also check from the tray.
- An Install updates automatically setting, off by default. It installs only
  when no site work or unsaved edit is open.
- Release notes show in Settings and in the update message.
- Update progress shows while the update downloads.

## [0.3.0] - 2026-10-29

A media manager, a full-page post editor like classic WordPress, and three
plugins that can each connect a site.

### Media
- Grid and list views, with type and month filters.
- Upload several files with alt text, live progress and Stop.
- Edit alt text, title, caption and description, with Undo.
- Replace a file, with Undo the replace.
- Trash many items at once, with Undo.
- A media picker for the featured image.

### Post editor
- A full-page editor like classic WordPress: title, slug and body.
- Classic content opens in TinyMCE 7, self-hosted with no cloud, with Visual
  and Text tabs, WordPress's toolbar and Add media.
- Block content stays safe: text blocks are edited in place and builder pages
  are locked.
- Custom fields, and every ACF field type with real controls, including group
  and repeater, with required and validation messages.
- A Publish box with status, visibility, schedule, preview, update and trash.
- Every taxonomy, featured image, excerpt, author, page attributes (parent,
  order, template) and earlier versions.
- A conflict check before saving over a change made on the site, a question
  before leaving with unsaved changes, and Ctrl+S to save.

### Connecting sites
- The app's own plugin, Classic Monks Free and Classic Monks Pro can each
  connect a site, and the app shows which plugin runs each site's connector.
- Install the plugin for me in Basic mode: the app gets the plugin from its
  latest GitHub release and connects through it.
- `sites_list` over MCP names the plugin that connects each site.

### Fixes from the review
- A site's content can't take over the window: links in text blocks are not
  live, fixed content stays inside the editor, and the window only opens the
  app's own pages.
- Agents can't upload, replace or restore files through `agent_call`.
- The media library and picker only show the newest answer, so a slow site's
  items never show under another site.
- An upload the site took never reads as failed, and a bulk trash that fails
  part way keeps its Undo.
- An ACF save checks the fields first and doesn't overwrite a value changed on
  the site; its Undo belongs to that entry only.
- ACF repeater rows keep their editors when moved or removed, and the editor
  can't be typed in while a save is on its way.
- Iframes such as maps and forms are kept as the site has them.
- Preview opens over http for local test sites added over http.
- Screen readers hear when Load more adds items, and focus lands in the right
  place when the editor opens and after a row is removed.

## [0.2.0] - 2026-10-28

A new look on every page, pictures for sites, plugins and themes, and fixes for
Windows, macOS and the release build.

### Design
- Joy's design on every page: a light sidebar, the Figtree typeface, a green
  accent, and new layouts for Sites, Overview, Updates, Plugins and Themes,
  Content, People, Reports, Monitoring, Security, AI, Store and Settings.

### Pictures
- Site favicons, found on each check and kept in the data folder.
- WordPress.org plugin icons and theme screenshots in every tile and report
  row that shows a plugin or theme.

### Fixes
- Windows: the background core no longer holds the output of `monks status`,
  so AI apps that run `monks` over MCP don't hang.
- macOS: the app is now ad-hoc signed, so a downloaded copy shows the normal
  "Apple could not verify" message with Open Anyway in System Settings, not
  "damaged". The `xattr -cr` step stays as a fallback.

### Build
- CI runs on Linux, macOS and Windows.
- The release build writes the updater file once, after every installer is
  uploaded, and makes a normal release, so the in-app updater finds it.

## [0.1.0] - 2026-10-28

The first public beta. Unsigned installers for macOS, Windows and Linux.

### Sites
- Add a site with Classic Monks (sign in through the browser, OAuth 2.1) or in
  Basic mode (any WordPress 7.1 site, with an application password).
- Groups, tags, notes, clients and costs; health at a glance; one-click login
  to wp-admin as yourself; remove a site and revoke its connection on the site.
- Import and export the site list (JSON or CSV, never passwords).

### Updates, plugins and themes
- Every plugin and theme on every site in one matrix: install from
  WordPress.org, a zip or a saved bundle; turn on or off; delete; auto-updates.
- WordPress, plugin, theme and translation updates per site or in bulk, as a
  plan you review and confirm, with live progress and roll back to a version.
- Safe plugin updates: the site is checked before and after each update and the
  old version comes back by itself if the new one breaks it.

### Content and people
- Posts, pages and every custom post type: list, search, edit with block-safe
  editing, terms, featured image, custom fields, scheduling, earlier versions,
  trash and restore, bulk changes, and publish one post on several sites.
- Media library, users across sites, and one comment inbox for every site.

### Classic Monks
- Features, settings, activity with Undo, approvals and reports for each site.

### Safety and monitoring
- Vulnerabilities (WPVulnerability), closed and abandoned plugins, file
  checksums, uptime, certificate and domain expiry, PageSpeed, and a tray icon
  that keeps watching with the window closed.

### Business
- WooCommerce revenue, orders, low stock and product edits; monthly client
  reports as HTML and PDF with white label; Google Search Console (opt-in).

### AI
- `monks mcp`: one MCP server for every site, for Claude, Cursor and VS Code.
  Agents read every site, change one site only where you allow it and the site
  approves, and plan changes on many sites that run only after you confirm
  them in the app. A plan nobody confirms expires after 7 days.

### App
- Light and dark themes, adjustable text size and row height, a Ctrl K
  palette for every action, full keyboard use, WCAG 2.2 AA.
- Updates itself from GitHub Releases; every update is signed and checked
  before it installs.
- The `monks` command line is installed with the app.

[Unreleased]: https://github.com/joychetry/wp-sites-hq/compare/v0.7.0...HEAD
[0.7.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.5.3...v0.6.0
[0.5.3]: https://github.com/joychetry/wp-sites-hq/compare/v0.5.2...v0.5.3
[0.5.2]: https://github.com/joychetry/wp-sites-hq/compare/v0.5.1...v0.5.2
[0.5.1]: https://github.com/joychetry/wp-sites-hq/compare/v0.5.0...v0.5.1
[0.5.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.4.1...v0.5.0
[0.4.1]: https://github.com/joychetry/wp-sites-hq/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.3.2...v0.4.0
[0.3.2]: https://github.com/joychetry/wp-sites-hq/compare/v0.3.1...v0.3.2
[0.3.1]: https://github.com/joychetry/wp-sites-hq/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/joychetry/wp-sites-hq/compare/v0.1.0...v0.2.0
[0.1.0]: https://github.com/joychetry/wp-sites-hq/releases/tag/v0.1.0
