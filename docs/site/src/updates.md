# Updates, plugins and themes

Updating needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site. A site in Basic
mode can't do it.

## Update your sites

1. Open **Updates**. It lists every update on every site.
2. Tick what you want, or take all of them.
3. Review the plan: what changes on which site, from which version to which. Nothing has been changed yet.
4. Confirm, and watch each change finish. Anything that fails says why, and only the failed changes are
   offered again.

**What's new**, in the menu on each update, shows what changed between your version and the offered one,
in the maker's own words. It is there for WordPress and for plugins from WordPress.org.

A [backup before the update](backups.md) can be made first, by itself.

## Each update is checked

The home page is loaded before and after each update, by the site itself and from this computer. Under
**Sites**, add up to five more **Pages to check after an update**, like `/shop/`. If one breaks, the plugin
or theme is put back.

- **Rolled back** means that the page was loaded again after that and works.
- **Not run** means that the change was never sent. The line says why, for example because an earlier one
  broke the site.
- WordPress itself can't be put back. The app says what broke and stops the other WordPress updates of
  that job.

## Go back to an earlier version

- **A plugin:** open it in **Plugins**, and on the site choose **Roll back** to the version before, or
  **Choose an older version**.
- **A theme:** choose **Roll back** in **Themes**. That is the version from before its last update.

## Pictures before and after

With Chrome, Edge, Chromium or Brave on this computer, the app takes a picture of the pages it checks,
before the first change on a site and after the last. The job then says for each site "Looks the same",
"Small changes" or "Looks different".

- **Compare** opens the pictures: side by side, one over the other with a line you drag or move with the
  arrow keys, or with the changed parts outlined.
- A difference is often what the update is for, so nothing is ever put back because of a picture. You
  decide: open the page, or roll back if the site kept an earlier version.
- When a picture didn't work, the job says why, and says nothing about how the page looks.
- It usually adds about a minute for each site. Turn it off for one job in the review, or for all under
  **Pictures of updates** in Settings. **Delete the pictures** is there too.

## Update rules

They decide what is left alone and when updates may run. Set them for every site in Settings, or for one
site under **Sites**.

- **Ignore** an update from its menu. One version of a plugin or theme is ignored on every site; every
  version of it, on one site or on all. WordPress is ignored one version at a time, on one site or on all.
  **Stop ignoring** is beside the update and in Settings.
- **Wait before updating** holds a new version for up to 30 days, counted from the day WP Sites HQ first
  saw it. A version that fixes a known vulnerability doesn't wait, unless you change that. If the last
  security scan is missing, incomplete or older than two days, the app can't tell, so the update waits and
  says why. **Don't wait for** that version, in its menu, lets it through.
- **Only update between** two times, on the days you pick. Outside those hours the button says when your
  updates will start. They are listed under **Waiting for the update window**: **Open** one, then **Run now**
  or **Cancel**. Going back to an older version, translations and replacing a plugin from a zip wait too.

When rules hold something, Updates says how many updates are on hold, and **Show** lists them with the reason. What is on hold isn't
counted as waiting and is left out when you update everything. Security still shows the problem.

After a night of updates, look at the bell. It lists a site whose page broke and couldn't be put back,
sites that look different by their pictures, and updates that missed their window.

## Plugins and Themes

They show every plugin and theme across your sites in one table.

- **Install a plugin** or a theme from WordPress.org or from a zip on this computer. The plugin or theme goes on
  the sites you pick. A zip needs a site with a current plugin, not Basic mode.
- **A bundle** is a set of plugins you install together. Under **Install a plugin**, choose
  **New bundle**, give it a name and its plugins, and press **Save the bundle**. It is there for the next
  site.
- The menu on a site's line turns a plugin on or off, uses a theme, or deletes one. Turning off,
  deleting and rolling back are shown for review first.
