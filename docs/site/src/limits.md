# What it can't do (yet)

Honest limits of a desktop app, and of this first beta:

- **It watches your sites only while it runs.** Close the window and it keeps
  checking from the tray; quit it and checks stop. Turn on **Start WP Sites HQ
  when this computer starts** in Settings and it begins checking each time you
  sign in to your computer. While the computer is off, asleep or offline nothing
  is checked, and that time doesn't count as downtime. Sites can't send alerts to
  it on their own. For 24/7 alerts, use an external monitor alongside.
- **On a desktop without a tray, closing the window quits the app.** Then nothing is checked, backed up or sent
  until you open it again.
- **An older version doesn't open what a newer one has changed.** To go back after an update,
  use the copy the app kept: [how](install.md#the-copy-from-before-an-update-and-going-back).
- **With hundreds of sites it needs room and a moment.** 300 sites with two months of checks
  take about 325 MB on the disk and 110 MB of memory, a round of checks takes about 10 seconds,
  and the longest lists open in about half a second. That was measured on one Linux computer. Hundreds of
  sites, and the update of an earlier version's data, weren't tried on Windows or macOS.
- **Notices show only while the app runs,** with its window or in the tray, on this computer. What is found
  while only the `wpshq` command runs is told when the app next opens, if it is still true. Your
  system can hide notices (Do Not Disturb, or its settings for the app); the list under
  the bell always has them.
- **Alerts by email, Slack, Discord and Telegram leave from this computer too,** so nobody gets one
  while it is off, asleep or offline. A message that can't get out is tried again for 24
  hours, then given up. If the app or the connection ends in the middle of sending, the
  same message can come twice.
- **Email signs in with a username and password only.** Outlook.com no longer allows
  that, and Microsoft 365 is ending it: it works only where the organisation still
  lets it. Use another mail server, Slack, Discord or Telegram there. Mail servers without encryption are refused, except on
  this computer itself.
- **A Telegram bot that another program uses too may not show which chat you picked.** Then
  type the chat's ID. WP Sites HQ never changes the bot or takes messages from the other
  program, so a bot made only for alerts is easiest.
- **A notice about a site going down comes about a minute after the first failed
  check.** A failed check is tried again twice first, so one lost connection is
  never called downtime.
- **Monthly reports are made and sent only while the app runs** on this computer. If it was off
  that day, the newest one is made the next time it runs; older ones are named as missed and
  you can make them yourself.
- **"Not sure it was sent" needs you.** If the app or the connection ends in the middle of
  sending a report, nobody here can know whether it arrived. It is never sent again by
  itself: look in your Sent folder or ask the client, then mark it as sent or send it again.
- **Don't use a copy of the app's data folder on two computers.** Each copy knows only what it
  sent itself, so a client could get the same report from both.
- **A report is mailed up to 10 MB.** Many mailboxes refuse more. Save a larger one and share
  it another way.
- **"Sent" means that your mail server took it.** A mailbox that doesn't exist, or a spam filter,
  shows only in your own inbox, as a message from the mail server.
- **A report can only say what was measured.** Uptime and speed come from this
  computer's checks, so a month it was mostly off has gaps, and the report shows
  them. Months from before this version have what was still kept: at most the last
  62 days of checks. Versions up to 0.7.0 never compared WordPress itself with the
  known vulnerabilities, so a report on a month they scanned speaks of plugins and
  themes only. Security problems already known when you updated the app count
  as found before. A site with less than a day of checks in a month (288) gets no
  uptime percentage or average speed. The report says so, and still tells when it
  was down.
- **Known vulnerabilities are the ones WPVulnerability lists.** Many have no rating,
  and the app then says "Not rated" instead of guessing. A version it doesn't know,
  such as a beta, can't be compared: Security says so and doesn't call the site clear.
- **The demo sites are only a look around.** Nothing can be run on them, and Content,
  Media, Users, Comments, Classic Monks, Site tools, Backups, Store, Reports and Settings need
  a real site.
- **Site tools need Classic Monks Pro**, connected and signed in, with the part you want turned on.
  Each list is read when you open it, not in between, and nothing of it shows without a connection
  to the site.
- **Undo of a replaced link puts the whole page back** as it was before the replacement. Text
  somebody changed on that page in the meantime is lost with it, but the site keeps it as a revision
  when revisions are on.
- **A failed email goes to the same people, with the same words.** An email the site is going to try again by
  itself can't be sent from here.
- **Content changes the words in text blocks.** Other blocks stay as they are; change them in WordPress.
- **A few scheduled tasks can't be run or deleted from the app**: those that carry a whole number
  written with decimals, such as 1.0. The site reports it as 1 and then doesn't find the task. The app
  says so and changes nothing.
- **Snippets are only listed.** Read or change their code on the site, in the Code Manager.
- **An imported list has no sign-ins.** The app never reads passwords or keys from the
  file, so you sign in to each site once.
- **Reports are in English**, with the client's own names and words in any
  language. Letters no font on your computer has are shown as boxes, and the app
  tells you which.
- **Unsigned installers.** macOS and Windows warn you once; see
  [Install](install.md).
- **Keychain needed.** Linux needs GNOME Keyring or KWallet running.
- **One computer.** Your data lives on the computer you use. Export the site
  list (Settings) to move it; sign in to each site again on the new computer.
- **No phone or network access.** WP Sites HQ listens only on your own
  computer.
- **Restoring a site that is down needs a hand.** You put one file on it, at your hosting. A
  backup made by an older plugin doesn't say enough for that; see
  [restore by hand](https://github.com/joychetry/wp-sites-hq/blob/main/docs/restore-by-hand.md).
  Keep your host's backups too.
- **A network of sites goes back as a whole.** One of its sites can't be restored alone.
- **A restore goes back to the same address only.** Moving a site to another domain isn't
  part of it.
- **A restore changes files and tables, not everything around them.** The rights of folders
  that are there already, database views, and what a backup left out stay as they are.
- **A database with triggers can't be restored**, and neither can one that tables of another
  program point into. Its files can.
- **A restore can't clear every cache.** It clears the object cache of the site and the pages
  that known caching plugins keep on it. Pages kept by your host, by a CDN such as Cloudflare,
  or by a plugin it doesn't know can show the site as it was for a while: clear them there. It
  was tried with Redis Object Cache, Docket Cache, SQLite Object Cache, the object cache of
  LiteSpeed Cache, WP Super Cache, and W3 Total Cache on disk. Others are cleared the way
  WordPress does it. If that didn't work, the app says so.
- **A long request can bring an old list back.** Before the switch a restore waits up to ten
  seconds for requests that are still running, such as an import. One that takes longer can write old settings
  or users into the object cache afterwards. The WP Sites HQ plugin clears it once more
  five minutes later. Without the plugin, clear it yourself if something old shows.
  It can also write old lists into the database that is in use by then: which plugins are active,
  roles, scheduled tasks. Clearing a cache doesn't mend that. Start a restore only when no
  import or update is running on the site, and look at its plugins afterwards.
- **Undo doesn't put back everything.** What changed after a restore and wasn't part of it,
  such as a plugin that was updated since, stays as it is. The app names it first.
- **Backups run only while this computer is on** and WP Sites HQ is open or in the tray.
  One that was missed is made once, when it is back.
- **Old backups are only told apart from new ones by date.** When the clocks of this
  computer and a site are more than a day apart, that backup is marked and nothing is
  deleted. On a site that runs on this computer, both clocks are the same one, so the
  app can't notice that it is wrong. The newest complete backup stays in any case.
- **A backup is not of one moment.** A busy site changes while it is copied. Each table
  is read in parts, so rows of two tables can be minutes apart. The app says how long
  the database took and which tables have no key. For a shop, choose a quiet hour.
- **Not everything on a site is in a backup:** links, folders outside WordPress, database
  views and triggers, for example. [Backups](backups.md) has the list, and each backup
  names what it left out.
- **What you leave out isn't protected.** `.zip` files stay out of every backup until you change
  that, and so does what you add to the lists. Nothing brings it back when the site loses it, and a
  restore doesn't clean it: what an attacker put into a folder you leave out is still there. Leaving
  files out hardly shortens the look before a backup, because the site still lists all of them. See
  [Leave files out](backups.md#leave-files-out).
- **Two computers with one backup folder** each see only the backups they made or took
  over. On a disk that is synced with a delay, use one folder per computer.
- **WordPress updates are checked but not undone.** A plugin or theme that breaks
  a page is rolled back. WordPress itself isn't: its update can change the
  database. The app says what broke and stops the other WordPress updates in that
  job. Make a [backup](backups.md) before you update WordPress; the app can do that for you.
- **An update window needs this computer on,** awake and online, with WP Sites HQ running.
  If it isn't, the updates wait for the next window and Alerts says so. Update windows
  use this computer's time zone, not the site's.
- **Update rules hold only what WP Sites HQ does.** WordPress can still update a plugin,
  a theme or itself, and so can your host or anyone in wp-admin. Where a plugin
  or theme you hold back has automatic updates on, the app says so. It can turn them off
  for a plugin; for a theme, do it in wp-admin.
- **What's new isn't there for everything.** It comes from WordPress.org. Themes have no
  list of changes there, and paid plugins are not on it.
- **Only the pages it loads are checked:** the home page, and up to five more you
  add for each site under Sites. They are loaded as a visitor who isn't signed
  in, so a broken form or a broken wp-admin can go unseen.
- **Pictures before and after need a browser** on this computer: Chrome, Edge, Chromium or
  Brave. Without one, the other checks still run. One installed from Flatpak isn't found, and
  Chromium from Snap may not be able to hand its picture over.
- **Pictures were tried with a real browser on Windows, macOS and Linux,** of test pages. A real update of a real
  site with pictures wasn't tried on Windows or macOS, and Edge and Brave weren't tried at all.
- **What a picture shows** is the top 2400 pixels of a page, 1280 pixels wide, as a visitor who
  isn't signed in sees it. A phone's view, a menu that opens or the rest of a long page isn't in it.
- **If the app itself crashes on Windows while a picture is taken,** the hidden browser stays until its
  own time limit ends it, about half a minute. On Linux and macOS the next start ends it at once.
- **A page that never finishes loading isn't compared.** One image or script that doesn't answer for
  25 seconds is enough.
- **The words for a picture are a hint.** Two parts added in different places can count as
  "Looks different" though only little changed, and a small change can matter. A part that moves
  by itself, such as a slider, isn't compared.
- **A firewall's own page can be in the picture.** The app looks first whether a page answers
  as it should, but a firewall can answer so and still show "Checking your browser".
- **No pictures behind a folder password.** The browser would have to be given it where other
  programs on this computer can read it. Sites that aren't on https get none either, unless they
  run on this computer or in your own network.
- **Sites with an older plugin get fewer checks.** Before connector 1.1.0 the site
  keeps no earlier copy, so a theme that breaks a page can't be put back, and a
  plugin only with Classic Monks Pro. The review step says how many sites that is, and shows them.
- **An AI app connected straight to a site**, without WP Sites HQ, is outside these
  checks. The site's own approvals are what holds it.
- **Basic mode** sites can't update, roll back, back up or log in with one click; install
  the WP Sites HQ plugin for that.
- **Windows and macOS were tried less than Linux.** The automatic tests run on all three. The installed app was
  used by a person only on Linux so far.
- **With the AppImage, a theme you set yourself for GTK programs is lost.** The app, and programs it opens,
  run without your own `GTK_THEME`.
