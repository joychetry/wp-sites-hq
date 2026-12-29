# Changelog

All notable changes to WP Sites HQ. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and versions follow
[Semantic Versioning](https://semver.org).

## [Unreleased]

### New
- **A copy before an update.** The first start of a version that changes the database keeps a copy of it as it was, so you can [go back](docs/install.md#the-copy-from-before-an-update-and-going-back). Without room for the copy nothing is changed, and the app says how much it needs.
- **First steps.** A new installation opens on a welcome, not an empty table: add one site, watch it being read for the first time, see what needs you, and choose how the app keeps watch and what your reports look like. The app looks at the address first and shows the one way to connect that fits. Every step can be skipped, and closing the window loses nothing: the next start carries on there.
- **Demo sites.** Look around with five made-up sites before adding your own. They are marked on every page, are never saved, and send nothing anywhere.
- **Import a list of sites** from a CSV file or a MainWP export. Only addresses, names, tags and clients are read; you then sign in to each site.
- A short setup list on Overview, ticked by what is really done, and one sentence on the first visit to Updates, Reports and AI. Hide the list there, or bring it back in Settings.
- **What's new in version 1**: one page, once, for people who update.
- The installers for macOS and Windows carry the app's own artwork. On Linux, software centres show a proper description, and searching for "WordPress" finds the app.
- **Connection check.** When adding a site fails, **Find out why** tries each step a connection needs, from this computer to the site's sign-in page, and stops where it fails. It says what to do and has the button for it: use the address the site really uses, fill in the folder password, download the plugin, use Basic mode, or copy a message for your host. It is also on a connected site that needs a look, in Settings under **Help**, and in the search box as "Check a connection".
- **Copy the report** of a connection check to send it to your host or with a bug report. It has the site's address and no passwords, and you can read it first.
- **Update rules.** Ignore one version or every version of a plugin or theme, on one site or on all; WordPress one version at a time. Let new versions wait up to 30 days, except those that fix a known vulnerability. Let updates run only between the hours and on the days you choose. Set them in Settings for every site, or for one site under Sites.
- Outside your hours, updates are queued and start by themselves when the window opens, if this computer is on and WP Sites HQ is running. **Run now** and **Cancel** are on each queued job. Alerts lists a site that broke in the night, and updates that missed their window.
- What a rule holds is under **On hold** on Updates with the reason, and is left out of every count and every "Update" button. Security still shows the problem, and that its fix is on hold.
- **What's new** on each update: what changed between your version and the offered one, in the maker's own words, from WordPress.org.
- The app says when WordPress itself automatically updates a plugin or theme you hold back, and can turn that off for a plugin.
- AI apps keep to the same rules and can't change them. `held` in their answers says which rule stops a change.
- **AI apps can never back up or restore a site.** WP Sites HQ refuses every site tool called backup or restore when an AI app asks, and doesn't show them to it, whatever the site says about them. Bringing back an earlier version of a post still works as before.
- **Backups.** Copy a site's files and database to this computer, encrypted. Start one under **Backups**; the next one copies only what changed. It goes on after a stop, a lost connection or a crash. The app says how long the first one may take, from what the site needs for small files, large ones and the database, and while one runs, about how much time is left. You can start without waiting for that look at the site. Needs the WP Sites HQ plugin on the site.
- What is new in a backup is read back from the disk before it is called complete, and older parts again after 30 days. **Checked** means everything in it was read back. Each names what isn't in it and why. A backup something is missing from says **Not complete**.
- **Recovery key.** The first backup makes one. Save it outside this computer: if the computer is lost, only that key opens your backups.
- Choose the backup folder, also on another disk. The app leaves 100 MB free. Without a schedule it deletes nothing by itself. Removing a site asks whether its backups go too.
- **Backups on a schedule.** Every day or every week at the hour you choose, for each site. One that was missed while this computer was off is made once, when it is back.
- **How many are kept** is up to you, under Settings. Old ones are deleted only after a new complete backup. The newest complete one and those you mark **Keep** always stay. The app says how many will go before it deletes more than now.
- **A backup before an update**, when there is none of the last 24 hours, always, or never. If it fails, that site isn't updated, unless you choose to go on without one.
- **Move the backup folder** to another disk. The copy is read back before the old one is deleted.
- **Open the backup folder of another computer** with its recovery key: look at what is in it, then use it on this one.
- Alerts tells you when backups fail or stop happening, also by email, Slack or Discord. The kind is called **Backups**.
- **Restore a backup.** Put a whole site back as it was, or only its files, or only its database. The app first says what is new on the site since, such as orders and comments, and how many older posts, pages and media files were changed. It starts only after you type the site's name. It also names the administrators who come back or go. The site goes on running until everything is there; then visitors see a maintenance page while it is switched.
- **Undo a restore** within 24 hours, also when it didn't help. The app names what is lost with it and what stays as it is, as soon as the site has counted it, and you can undo without waiting for that, also while the restored site is still being checked. If the home page didn't load after the restore, or Undo can't be reached, the app says so and the restore stays open until you decide. If one stops on the way, the app reminds you at every start: go on, or put everything back. Updates and backups of that site wait until it is finished.
- After a restore of the database everybody signs in again, with the passwords of the backup. The app and your AI apps stay connected, and a connection or an Application Password you ended since the backup stays ended.
- **Restore a site that is down or empty.** When a site can't be asked, the app makes one file for you to put on it, says where it goes, and shows which database and folders it would write to before anything is sent. This works for a site without a file or a table, for a fresh WordPress in its place, with another database, and for a site that isn't in the app any more. Undo is there too. Everybody signs in again after it, WP Sites HQ as well.
- **Networks of sites** can be restored, as a whole.
- **Get a site back without the app.** [Restore by hand](docs/restore-by-hand.md) says how, with a small program that unpacks a backup with its recovery key.
- If another program's tables point into the site's, or its tables have triggers, the app names them and restores only the files.
- **Alerts.** The bell at the top lists what needs you until it is fixed: a site that is down, a known vulnerability, a certificate or domain close to its end, a site that needs a new sign-in. Each has one button to the place that fixes it.
- Each problem is told once with a desktop notice, and new ones found together share one. A site that keeps going down and up is told as that, not each time. A certificate is told at 14 days, 3 days and when it has ended; a domain at 30 days, 7 days and when it has ended. The first start after this update tells everything already open in one notice.
- Settings has a **Notices** card: a switch for each kind, and a test notice that says when your system blocks them. "Don't remind me" hides one problem until it is fixed.
- **Alerts by email, Slack, Discord or Telegram.** Under **Alerts elsewhere** in Settings, add your own mail server, a Slack channel, a Discord channel or a Telegram chat, and choose which kinds go there. Problems found together are one message, and each is told once. They leave from this computer, straight to your service, so only while it is on and WP Sites HQ runs.
- A message that can't get out is tried again for a day. If the site is back before then, one message says how long it was down. When a service refuses for good, that channel stops and Alerts says why.
- Telegram works with a bot of your own. Paste its token, press Start in Telegram, and the app finds the chat by itself, also in a group. For a channel, type its name.
- Passwords, webhook addresses and bot tokens are encrypted on this computer, are never shown again and are not in exports. Email is always encrypted on its way.
- Certificates and domains close to their end are in the Overview's To do.
- Start WP Sites HQ with this computer: a switch in Settings, off by default, and a button on Monitoring. It starts in the tray without its window and begins checking. On a desktop without a tray it opens its window instead.
- Opening WP Sites HQ while it already runs brings its window forward, instead of saying it couldn't start.
- Client reports are new from the ground up. Open **Reports**, pick a month and a client, and see the pages exactly as they will be saved. The report opens with a summary in plain sentences, then the month in figures, then each site: uptime by day, speed, updates, security, what was published, shop sales and Google searches. Choose what is in it and in which order, write a note and what you suggest next, and save a PDF and the same report as a web page.
- Report branding is on the report itself, with each change shown on the pages: a PNG, JPG or SVG logo, name, colour and contact line, for every report or for one client. A colour too light to read is darkened for words only.
- A report on many sites begins with one table of all of them. You can also pick sites from different clients, or from none.
- **Past reports** lists every report you saved. Make one again and it says which numbers have changed since.
- **A report every month.** Choose a day for a client under **Reports**, and last month's report is made then and waits under **To review**. See the very file that will be sent, change the email if you like, and send it from your own mail account. A copy can go to you; the client doesn't see that.
- After you have reviewed and sent one report to a client, the next ones can go by themselves. One with something missing, such as a site that is down or wasn't checked, waits for you and says what. So does the first one to other people or from another account.
- A client gets a month's report once. If the app is closed in the middle of sending, it says "Not sure it was sent" and leaves it to you. Sending one again takes your press, and the app says when it was sent before.
- Alerts, Overview and the sidebar say when a report waits for you. The kind of alert is called **Client reports**. Clients shows when each one's report is made and was last sent.
- AI apps can't see, schedule or send reports.
- **Pictures before and after an update.** Your own Chrome, Edge, Chromium or Brave takes a picture of each checked page before the first update of a job and after the last, and the app says "Looks the same", "Small changes" or "Looks different" for each site. A page can answer and still have lost its menu or its styles. What moves by itself, such as a slider, is left out.
- **Compare** shows both pictures side by side, one over the other with a line to drag, or with the changed parts outlined. From there you can open the page, or put the earlier version back if the site kept one. The app never undoes an update because of a picture.
- When updates ran by themselves in an update window and a site looks different, Alerts says so. The kind belongs to **Updates** where you choose what goes to email, Slack, Discord or Telegram, and has its own switch under **Notices**.
- The pictures stay on this computer for 30 days, 500 MB at most. Settings has a switch, the browser it uses, the room they take, and **Delete the pictures**. AI apps read only the words for a plan, never a picture.
- **Site tools.** Broken links, emails, scheduled tasks and code snippets from every site with Classic Monks Pro, in one place. Search them, or pick one site. A line says which sites aren't listed and why.
- **Replace a broken link** on a page, with Undo, or have the page checked again. Links that refuse a site's check but may work for people are apart, under **Maybe**.
- **Send a failed email again** from the site's own log, after a question. Two clicks send one. If the site doesn't answer, the app says so and never repeats it by itself. Nothing of an email log is saved on this computer.
- **Run or delete a scheduled task.** A deleted one can be put back as it was. Tasks that are late by the site's own clock are marked, and the app says when a site's tasks don't run.
- **Code snippets** are listed with where they run, and open in the site's Code Manager. The app never reads or changes their code.
- Reports are PDFs people can search, copy from and use with a screen reader, on A4 or US Letter. Names in any writing show as they are: before, letters outside Western European ones became question marks.
- Every plugin, theme and WordPress update is now checked, on more than the home page. Under Sites, add up to five pages to check on each site, such as the shop and checkout. They are loaded before and after each update. If one breaks, the plugin or theme is put back, and it is called rolled back only after the page was loaded again and works. Putting a version back needs connector 1.1.0 on the site (or, for plugins, Classic Monks Pro); update the plugin on your sites first.
- Put a theme back to the version from before its last update, under Themes.
- WordPress updates run after a site's plugins and themes, one site at a time. If one breaks a site, the rest of that site's changes and every WordPress update not yet started are not run. WordPress itself can't be put back; the app says what broke and can turn off the plugin behind it.
- If WP Sites HQ closes during a job, the next start says which changes were never sent, and looks at the site to say what a half-finished one left behind.

### Changes
- With hundreds of sites the app no longer stands still while sites are checked. The monitoring list of 300 sites took 3.5 seconds to read and now takes a fraction of a second, a site's panel reads only its own backups, and Clients opens faster.
- When WP Sites HQ can't start, the window says first what is wrong and what helps.
- The number beside Sites in the sidebar is how many need you, not how many there are. Every number there now means the same.
- The search box finds pages, actions and the cards of Settings by the words you would type, such as "restore", "dark mode" or "recovery key".
- One word for one thing: a plugin or theme goes back with **Roll back**, "username" is one word, and what stopped goes on with **Continue**.
- In a window narrower than 1200 pixels the details of what you pick are under the list, and come into view when you pick something.
- Searching the settings of Classic Monks says "1 setting matches".
- A site from a list that was never signed in says "Sign in", not "Sign in again".
- The first window fits a 1280 by 720 screen.
- `wpshq doctor <address>` now also checks WordPress, the REST API, the plugin and its sign-in page, and fails when the address isn't a WordPress site it can connect.
- Monitoring marks a certificate from 14 days before its end (was 30) and as urgent from 3 (was 7), as the alerts do. Domains stay at 30 and 7.
- When you remove or update a plugin with a known vulnerability, Security shows it as gone at once instead of after the next scan.
- Reports say what was not measured. A day this computer was off is shown as "Not measured", something that couldn't be read says so in its place, and an update that was rolled back is not counted as made.
- A report gives no uptime percentage or average speed for a site with less than a day of checks. It says since when the site is checked and whether it was up, and still tells when it was down.
- Files that differ from WordPress.org's copies are not in the report. You are told beside its pages, with a link to Security.
- WP Sites HQ keeps each day's uptime and each security problem for 25 months, so a report can cover any month since. Raw checks are still removed after 62 days.
- Report branding moved from Settings to the report. What you set before is kept.
- **AI agents can no longer update or roll back a single site with only the site's approval.** `run_ability` and `wpshq run` used to allow it; those updates skipped the app's checks. Updates and rollbacks now always go through `plan_changes`, and a person confirms them in the app. Other changes on one site work as before.
- An update installs only the version you reviewed. If another one is offered by then, nothing is changed and the app says so.
- A site whose host blocks its calls to itself can be updated: its pages are checked from this computer only, and the result says so.
- A site is called down only after three failed checks in a row, over about a minute. Until then it says "Checking again" beside its last known state, sends no notice and counts nowhere. "Down since" is the first failed check.
- When this computer is offline, checks pause: no site is marked down, no notice is sent, and Monitoring, Overview and the tray say so. To tell the two apart, the app makes one small request to WordPress.org when a site doesn't answer and no other site has (see PRIVACY.md).
- A home page that answers 404, 410 or most other 4xx errors now counts as down, with the reason in words. 401, 403 and 429 count as up with a note: a firewall or password may be blocking the check.
- "Check again" and "Check all sites" stay busy until the answer is settled.

### Fixes
- When no site could be read, Updates said that everything was up to date and Comments that none are waiting. They now say they can't be read, and why. Users says the same, and Store asks you to sign in instead of to install WooCommerce.
- Security offered an update for a site you aren't signed in to. It now asks you to sign in first.
- Enter after typing the site's name started a restore. Only the red button does now.
- In a dialog, Enter in a text box is its main button. Escape asks before it throws away what you typed in a client, a cost, a user, a report, an entry for several sites or a place for alerts, and goes back from the review of an entry for several sites.
- With the keyboard, focus could fall out of a dialog when its content changed, leave Alerts with Tab, or be nowhere after a dialog closed.
- In windows between 900 and 1300 pixels wide, tables squeezed the name to a few letters. The columns a person needs least give way now.
- Long names, addresses, versions and amounts ran out of their cards on Security, Updates, Clients, Backups, Reports and Themes, and on AI they pushed the switches of Agent access out of sight.
- On Reports, buttons lay over the column beside them.
- At 200% zoom, Plugins with many sites and Updates with long names scrolled the whole page sideways, and in the first steps a button touched the text above it.
- The activity list on AI was laid out wrongly after the first steps had been open.
- `wpshq doctor` no longer changes the database of an older version that may be running.
- A report on a shop is made when the month before can't be compared. It failed with "The report couldn't be laid out".
- When a site shows another page after you signed in, the app says so after half a minute, and **Open the page again** goes back to the one that connects it.
- A site with an older WP Sites HQ plugin (0.2.0 or before) whose connection is switched off was told it has no plugin. It now says where the switch is.
- On Security, the row for WordPress itself opens to the full list of its known vulnerabilities, with a link for each, and says what to do: the version your site is offered, and how many known vulnerabilities that one still has.
- Reports for months scanned by an earlier version don't say WordPress was compared. Make a saved report again if WordPress matters in it.
- A site is no longer called clear when part of its scan had no usable answer: a version the list doesn't know, an entry that doesn't say which versions it affects, or a site that doesn't give its WordPress version. Security names what is missing.
- A vulnerability list or domain registry that was busy, or answered with nothing, could make a known problem or date disappear. What was last known now stays until there is a real answer.
- The bar at the top broke into two rows in a window under about 1200 pixels wide.
- Overview, Sites, the sidebar and Monitoring could disagree about whether a site was down. They now show the same check.
- The number beside Monitoring in the sidebar counted sites outside the group being shown.
- A site that went down before the app was closed was announced again at the next start.
- Leaving **Agent access** or Settings while a sign-in waited in the browser made the app forget that it waits. It now still waits when you come back, with its buttons, and says how the sign-in ended wherever you are.
- Closing the dialog of a sign-in by going to another site's ends the first one, so it can't finish unseen.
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
