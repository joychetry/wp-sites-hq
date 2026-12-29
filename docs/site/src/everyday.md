# Everyday use

- **Ctrl K** (Cmd K on a Mac) opens the palette: every screen, action, site,
  plugin, post and client is a few letters away.
- **Overview** says what needs you today: sites down, updates, security
  problems, changes waiting for approval.
- **Set up the rest when you like**, at the top of Overview, lists what is left:
  your other sites, a client, a first report, an AI app. Each line is ticked when it is
  really done. Hide it there; the switch in Settings brings it back.
- **Updates** lists every update on every site. Tick what you want, review the
  plan (what changes on which site, from which version to which), then confirm
  and watch each change finish. Anything that fails says why, and only the
  failed changes are offered again.
- **Each update is checked.** The home page is loaded before and after it. Under
  Sites, add up to five more **Pages to check after an update**, like `/shop/`. If
  one breaks, the plugin or theme is put back. **Rolled back** means the page was
  loaded again and works. **Not run** means an earlier change broke a site, so
  this one was never sent.
- **To go back later**, open the plugin in Plugins and choose an older version, or
  the theme in Themes and put its earlier version back.
- **What's new**, in the menu on each update, shows what changed between your
  version and the offered one, in the maker's own words.
- **Pictures before and after.** With Chrome, Edge, Chromium or Brave on this computer, each
  update takes a picture of the pages it checks, before the first change on a site and after the
  last. The job then says for each site "Looks the same", "Small changes" or "Looks different".
  - **Compare** opens the pictures: side by side, one over the other with a line you drag
    or move with the arrow keys, or with the changed parts outlined.
  - A difference is often what the update is for, so nothing is ever put back because
    of a picture. You decide: **Open the page**, or put the earlier version back if the
    site kept one.
  - When a picture didn't work, the job says why, and says nothing about how the page looks.
  - It adds about a minute per site. Turn it off for one job in the review, or for all
    under **Pictures of updates** in Settings, where you can also delete the pictures.
- **Update rules** decide what is left alone and when updates may run. Set them for
  every site in Settings, or for one site under Sites.
  - **Ignore** an update from its menu: this version, or every version, on one site
    or on all. WordPress can be ignored one version at a time. **Stop ignoring** is
    beside the update and in Settings.
  - **Wait before updating** holds a new version for up to 30 days, counted from the
    day WP Sites HQ first saw it. A version that fixes a known vulnerability doesn't
    wait, unless you change that. If the last security scan is missing, incomplete or
    older than two days, the app can't tell, so the update waits and says why.
    **Don't wait** lets one version through.
  - **Only update between** two times, on the days you pick. Outside those hours the
    button says when your updates will start. They are listed under **Waiting for
    the update window**, where you can **Run now** or **Cancel**. Going back to an
    older version, translations and replacing a plugin from a zip wait too.

  What a rule holds is under **On hold** on Updates, with the reason. It isn't
  counted as waiting, and **Update all** leaves it out. Security still shows the
  problem.
- **After a night of updates**, look at the bell. It lists a site whose page broke and
  couldn't be put back, sites that look different by their pictures, and updates that missed
  their window.
- **Plugins** and **Themes** show every plugin and theme across your sites in
  one table. Install from WordPress.org, a zip or a saved bundle.
- **Content** edits posts, pages and any custom post type without breaking
  their blocks, and publishes one post on several sites.
- **Monitoring** checks every home page every 5 minutes while WP Sites HQ is
  open, plus certificate and domain expiry. Closing the window keeps it in the
  tray, still checking. A home page that fails is tried again after 20 seconds and
  40 seconds later; until then the site says "Checking again", and only three
  failures in a row mean down. "Not found" (404) counts as down. A site that
  answers but refuses the check (401, 403 or 429) is up, with a note. When this
  computer is offline, checks pause and every site keeps its last known state.
- **Alerts**, the bell at the top, lists what needs you until it is fixed. Each
  problem is told once with a notice on this computer, and new ones found together
  share one notice:
  - a site goes down, and once more when it is back up;
  - WordPress, a plugin or a theme gets a known vulnerability (one rated low is
    listed, not told). WordPress is one alert on each site, however many its
    version has;
  - a certificate ends within 14 days, again at 3 days, and when it has ended;
  - a domain ends within 30 days, again at 7 days, and when it has ended;
  - a site needs you to sign in again.

  A site that keeps going down and up is told as that, and you hear again once it
  has stayed up for an hour. **Don't remind me** hides one problem until it is
  fixed. **Past** keeps what is over for 90 days. In Settings, under **Notices**,
  choose which kinds are told and send yourself a test notice.
