# Add your first site

The first time you open WP Sites HQ it takes you through this. To add another
site later, choose **Add a site** (or press `a` on Sites).

## The first time

1. **Add your first site.** Write its address and press **Look at the site**. The
   app opens the home page as a visitor would and shows what it finds: whether the
   site answers, its WordPress version, the plugin, and anything in the way. Beside
   that is the one way in that fits: sign in through the plugin, install the plugin
   first, use Basic mode, or fix what stops it. Nothing on the site is changed.
2. **First check.** The home page, the updates and the known vulnerabilities are
   read once. You can continue before it is over.
3. **What we found.** The most important thing first, with a button to where you
   deal with it.
4. **Keep watch.** Whether the app starts with your computer, and whether it tells
   you when a site goes down. **Send a test notice** shows if your computer lets
   notices through.
5. **Your reports.** Your name, logo and colour for client reports. Optional.

Every step can be skipped, and you can close the window at any of them: the next
start carries on there. **Go through the first steps again** is in Settings, under
**Setup list**.

### Look around with demo sites

No site to hand? **Look around with demo sites** shows the app with five made-up
sites. A bar says so on every page. They exist only while you look: nothing is saved
or sent, AI apps can't see them, and your own sites are not on screen until you
leave. Pages that need a site that answers, such as Content and Reports, say so
instead.

### Import a list of sites

Choose **Import a list** in the setup list on Overview, or **Import a list of sites**
in the search box. It reads a CSV file with one site on each line, or the file
MainWP makes under Export Sites. You see each line before anything is added. Only
addresses, names, tags and clients are read: passwords and keys in such a file are
never kept or shown. Then sign in to each site from Sites.

## Add a site

Write the site's address, like `https://example.com`, and choose how to connect.

## With a plugin

This is for a site with the WP Sites HQ plugin, Classic Monks or Classic Monks Pro. If it has none, get the
[WP Sites HQ plugin](https://github.com/joychetry/wp-sites-hq-plugin/releases/latest) and turn it on there
first. The first steps and the connection check can download it for you.

1. Pick **WP Sites HQ plugin** and press **Open the sign-in page**.
2. Your browser opens the site's sign-in page. Log in as an administrator.
3. Tick the tool groups WP Sites HQ may use. With none ticked it can't do
   anything.
4. Tick **This is my WP Sites HQ app (operator)** (Classic Monks Pro and older
   plugins may name the app differently), then press **Connect**.
   This gives the app every tool group and lets its window make changes without asking the site each time.
   AI agents never get this.
5. Come back to WP Sites HQ. The site appears on its own.

Some plugins send everybody to the home page or their account after the login. If that
happens, you are logged in now: choose **Open the page again** in WP Sites HQ, and the
browser goes to the page with **Connect**.

## Basic mode (no plugin)

1. On the site, go to **Users > Profile > Application Passwords**, give it a
   name like "WP Sites HQ" and press **Add New Application Password**. Copy
   the password.
2. In WP Sites HQ pick **Basic mode** and press **Next**. Write your WordPress username and paste
   the application password, then press **Add the site**.

The password is encrypted on your computer and never shown again. If the site
refuses it although it is right, the host may strip the `Authorization`
header; ask the host to pass it through, or connect through the plugin. You can
[change to the plugin](everyday.md#from-basic-mode-to-the-plugin) at any time.

## If something goes wrong

- **"This site's certificate isn't trusted by your computer"**: the site's
  HTTPS certificate isn't one your operating system trusts. Fix the certificate,
  or trust your local development CA in the system (WP Sites HQ uses the
  system's trust store).
- **"Update WordPress to 7.1 or newer first"**: WP Sites HQ only works with
  WordPress 7.1 and newer.
- **"Sign in again"** on a site: its saved sign-in expired or can't be read.
  Choose **Sign in again**; groups, tags and notes stay.

## When it doesn't connect

When adding a site fails, press **Find out why** under the message. The
**Connection check** tries each step a connection needs and stops where it
fails. Nothing on the site is changed.

1. It checks this computer first, then the site: its name, its certificate, a
   folder password, WordPress and its version, the REST API, the plugin, and
   the sign-in page.
2. The first problem opens by itself with **What to do**, and a button when
   WP Sites HQ can help: use the right address, fill in the folder password,
   download the plugin, or copy a message for your host.
3. Fix it, then press **Check again**. **Back to adding the site** returns you
   to the form with everything you typed.

| It says | What it means |
|---|---|
| A firewall or the host blocks the REST API | A security plugin or your host turns the app away. Allow WP Sites HQ there, or send your host the message it gives you. |
| No WP Sites HQ plugin found | Install the plugin, or use Basic mode. |
| The plugin is there, but its connection is off | Switch the connection on in the plugin's settings on the site. |
| The site sends visitors to (another address) | Add the site with that address. |

You can also start it from a connected site that needs a look (**Check the
connection**), from **Settings > Help** (**Check this computer**), or with
**Check a connection** in the search box at the top.

**Copy the report** copies the result as text to your clipboard, for your host
or for a [bug report](https://github.com/joychetry/wp-sites-hq/issues/new/choose).
It has the site's address and no passwords. **See what's in it** shows it first.
WP Sites HQ sends it nowhere.

In a terminal, `wpshq doctor https://example.com` tries the same steps up to the
plugin and its sign-in page.
