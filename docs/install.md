# Install WP Sites HQ

WP Sites HQ is free and runs on macOS, Windows and Linux. Download the file
for your computer from the
[releases page](https://github.com/joychetry/wp-sites-hq/releases/latest).

The installers are **not signed** yet (signing costs money every year, and the
project will pay for it once it is used enough). Your computer warns you the
first time you open an unsigned app. The steps below get you past that warning,
once. Every installer is built in the open from this repository by
`.github/workflows/release.yml`.

| Your computer | File to download |
|---|---|
| Any Mac (Apple silicon or Intel) with macOS 11 or newer | `WP.Sites.HQ_<version>_universal.dmg` |
| Windows 10 or 11 | `WP.Sites.HQ_<version>_x64-setup.exe` (or the `.msi`) |
| Ubuntu, Debian, Mint, Pop!_OS | `WP.Sites.HQ_<version>_amd64.deb` |
| Fedora, openSUSE, RHEL | `WP.Sites.HQ-<version>-1.x86_64.rpm` |
| Any other Linux (Arch too) | `WP.Sites.HQ_<version>_amd64.AppImage` |

The Windows and Linux files are for 64-bit Intel and AMD computers, not for ARM.

If macOS says WP Sites HQ needs Rosetta, or won't work with a future version
of macOS, you have the old Intel-only build: download the universal `.dmg`, or
update from inside the app.

Your sites need WordPress 7.1 or newer.

## macOS

1. Open the `.dmg` and drag **WP Sites HQ** onto the **Applications** folder beside it.
2. Open WP Sites HQ from Applications. macOS says it can't check the app for
   malicious software and offers **Done** or **Move to Trash**. Choose **Done**.
3. Open **System Settings > Privacy & Security**. Scroll down to **Security**.
   You see "WP Sites HQ was blocked to protect your Mac". Click **Open Anyway**.
4. Confirm with your password or Touch ID, then click **Open Anyway** again.

macOS may ask for this again with a version you downloaded yourself. On macOS 15 (Sequoia) and newer, Control-click >
Open no longer skips the warning; System Settings is the only way.

The macOS build is ad-hoc signed, which is what lets macOS offer **Open
Anyway**. If it says "WP Sites HQ is damaged and can't be opened" instead
(older builds, or a download that lost its signature), the app isn't damaged:
click **Cancel**, run this in **Terminal**, then open it again.

```sh
xattr -cr "/Applications/WP Sites HQ.app"
```

The first time WP Sites HQ saves a site, macOS asks whether it may use your
keychain. Click **Always Allow**. Because the app isn't signed, macOS may ask
again after an update.

**Command line (`wpshq`, for AI apps):**

```sh
sudo ln -sf "/Applications/WP Sites HQ.app/Contents/MacOS/wpshq" /usr/local/bin/wpshq
```

## Windows

1. Run `WP.Sites.HQ_<version>_x64-setup.exe`. If your browser warns that the
   file isn't commonly downloaded, choose **Keep** (Edge: **...** > **Keep** >
   **Show more** > **Keep anyway**).
2. Windows SmartScreen shows "Windows protected your PC". Click **More info**,
   then **Run anyway**.
3. The installer puts WP Sites HQ in your user folder, so it doesn't need
   an administrator. The `.msi` installs for every user and asks for one.