- **Alerts elsewhere**, in Settings, sends the same alerts by email, Slack, Discord or Telegram.
  Add as many as you like, and choose the kinds for each:
  - **Email** goes through your own mail server, on port 465 or 587. For Gmail, iCloud,
    Yahoo and Fastmail the server is filled in. They want an app password, not your
    normal one. Google makes them only when 2-Step Verification is on.
  - **Slack** and **Discord** need a webhook address, which you make there and paste
    here. The dialog says where.
  - **Telegram** uses a bot of your own. Write **/newbot** to @BotFather in Telegram, answer
    its questions, and paste the token it gives you. Then choose **Only me** or **A group**,
    press **Open Telegram**, and press Start there: the chat shows up in WP Sites HQ, and
    you confirm it. For a channel, make the bot an administrator and type the channel's
    name, like @mychannel, or its ID.
  - **Save and send a test** saves only when the test went out. A new one gets nothing
    old: only what comes up from then on.
  - Each row says how it goes: when it last worked, when it tries again, or why it
    stopped. If a service refuses for good, that row turns off and Alerts tells you.
- **Site tools** lists what Classic Monks Pro knows on all your sites at once:
  - **Broken links**: where each one is and what is wrong with it. **Replace** changes every
    copy of it on that page and can be undone. **Maybe** has the links that refuse a site's
    check but often work for people.
  - **Emails**: what each site sent and what failed, with the reason. **Send again** is there for
    a failed one and asks first, because it goes to the same people.
  - **Scheduled tasks**: what WordPress will run and when. Run one now, or delete it. A task more than
    10 minutes late is marked, and the app says when a site's tasks don't run at all.
  - **Snippets**: the code in each site's Code Manager, on or draft. One button opens it there, also on a
    site where white label moved it.
- **Security** compares each site's WordPress, plugins and themes with the known
  vulnerabilities once a day. WordPress is one problem on each site, because one
  update deals with all of them. Open the row for the full list; those that need
  no account come first. It says which version your site is offered and how many
  known vulnerabilities that one still has.
- **Backups** copies a site's files and database to this computer, encrypted, when you
  ask for it or on a schedule, and before an update. It says what isn't in a backup, and reads each one back from the disk.
  **Restore** puts a site back as it was, and can be undone for 24 hours. Save
  the recovery key somewhere else: without this computer, only that key opens them. See
  [Backups](backups.md).
- **Reports** makes a monthly report for each client. Pick the month, choose
  **Make the report**, and see the pages as they will be saved. Beside them, choose
  what is in the report, write your note and what you suggest next, and set your
  logo, name and colour for every report or for this client only. **Save as PDF**
  puts the PDF, and the same report as a web page, in Downloads. Each one is kept
  under **Past reports**; **Make again** says which numbers have changed since.
- **A report every month.** Under **Reports**, **To review**, choose **Set one up**, pick the
  client, a day and an hour, the email account it is sent from and who gets it. On that day
  the report about the month before is made. It waits under **To review**, and Alerts tells you.
  - **Review and send** shows the pages of the very file that will be sent, beside the email.
    Change the words for this time, or **Change the report** itself: then a new file is made
    and shown to you first. The button names who gets it.
  - **Send it by itself** can be chosen once you have reviewed and sent one report to that
    client. It goes out only when nothing is missing in it. A site that is down, needs a new
    sign-in, wasn't checked for a day or more, or couldn't be read is a hole: that report waits
    for you and says why. Other people, another account or another choice about the copy to you
    need a new review first.
  - A client gets a month's report once. To send it again you press the button yourself, and
    the app says when it was sent before.
  - If a mail server says no for now, the app tries again after an hour and then the next
    morning at 9. After that, or when the server refuses for good, it waits for you.
  - The first report comes on the next such day. **Make it now** makes last month's at once, and
    a month that was missed.
- **What a report says.** A day this computer was off is shown as not measured,
  never as up. Something that couldn't be read says so in its own place. An update
  that was rolled back isn't counted as made. A month that isn't over is reported up
  to today. The "Hello world!" post a new WordPress starts with isn't listed. Files
  that differ from WordPress.org's copies are told to you beside the pages, not to
  your client.
- **Settings** sets the theme, text size and row height, what reports read from,
  which notices you get,
  checks for a new version of WP Sites HQ, and can start the app with this
  computer, in the tray.

Everything works from the keyboard. Results appear as notes in the corner, so
nothing on the screen moves under your pointer.
