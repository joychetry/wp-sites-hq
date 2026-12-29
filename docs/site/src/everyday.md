# Everyday use

The pages of the app are in the bar on the left. This is about the ones you look at every day.
The others have a page of their own:

- [Updates, plugins and themes](updates.md)
- [Content, media and people](content.md)
- [Clients, costs and reports](reports.md)
- [Backups](backups.md)
- [AI apps](ai.md)

A number beside a page in the bar counts what needs you there. A page without a number needs nothing.

**Ctrl K** (Cmd K on a Mac) opens the search box. It finds every page, action, site, plugin,
theme, post and client, and the cards of Settings, by a few letters.

## Overview

It says what needs you today: sites that are down, updates, security problems, reports to look at and
changes waiting for approval. Each has a button to the place where you deal with it.

**Set up the rest when you like**, at the top, lists what is left: your other sites, a client, a first
report, an AI app, a backup on a schedule. Each line is ticked when it is really done. **Hide this
list** puts it away, and the switch under **Setup list** in Settings brings it back.

## Sites

- Show all of them, only those that need attention, or those that are down or up. **Filter sites** finds
  one by its name.
- Pick a site to see its details beside the list. **Log in to the dashboard** opens its WordPress
  dashboard without a password, **Open the site** its home page, and **Check again** reads it anew.
  A site in Basic mode has no login by one click.
- Under **Organise** give it a group and tags, and under **Notes** write what you want to remember.
- For several sites at once, tick them, choose a group under **Move to group** and press **Apply**.
- **Pages to check after an update**: see [Updates](updates.md#each-update-is-checked).
- **Folder password**: if your host asks for a name and a password before the site opens, save them here, so
  the checks get through.
- **Remove from WP Sites HQ** takes the site off the list. Nothing on it is deleted.

### From Basic mode to the plugin

Pick the site. **Download the WP Sites HQ plugin** puts it in your Downloads folder, and
**Open the upload page** goes to the place in WordPress where you install it. Turn it on there, come back
and press **Connect through the plugin**. Groups, tags and notes stay.

### Your list of sites

Under **Your data** in Settings, **Export as JSON** and **Export as CSV** save your sites with their
groups, tags, clients and costs, never a password. **Import a JSON or CSV file** reads one back. To
add sites from another tool, see [Import a list of sites](first-site.md#import-a-list-of-sites).

## Monitoring

Every home page is loaded every 5 minutes while WP Sites HQ runs, and certificates and domains are watched
too. Closing the window keeps the app in the tray, still checking. On a desktop without a tray, closing the
window quits it.

- A home page that fails is tried again after 20 seconds and 40 seconds later. Until then the site says
  "Checking again", and only three failures in a row mean down.
- "Not found" (404) counts as down. A site that answers but refuses the check (401, 403 or 429) is
  up, with a note.
- When this computer is offline, checks pause and every site keeps its last known state.
- **Test speed** asks Google PageSpeed about a site. That works only for sites anyone can open.

## Security

It compares each site's WordPress, plugins and themes with the known vulnerabilities once a day.
WordPress is one problem on each site, because one update deals with all of them. Open the row for the
full list; those that need no account come first. It says which version your site is offered and how many
known vulnerabilities that one still has.

It also shows plugins that WordPress.org closed or nobody released for two years. On sites with a current
WP Sites HQ plugin or Classic Monks Pro it compares the files with WordPress.org's copies.

## Alerts

The bell at the top lists what needs you until it is fixed. Each problem is told with a notice on this
computer, and new ones found together share one:

- a site goes down, and once more when it is back up;
- WordPress, a plugin or a theme gets a known vulnerability (one rated low is listed, not told);
- a certificate ends within 14 days, again at 3 days, and when it has ended;
- a domain ends within 30 days, again at 7 days, and when it has ended;
- a site needs you to sign in again;
- an update broke a page and it couldn't be put back;
- updates missed their window;
- sites look different by their pictures after updates that ran by themselves;
- backups fail or stop happening;
- a client report waits for you;
- a place under **Alerts elsewhere** stopped working.

A site that keeps going down and up is told as that, and you hear again once it has stayed up for an
hour. **Don't remind me** hides one problem until it is fixed. **Past** keeps what is over for 90 days. In
Settings, under **Notices**, choose which kinds are told, and press **Send a test notice** to see if your
system lets them through.

### Alerts by email, Slack, Discord or Telegram

**Alerts elsewhere**, in Settings, sends the same alerts away from this computer. Add as many places as
you like, and choose the kinds for each.

- **Email** goes through your own mail server, on port 465 or 587. For Gmail, iCloud, Yahoo and
  Fastmail the server is filled in. They want an app password, not your normal one. Google makes them
  only when 2-Step Verification is on.
- **Slack** and **Discord** need a webhook address, which you make there and paste here. The dialog says
  where.
- **Telegram** uses a bot of your own.
  1. Write **/newbot** to @BotFather in Telegram, answer its questions, and paste the token it gives you.
     Press **Check the token**.
  2. Choose **Only me** or **A group** and press **Open Telegram**. For yourself, press Start there. For a
     group, pick the group.
  3. The chat shows up in WP Sites HQ. Press **Yes, use this chat**.

  For a channel, make the bot an administrator and type the channel's name, like @mychannel, or its ID.

**Save and send a test** saves only when the test went out. If it doesn't, **Save without a test** keeps
what you typed. A new place gets nothing old: only what comes up from then on. Each row says how it goes:
when it last worked, when it tries again, or why it stopped. If a service refuses for good, that row turns
off and Alerts tells you.

## Settings

| Card | What is there |
|---|---|
| This computer | Start with this computer, in the tray |
| Look | Light or dark, text size, density |
| Setup list | Show the list on Overview, or go through the first steps again |
| Notices | Which kinds are told, and a test |
| Alerts elsewhere | Email, Slack, Discord and Telegram |
| Update rules | [What waits, and when updates may run](updates.md#update-rules) |
| Pictures of updates | [Which browser takes them, and deleting them](updates.md#pictures-before-and-after) |
| Backups | [The folder, how many are kept, the recovery key](backups.md) |
| Reports | A way to the report, where logo, name and colour are set |
| Data sources | [Google Search Console and AgentedSEO](reports.md#search-numbers) |
| Your data | Export and import your list |
| Updates for WP Sites HQ | **Check for a new version**, and **Install updates automatically** |
| Help | **Check this computer**, when sites don't connect |

After an update from an earlier version, **What's new in version 1** opens once.

The app can be used with the keyboard alone. Results show as short notes in the corner, so nothing on
the screen moves under your pointer.
