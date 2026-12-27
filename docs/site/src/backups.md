# Backups

WP Sites HQ copies a site's files and its database to this computer, encrypted.
Nothing goes to us, and no site gets a password to your disk.

## The first backup

Open **Backups** and choose **Back up a site**.

1. **What to copy.** The app asks the site how many files and tables it has, how big
   it is, and what won't be in the backup and why. It measures how fast the site
   answers and says about how long the first backup takes.
2. **Where.** All backups go to one folder. The app suggests one of its own; choose
   another, for example on a disk you can take away. If the folder you pick has files
   in it, the app makes a folder called "WP Sites HQ backups" inside.
3. **Recovery key.** See below. The backup already runs while you save it.

You can close the window: a backup goes on in the tray. The next backup of the same
site copies only what changed. Two sites are backed up at a time, and never while a
job runs on the same site.

## On a schedule

Open a site under **Backups** and choose **Every day** or **Every week**, the hour, and
for a week the day. It is off until you do. Scheduled backups run one after another,
while WP Sites HQ is open or in the tray.

If this computer was off or asleep at that time, one backup is made when it is back,
however many were missed. If one fails, it is tried once more an hour later.

## How many are kept

For sites with a schedule, the app deletes old backups by itself: right after a new
complete one, never before. Under **Settings > Backups** you set how many stay. At
first that is every backup of the last 7 days, then one a week for 4 weeks and one a
month for 3 months. Backups from before an update stay 7 days. Only days, weeks and
months that have a backup are counted, so a computer that was off for a month loses
nothing.

- The newest complete backup is never deleted.
- **Keep**, on a backup, means it stays until you delete it.
- A failed or incomplete backup never takes the place of a good one.
- If the app can't read the whole list of what is there, or the clocks of this computer
  and the site are more than a day apart, it deletes nothing.
- Backups of a site without a schedule stay until you delete them.

When you lower the numbers, or give a schedule to a site that has old backups, the app
first says how many will go, and asks.

## Before an update

The app backs a site up before it updates it, when there is no complete backup of the
last 24 hours. This is for sites you already back up: it doesn't start the first backup
of a site by itself. Under **Settings > Backups** you can choose **Always** or **Never**,
and in the review of an update you can choose for that one time.

If the backup fails, that site's updates don't run. You can try again, or choose **Run
without a backup**.

## Restore a site

Open a site under **Backups** and choose **Restore** beside a complete backup.

1. **What to restore.** Everything, only the files, or only the database. The app asks the
   site what it got since the backup, for example 3 orders and 12 comments. With the
   database, those will be gone. Changes to posts and settings that were there already
   can't be counted.
2. **The site's name.** Type it to go on, so the wrong site isn't restored by a slip.
3. **The restore.** The app compares the site with the backup and sends only what is
   different. All of that waits beside the site, which goes on running. Then the site is
   switched: visitors see a maintenance page while files and tables change places.
4. **Have a look.** Open the site and see if it is what you wanted. You have 24 hours to
   choose:
   - **Keep it** deletes what was there before the restore. What was new since the backup
     is lost for good.
   - **Undo the restore** puts back exactly what was there right before it. The app first
     says what is new since the restore, because that goes.
   - If you do nothing, the restore is kept after 24 hours.

Restoring everything also removes files that aren't in the backup, such as ones an
attacker left. `wp-config.php` on the site stays as it is, unless you ask for the one in the
backup. What a backup leaves out, such as another site in a folder below or the backups of
other plugins, stays where it is.

The sign-ins of today stay too. The app and your AI apps don't need a new sign-in, get
nothing they didn't have before the restore, and a connection you ended since the backup
stays ended.

### If it stops

The app reminds you at the top of the window until the restore is finished, also after a
restart. Until then updates and backups of that site wait, and AI apps can't change it.

- **Before the switch** the site is as it was. **Continue**, or **Discard** what was sent.
- **In the switch** visitors may see the maintenance page. **Continue** finishes it, **Put
  everything back** undoes it. Both can be pressed again if they stop too. WordPress stops
  showing the maintenance page by itself after 10 minutes, so don't leave it like this.
