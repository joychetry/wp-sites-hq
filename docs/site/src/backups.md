# Backups

WP Sites HQ copies a site's files and its database to this computer, encrypted.
Nothing goes to us, and no site gets a password to your disk.

> Restoring comes with the next update. Until then a backup can be made, checked
> and deleted, but the app can't put it back on a site yet.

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
- **Stopped**: what it has stays, and **Go on** continues from there. After a day, the
  database is read from the start again, so its tables belong together. The same
  happens after a crash or a power cut.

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
a site take little more than one. Nothing is deleted by itself: delete the ones you
don't need.

If the folder is on a disk that isn't connected, the app says so and deletes nothing.
Connect the disk and go on.

When you remove a site from WP Sites HQ, its backups stay on this computer, unless you
choose **Delete them too**.

## What it needs

- The WP Sites HQ plugin on the site, in a version that can make backups. Basic mode
  can't.
- This computer on and online. Backups start when you start them: there is no
  schedule yet.
- AI apps can't list, start, read or delete backups, and never see the recovery key.