Microsoft Defender or SmartScreen may flag the unsigned installer by its
machine-learning heuristics (names ending in `!ml`, such as
`Trojan:Win32/Bearfoos.A!ml`): it is guessing from the file's shape, not
matching known malware. Check the file (see [Check a download](#check-a-download));
if it checks out, it's a false positive, and you can report it to Microsoft at
<https://www.microsoft.com/en-us/wdsi/filesubmission> (choose "Incorrectly
detected as malware").

**Command line (`wpshq`, for AI apps):** `wpshq.exe` sits next to
`wp-sites-hq.exe` in the install folder (right-click WP Sites HQ in the
Start menu > **Open file location** shows it). Add that folder to your PATH:
Start > "Edit environment variables for your account" > Path > Edit > New.

## Linux

WP Sites HQ keeps its master key in the Secret Service, so GNOME Keyring or
KWallet must be installed and unlocked (most desktops start one at login; on a
bare window manager install `gnome-keyring` and start it with your session).
Without one, WP Sites HQ opens but can't save a site: it says it couldn't use the
system keychain.

**Debian, Ubuntu and friends:**

```sh
sudo apt install ./WP.Sites.HQ_<version>_amd64.deb
```

**Fedora** (on openSUSE the same with `zypper`):

```sh
sudo dnf install ./WP.Sites.HQ-<version>-1.x86_64.rpm
```

Both put WP Sites HQ in your app menu and `wpshq` on your PATH
(`/usr/bin/wpshq`).

**AppImage (any distribution):**

```sh
chmod +x WP.Sites.HQ_<version>_amd64.AppImage
./WP.Sites.HQ_<version>_amd64.AppImage
```

If it says FUSE is missing, install `libfuse2` (Debian, Ubuntu) or `fuse2`
(Arch). To get the `wpshq` command out of the AppImage:

```sh
./WP.Sites.HQ_<version>_amd64.AppImage --appimage-extract usr/bin/wpshq
install -m 755 squashfs-root/usr/bin/wpshq ~/.local/bin/wpshq && rm -r squashfs-root
```

The app needs WebKitGTK 4.1, which the `.deb` and `.rpm` pull in and the
AppImage carries.

## Check a download

Every installer and update file released after 0.5.2 carries a signed record from
GitHub of the exact workflow run that built it. With the
[GitHub CLI](https://cli.github.com) installed, check a file before you open it:

```sh
gh attestation verify WP.Sites.HQ_<version>_x64-setup.exe -R joychetry/wp-sites-hq
```

"Verification succeeded" means the file is byte for byte what this
repository's release workflow built. Anything else: don't open it.

## Updates

WP Sites HQ checks GitHub for a new version when it starts and every 6 hours, and tells you
when one is ready. Install it in **Settings > Updates for WP Sites HQ**. Every
update is signed; WP Sites HQ checks the signature before it installs
anything, and refuses an update that doesn't match. Nothing installs without
your click, unless you turn on **Install updates automatically** there.

- macOS and the AppImage replace themselves and restart.
- Windows runs the new installer and restarts.
- `.deb` and `.rpm` ask for your password to install the new package.

Your sites, settings and history stay through every update.

### The copy from before an update, and going back

A new version can change how the database (`monks.db`) is laid out. The first
start after such an update keeps a copy of it as it was,
`monks-before-update.db`, in the same [data folder](#uninstall). There is one:
the next update that changes the database replaces it. It is as large as the
database: a few MB with a handful of sites, about 300 MB with 300 sites and two
months of checks. Without room for the copy the app changes nothing, says how
much it needs, and starts once there is room. You can delete the file when you
are happy with the new version. If an update is cut off, by a power cut or a
full disk, the next start does it again from the beginning. Nothing is lost.

An older version doesn't open a database a newer one has changed. It says that
it was made by a newer WP Sites HQ, and leaves it as it is. To go back:

1. Quit WP Sites HQ, also from its icon in the tray or menu bar.
2. In the data folder, move `monks.db` somewhere else, with `monks.db-wal` and
   `monks.db-shm` if they are there.
3. Rename `monks-before-update.db` to `monks.db`.
4. Install the older version and open it.

It then knows what it knew before the update, and nothing from after it. Some
sites may ask you to sign in again, because a site gives the app a new sign-in
now and then and stops taking the old one. Backups made since stay in their
folder; the older version doesn't list them.

To keep a copy of your own before an update, quit the app and copy the whole
data folder. The key to the sign-ins in it is in your system keychain, so the
copy opens on this computer, for this user, and nowhere else.

## Uninstall

Remove the app the usual way (drag it to the Trash; Windows Settings > Apps;
`sudo apt remove wp-sites-hq` or `sudo dnf remove wp-sites-hq`; delete the
AppImage). Your data stays in the data folder until you delete it:

| System | Data folder |
|---|---|
| macOS | `~/Library/Application Support/com.goodmonks.wpsiteshq` |
| Windows | `%APPDATA%\com.goodmonks.wpsiteshq` |
| Linux | `~/.local/share/com.goodmonks.wpsiteshq` |

Remove each site in the app first (Sites > **Remove from WP Sites HQ**) if you want the sites to
forget WP Sites HQ too: that ends its connection on each site with a plugin. The application password of a
site in Basic mode stays until you revoke it there, in your WordPress profile. The master
key stays in your keychain under `com.goodmonks.wpsiteshq`; delete it
there. Turn off "Start WP Sites HQ when this computer starts" in Settings before you
remove the app, so your system has no entry left for it.