- If something can't work on that site, for example a full disk or a database that doesn't
  know a table's format, the app says what, removes what it sent, and the site is as it was.

### What a restore needs

- A complete backup, and a site that works, at the address the backup is from. Sites that
  are down or empty, and networks of sites, can't be restored yet.
- The WP Sites HQ plugin on the site, in a version that can restore. If it is older, the app says so.
- An address that begins with https.
- Free space on the site's disk for a second copy of what changes, and of the database
  twice. The app measures it first.
- A host that lets one new PHP file answer. Some security plugins block that; the app says so.

If the backup holds an older WP Sites HQ plugin, the site has that one again after the
restore. The app tells you to update it.

## Another folder, another computer

**Move to another folder**, in Settings, copies your backups, reads them back, switches,
and only then deletes the old ones. If it is stopped, or this computer goes off, the
old folder is still whole, or the new one is, and the app knows which.

**Open a backup folder** opens the folder of another computer with its recovery key, for
example when that computer is lost. You see its sites and backups, and nothing in it
is changed. If it has backups made with different keys, the app says which sites this
one opens. Choose **Use this folder here** to go on with it on this computer: new
backups go there, and old ones are deleted by the rules above. That needs a computer
that has no backups with another key.

Two computers can use the same folder, for example on a network disk. Only
one works on a site's backups at a time. The other says so, and a scheduled backup is
tried again an hour later. Each deletes only the backups it made or took over.

## When backups go wrong

Alerts tells you once when a site's backups keep failing or stopped happening, when an
update didn't run because its backup failed, and when the backup folder isn't there.
After this computer was off, one notice says that backups are catching up. In
**Notices** and **Alerts elsewhere** the kind is called **Backups**.

## The recovery key

Your backups can be opened by this computer, and by one more thing: the recovery key,
13 groups of four letters and digits. **If this computer is lost or its keychain is
reset, only that key opens your backups.** Nobody can make it again, not even us.

Write it down or put it in a password manager you can open on another device, not only
on this computer. Whoever has it can read your backups. You find it again under
**Settings > Backups > Show the recovery key**.

## What the words mean

- **Checked**: everything in the backup was read back from the disk and is as it was
  written. This happens at the end of every backup, for what is new, and for all of it
  every 30 days. **Check** does it now.
- **Complete, with a note**: the site can be rebuilt from it, but something you may
  want to know about isn't in it. Open it and choose **What's in it**.
- **Not complete**: something every site needs is missing, a table couldn't be read,
  or parts of it can't be read back from the disk. Don't count on this one.
- **Failed**: it didn't get to the end. The reason is beside it, with the last backup that
  is still good.
- **Stopped**: what it has stays, and **Go on** continues from there. If the
  database was begun more than 15 minutes before, it is read from the start again, so
  its tables belong together. The same happens after a crash or a power cut.

## What isn't in a backup

The app names what it left out in every backup, under **What's in it**. Usually:

- caches, temporary files, error logs, version history (`.git`) and `node_modules`;
- backups other plugins made;
- the sign-ins of connected apps, so a backup can't be used to sign in to your site;
- links to places outside the site, and folders outside WordPress that only a setting
  names;
- database views and triggers.

A site that people use while it is copied changes meanwhile. A file that changed is
read again, up to three times. A table is read in parts: for one without a key, rows
that came or went can be missing or be in it twice, and the backup says so.

## Space

The app stops before the disk is full: it leaves 100 MB free. A backup that doesn't fit
fails and the ones you have stay good. The same content is kept once, so ten backups of
a site take little more than one. Without a schedule nothing is deleted by
itself: delete the ones you don't need.

If the folder is on a disk that isn't connected, the app says so and deletes nothing.
Connect the disk and go on.

When you remove a site from WP Sites HQ, its backups stay on this computer, unless you
choose **Delete them too**.

## What it needs

- The WP Sites HQ plugin on the site, in a version that can make backups. Basic mode
  can't.
- This computer on and online, with WP Sites HQ open or in the tray.
- AI apps can't list, start, skip, read, delete or restore backups, and never see the recovery
  key. When you confirm an update an AI app planned, the backup before it is made as you
  set it, whatever the plan says.
