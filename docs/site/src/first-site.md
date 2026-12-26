# Add your first site

Open WP Sites HQ and choose **Add a site** (or press `a` on Sites). Write the
site's address, like `https://example.com`.

## With Classic Monks

1. Pick **Classic Monks** and press **Open the sign-in page**.
2. Your browser opens the site's sign-in page. Sign in as an administrator.
3. Tick the tool groups WP Sites HQ may use. With none ticked it can't do
   anything.
4. Tick **This is my WP Sites HQ app (operator)** (Classic Monks Pro and older
   plugins may name the app differently), then press **Connect**.
   This lets the app window make changes without asking the site each time;
   AI agents never get this.
5. Come back to WP Sites HQ. The site appears on its own.

## Basic mode (no Classic Monks)

1. On the site, go to **Users > Profile > Application Passwords**, give it a
   name like "WP Sites HQ" and press **Add New Application Password**. Copy
   the password.
2. In WP Sites HQ pick **Basic mode**, write your WordPress user name and paste
   the application password, then press **Add the site**.

The password is encrypted on your computer and never shown again. If the site
refuses it although it is right, the host may strip the `Authorization`
header; ask the host to pass it through, or use Classic Monks.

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
| The site sends visitors to another address | Add the site with that address. |

You can also start it from a connected site that needs a look (**Check the
connection**), from **Settings > Help** (**Check this computer**), or with
**Check a connection** in the search box at the top.

**Copy the report** copies the result as text to your clipboard, for your host
or for a [bug report](https://github.com/joychetry/wp-sites-hq/issues/new/choose).
It has the site's address and no passwords. **See what's in it** shows it first.
WP Sites HQ sends it nowhere.

In a terminal, `wpshq doctor https://example.com` tries the same steps up to the
plugin and its sign-in page.
