# Privacy

WP Sites HQ runs on your computer. There is no WP Sites HQ account, no
server of ours, no analytics and no crash reporting. We never see your sites,
your content or your passwords.

## What stays on your computer

Everything below is in the app's data folder ([where that is](https://github.com/joychetry/wp-sites-hq/blob/main/docs/install.md#uninstall)),
unless it says otherwise. Your site list and history are in one database file there, which isn't
encrypted itself. The secrets in it are.

- **Your sites:** the list, groups, tags, notes, clients and costs, and what each site runs, until you
  delete them. The small icons of sites, plugins and themes are kept as files.
- **Jobs and the activity log,** with the names of the sites. They have no end date, and stay
  when you remove a site. So do AI apps' plans.
- **Checks:** each check of a home page for 62 days. Uptime by day, outages and security history for 25
  months, for reports. They go when you remove the site.
- **Alerts:** 90 days after they are over.
- **Update rules** until you take them away, and the day a new version was first seen until 180 days after it
  was last offered.
- **Each site's sign-in** (OAuth tokens or an application password), the agents' own sign-in, and a folder
  password if the site has one. They are encrypted with XChaCha20-Poly1305. The key for that encryption is
  in your system keychain (macOS Keychain, Windows Credential Manager, the Linux Secret Service). The
  Google client and sign-in for Search Console are kept the same way.
- **Where alerts and reports go,** if you add that: your mail server, username and the addresses, or your
  Telegram bot's name and the chat's ID and name. The mail password, the
  whole Slack or Discord address, or the Telegram bot's token is encrypted like a site's sign-in. It is
  never shown again, and it is not in exports, the activity log or the connection check's report. AI apps
  can't see where alerts go or send any.
- **Backups,** if you make any: a site's files and its whole database, so also the names,
  email addresses and orders of its users. They are encrypted (XChaCha20-Poly1305) in the
  folder you choose, or in the data folder. The list of a backup, encrypted too, has the
  login names of the site's administrators, to name them before a restore. The key is stored like a
  site's sign-in; the recovery key you save is the same key in letters. Nothing goes to us. Readable
  without the key are only the site's name and address, sizes and dates. The app's own database also
  lists each backup, with what isn't in it. Backups stay when you
  remove a site, unless you choose to delete them too. AI apps can't see or open them.
  - When you restore one, its files and tables go from this computer straight to that site and
    nowhere else. What was there before stays on the site's own server until you keep or undo
    the restore. If the site was fine after it, that is after 24 hours, as soon as the app runs.
  - For a site that is down the app saves a file on this computer for you to upload. It has the
    site's address, table prefix and folder names, and no password. The app deletes its copy when the
    site has answered through it. A database password you type in then is never saved on this computer.
  - A folder used by two computers also has a small file with a random name for each that says
    it is at work there.
- **Pictures of your sites' pages** from before and after an update, unless you turn that off: for 30 days,
  500 MB at most. You can delete them in Settings. They aren't sent anywhere, and AI apps can't see them.
- **Reports.** The ones you save go to your Downloads folder, or to Documents if you choose that when
  Downloads can't take them. The app keeps the list of them, with their figures. Reports made each month are
  kept in the data folder, with the words of the email they go with, and when and to whom each was sent.
  They stay until you delete the files. Your report logos are in the database.
- **Exports** you save are in Downloads. They never contain passwords or tokens.
- **Plugin and theme zips** you choose to install: the app keeps a copy for a week, and deletes older ones
  the next time you choose a zip.
- **Answers from outside:** what the list of known vulnerabilities said about each plugin, theme and version, and
  WordPress.org's lists of changes. They are asked again after a day.
- **Where you are in the first steps:** the step, the site's address, and which notes you
  have read. Never a password.
- **A copy of the database** as it was before the last update that changed its layout
  (`monks-before-update.db`, for your user only, sign-ins encrypted in it as well). The next
  such update replaces it. Until then it still has what you removed since, a site for example.
  You can delete it at any time.

Some things are never saved:

- Broken links, the email log, scheduled tasks and code snippets under **Site tools**.
  These lists are read from your sites when you open them and are gone when you leave the page.
  An email address, a subject or a reason from an email log is never written to the data folder.
  When you send a failed email again, the activity log says only that you did.
  AI apps get none of these lists through Site tools.
- The connection check's report. **Copy the report** puts it on your clipboard and
  nowhere else: you decide who gets it. It has the site's address, versions and
  what each step found, and no passwords, usernames or sign-ins.
- The demo sites. They are made up and exist only in the window while you look at them.
- What else is in a list of sites you import. Only addresses, names, tags
  and clients are taken from it. Any other column, such as a password or key, is
  never kept, shown or logged.

## Who WP Sites HQ talks to

Only these, and only for the reason given:

