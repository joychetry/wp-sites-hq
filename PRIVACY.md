# Privacy

WP Sites HQ runs on your computer. There is no WP Sites HQ account, no
server of ours, no analytics and no crash reporting. We never see your sites,
your content or your passwords.

## What stays on your computer

- Your site list, groups, tags, notes, clients, costs, jobs and the activity log,
  daily uptime and security history for reports (25 months), alerts (90 days after
  they are over), the reports you made, when and to whom each was sent,
  and your report logos, in one SQLite file in the app's data folder (see [the install guide](https://github.com/joychetry/wp-sites-hq/blob/main/docs/install.md#uninstall)).
- A copy of that file as it was before the last update that changed its layout
  (`monks-before-update.db`, for your user only, sign-ins encrypted in it as well). The next
  such update replaces it. Until then it still has what you removed since, a site for example.
  You can delete it at any time.
- Each site's sign-in (OAuth tokens or an application password), encrypted with
  XChaCha20-Poly1305. The key for that encryption is kept in your system keychain
  (macOS Keychain, Windows Credential Manager, the Linux Secret Service).
- Where alerts go, if you add that: your mail server, user name and the addresses, or your
  Telegram bot's name and the chat's ID and name, in the same file. The mail password, the
  whole Slack or Discord address, or the Telegram bot's token is encrypted like a site's sign-in. It is never shown again, and it is not in exports, the activity log
  or the connection check's report. AI apps can't see where alerts go or send any.
- Backups, if you make any: a site's files and its whole database, so also the names,
  email addresses and orders of its users. They are encrypted (XChaCha20-Poly1305) in the
  folder you choose, or in the app's data folder. The list of a backup, encrypted too, has the
  login names of the site's administrators, to name them before a restore. The key is stored like a site's sign-in;
  the recovery key you save is the same key in letters. Nothing goes to us. Readable
  without the key are only the site's name and address, sizes and dates. Backups stay when you
  remove a site, unless you choose to delete them too. AI apps can't see or open them.
  When you restore one, its files and tables go from this computer straight to that site and
  nowhere else. What was there before stays on the site's own server until you keep or undo
  the restore. If the site was fine after it, that is after 24 hours at the latest.
  For a site that is down the app saves a file on this computer for you to upload. It has the
  site's address, table prefix and folder names, and no password. The app deletes its copy when the
  site has answered through it. A database password you type in then is never saved.
  A folder used by two computers also has a small file with a random name for each that says
  it is at work there.
- Pictures of your sites' pages from before and after an update, unless you turn that off. The
  browser on this computer takes them, with an empty profile that is deleted right after. They are
  in the app's data folder for 30 days, 500 MB at most, and you can delete them in Settings. They
  aren't sent anywhere, and AI apps can't see them. The page loads as in any visit: its own statistics,
  adverts and other services see a visitor from this computer. The app asks the browser not to talk to
  its maker in the meantime, but what the browser does is up to the browser.
- The connection check's report. **Copy the report** puts it on your clipboard and
  nowhere else: you decide who gets it. It has the site's address, versions and
  what each step found, and no passwords, user names or sign-ins.
- Broken links, the email log, scheduled tasks and code snippets under **Site tools** aren't
  saved. These lists are read from your sites when you open them and are gone when you leave the page.
  An email address, a subject or a reason from an email log is never written to the app's data folder,
  its activity or its log. When you send a failed email again, the activity says only that you did.
  AI apps get none of these lists through Site tools.
- Where you are in the first steps: the step, the site's address, and which notes you
  have read. It is in the same file, and never includes a password.
- The demo sites are made up and exist only in the window while you look at them.
  Nothing about them is saved, sent, or visible to AI apps.
- A list of sites you import is read on this computer. Only addresses, names, tags
  and clients are taken from it. Any other column, such as a password or key, is
  never kept, shown or logged.
- Reports and exports you save, in your Downloads folder (a report goes to
  Documents if you choose that when Downloads can't take it). Reports are made on
  this computer; nothing is sent or downloaded to make one. Exports never contain
  passwords or tokens. Reports made each month are kept in the app's data folder, with the
  words of the email they go with. They go from this computer through your own mail server
  to the people you name, and to you if you want a copy: when you press Send, or by itself if
  you chose that. There is no tracking and no link in them. AI apps can't make a schedule or
  send a report.

## Who WP Sites HQ talks to

Only these, and only for the reason given:

| Who | Why | When |
|---|---|---|
| Your own WordPress sites | Everything the app does with them | When you act, and on a schedule while the app runs (checks every 15 minutes, uptime every 5) |
| api.wordpress.org | Plugin search | When you search |
| api.wordpress.org | What changed in a plugin's new version (sends the name of the plugin's folder, nothing else, also for a plugin that isn't on WordPress.org) | When you open "What's new" for it; the answer is kept a day |
| api.wordpress.org, then wordpress.org | Whether this computer is online, so its own lost connection isn't recorded as your site being down (one small request with no data about you or your sites) | When a site doesn't answer and no other site has just answered, when an alert can't reach your mail server, Slack, Discord or Telegram, when a report can't, when a Telegram bot can't be checked, and when you run a connection check |
| wpvulnerability.net | Known vulnerabilities in your WordPress, plugins and themes, and plugins WordPress.org closed (sends names and versions, nothing else, including the WordPress version your site is offered) | Once a day, when you scan, and when you open the list for a WordPress version |
| rdap.org and your domain's registry | When each domain expires | Once a day |
| Google PageSpeed | Speed of a public page you picked | Only when you click |
| Google Search Console | Search numbers for your reports, through your own Google OAuth client | Only if you turn it on in Settings |
| Your own mail server | Alerts by email: site names, what is wrong with them, and this computer's name if you leave that on. A client's report as a PDF, with the words you wrote, for the people you name. Also sends your user name and password for it | Only if you add it in Settings: when an alert goes out, you send a test, you send a report, or a report goes out on its schedule |
| hooks.slack.com | Alerts in Slack: site names, what is wrong with them, and this computer's name if you leave that on | Only if you add it in Settings: when an alert goes out or you send a test |
| discord.com | Alerts in Discord: the same | Only if you add it in Settings: when an alert goes out or you send a test |
| api.telegram.org | Alerts in Telegram: the same, with your bot's token and the chat's ID. While you add it, the bot's name and its waiting messages are read to find the chat you picked; nothing from them is kept but that chat's ID and name | Only if you add it in Settings: while you check the bot and choose the chat, when an alert goes out or you send a test |
| github.com | Whether a new WP Sites HQ version is out (no data about you or your sites is sent) | At start, and when you click Check |

Requests carry the app name and version (`WPSitesHQ/<version>`). Nothing else
identifies you, and none of these services receives data from the others.

## AI apps

`wpshq mcp` lets an AI app on your computer (Claude, Cursor, VS Code) read your
sites through WP Sites HQ. What the AI app does with that data is up to the
AI app and its provider. WP Sites HQ only lets an agent change a site you
allowed, with the site's own approval, and never runs a change on many sites
without your confirmation in the app.

## On your sites

Classic Monks logs every change WP Sites HQ makes on a site, in that site's
own activity log. Removing a site in WP Sites HQ revokes its connection on the
site.

Questions: open an issue. To report a security problem privately, see [SECURITY.md](https://github.com/joychetry/wp-sites-hq/blob/main/SECURITY.md).