| Who | Why, and what is sent | When |
|---|---|---|
| Your own WordPress sites | Everything the app does with them | When you act, and on a schedule while the app runs: the home page every 5 minutes, the connection and the list of plugins every 15 |
| api.wordpress.org | Plugin search: your words | When you search |
| api.wordpress.org | Icons of the plugins and pictures of the themes your sites have. Sends the folder names of all of them, up to 20 at a time, also of ones that aren't on WordPress.org. It doesn't say which site has which | When the app first sees a plugin or theme, then once a week |
| ps.w.org, s.w.org, ts.w.org (WordPress.org's pictures) | The icons and pictures themselves | Right after that, and after a plugin search |
| api.wordpress.org | What changed in a plugin's new version. Sends the name of the plugin's folder, also for a plugin that isn't on WordPress.org | When you open "What's new" for it; the answer is kept a day |
| api.wordpress.org, then wordpress.org | Whether this computer is online, so its own lost connection isn't recorded as your site being down. No data about you or your sites | When a site doesn't answer and no other site has just answered, when an alert, a report or a check of a Telegram bot can't get out, and when you run a connection check |
| www.wpvulnerability.net | Known vulnerabilities in your WordPress, plugins and themes, and plugins WordPress.org closed. Sends the folder names of plugins and themes, and the WordPress version, also the one your site is offered | Once a day, when you scan, and when you open the list for a WordPress version |
| rdap.org and your domain's registry | When each domain expires. Sends the domain | Once a day |
| www.googleapis.com (Google PageSpeed) | Speed of a public site. Sends its address | Only when you click |
| accounts.google.com, oauth2.googleapis.com, searchconsole.googleapis.com | Search numbers for your reports, through your own Google OAuth client. Sends the site's address and the days asked for | Only if you turn on Search Console in Settings: when you connect, and when a report with search numbers is made |
| Your own mail server | Alerts by email: site names, what is wrong with them, and this computer's name if you leave that on. A client's report as a PDF, with the words you wrote, for the people you name, and for you if you want a copy. Also sends your username and password for it | Only if you add it in Settings: when an alert goes out, you send a test, you send a report, or a report goes out on its schedule |
| hooks.slack.com | Alerts in Slack: site names, what is wrong with them, and this computer's name if you leave that on | Only if you add it in Settings: when an alert goes out or you send a test |
| discord.com or discordapp.com, as in the address you paste | Alerts in Discord: the same | Only if you add it in Settings: when an alert goes out or you send a test |
| api.telegram.org | Alerts in Telegram: the same, with your bot's token and the chat's ID. While you add it, the bot's name and its waiting messages are read to find the chat you picked; nothing from them is kept but that chat's ID and name | Only if you add it in Settings: while you check the bot and choose the chat, when an alert goes out or you send a test |
| github.com | Whether a new WP Sites HQ version is out, and the version itself. No data about you or your sites | At start, every 6 hours, and when you click **Check for a new version**. The download when you install it, or by itself if you turned on **Install updates automatically** |
| api.github.com, then github.com | The newest WP Sites HQ plugin, to save it on this computer. No data about you or your sites | When you click a button that downloads the plugin |

GitHub hands downloads over to servers of its own.

Requests of the app itself carry its name and version (`WPSitesHQ/<version>`); those for a new version of the app
carry the name of the updater. Like any visitor, the app shows your internet address to whoever it asks.
None of these services receives data from the others.

There is no tracking and no link of ours in a report or an email. AI apps can't make a schedule or send a report.

### What the window loads

The library and the editor show pictures from your sites, so the window loads them from there. If a post
has a picture from somewhere else, opening that post in the editor loads it from there, as a visit would.

### The browser that takes pictures

The browser on this computer takes the pictures before and after an update, with an empty profile that is
deleted right after. The page loads as in any visit: its own statistics, adverts and other services see a visitor
from this computer.

The app tells the browser to leave out sync, extensions, updates, crash reports and background traffic. It still asks for a few
things by itself. We watched Google Chrome 159 and Chromium 159 on Linux with a page on the same computer and no way
out to the internet: both tried `www.google.com` and `clients2.google.com` (the time), and Chrome also
`www.gstatic.com`. The addresses they tried didn't have the page's address in them. What they send once they get through, and what
Edge, Brave or another version does, we don't know. If you don't want that, turn off **Pictures of updates** in Settings.

### Links you open

A link or a sign-in you open from the app goes to your own browser, with your own profile.

## AI apps

`wpshq mcp` lets an AI app on your computer (Claude, Cursor, VS Code) read your
sites through WP Sites HQ. What the AI app does with that data is up to the
AI app and its provider. By itself an agent changes only a site you
allowed. The site asks you before a change that replaces or deletes something, and not for new posts, comments
or media. Changes on many sites never run without your confirmation in the app.

## On your sites

The plugin on a site logs the changes WP Sites HQ makes there, in that site's
own activity log. Removing a site in WP Sites HQ ends its connection on the
site, if the site answers. In Basic mode the application password stays on the site: delete it there, under your profile.

Questions: open an issue. To report a security problem privately, see [SECURITY.md](https://github.com/joychetry/wp-sites-hq/blob/main/SECURITY.md).
