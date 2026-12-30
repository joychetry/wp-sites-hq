// SPDX-License-Identifier: GPL-3.0-or-later
// Every screen the UI has, as a URL plus the steps that open it.
import { expect, type Locator, type Page } from "@playwright/test";

export type Screen = { name: string; fixture?: string; open?: (page: Page) => Promise<unknown> };

/** Picks an option in a custom Select (components/controls.tsx) by its words or its value. */
export async function choose(select: Locator, by: { name: string } | { value: string }) {
  await select.click();
  const page = select.page();
  await ("name" in by ? page.getByRole("option", { name: by.name, exact: true }) : page.locator(`[role="option"][data-value="${by.value}"]`)).click();
}

/**
 * Until what is drawn also listens. React runs a page's effects (its keys, where the focus goes) a moment after it
 * draws it, and nothing on the screen tells. It does that from a message to itself, and messages keep their order: once
 * ours come back, sent after the page was seen, its own are through. More than one, as a long queue goes on in another.
 */
export const settled = (page: Page) =>
  page.evaluate(async () => {
    const { port1, port2 } = new MessageChannel();
    for (let i = 0; i < 3; i++) {
      await new Promise((back) => {
        port1.onmessage = back;
        port2.postMessage(null);
      });
    }
    port1.close();
  });

// Each page is a lazy chunk: wait until it is drawn and its own keys are listening before the next step.
const nav = (name: string) => async (page: Page) => {
  // Under 900px wide (200% zoom) the nav is behind the Menu button.
  const menu = page.getByRole("button", { name: "Menu", exact: true });
  if (await menu.isVisible()) await menu.click();
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: new RegExp(`^${name}`) }).click();
  await page.locator(".body > :not(.phead):not(.page-loading)").first().waitFor();
  await page.locator(".page-loading").waitFor({ state: "detached" });
  await settled(page);
};

/** By its key. What it opens is waited for: a key that nobody listened to must not pass for the screen. */
const addSite = async (page: Page) => {
  await nav("Sites")(page);
  await page.keyboard.press("a");
  await page.getByRole("dialog", { name: "Add a site" }).waitFor();
};
const palette = async (page: Page) => {
  await page.keyboard.press("Control+k");
  await page.getByRole("combobox", { name: "Search or run a command" }).waitFor();
};

const backupsOf = (site: string) => async (page: Page) => {
  await nav("Backups")(page);
  await page.getByRole("button", { name: `Open the backups of ${site}` }).click();
  await page.getByRole("dialog").waitFor();
};
/** What backups of this site leave out, at the top of what is seen. */
const leaveOutOf = (site: string) => async (page: Page) => {
  await backupsOf(site)(page);
  await page.getByRole("region", { name: "Leave out" }).evaluate((h) => h.scrollIntoView({ block: "start" }));
};
const backupSettings = async (page: Page) => {
  await nav("Settings")(page);
  await page.getByRole("heading", { name: "Backups" }).evaluate((h) => h.scrollIntoView({ block: "start" }));
};
/** A backup folder of another computer, and what this key opens of it. */
const otherFolder = (key?: string) => async (page: Page) => {
  await backupSettings(page);
  await page.getByRole("button", { name: "Open a backup folder" }).click();
  if (!key) return page.getByRole("dialog").locator(".skel").waitFor({ state: "detached" });
  await page.getByRole("textbox", { name: "Recovery key" }).fill(key);
  await page.getByRole("button", { name: "Open with this key" }).click();
  await (key === "WRONG" ? page.getByRole("alert") : page.getByRole("list", { name: "Sites the key opens" })).waitFor();
};
const updateAll = async (page: Page, run = false) => {
  await nav("Updates")(page);
  await page.getByRole("button", { name: /^Update all/ }).click();
  await page.getByRole("button", { name: /^Review/ }).click();
  if (run) await page.getByRole("button", { name: /^Update \d+ now/ }).click();
};
/** Site tools on a tab, its list read. */
const siteTools = (tab = "Broken links", then?: (page: Page) => Promise<unknown>, wait = true) => async (page: Page) => {
  await nav("Site tools")(page);
  await page.getByRole("tab", { name: tab }).click();
  if (wait) await page.locator(".site-tools .card .skel").waitFor({ state: "detached" });
  await then?.(page);
};
/** The first backup of all, at what it would hold. */
/** The restore dialog of Corner Bakery's backup, asking what. */
const restoreBackup = async (page: Page) => {
  await backupsOf("Corner Bakery")(page);
  await page.getByRole("button", { name: /^Restore the backup/ }).click();
  await page.getByRole("dialog", { name: "Restore Corner Bakery" }).waitFor();
};
const restoreNamed = async (page: Page) => {
  await restoreBackup(page);
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("textbox", { name: /^Type/ }).fill("Corner Bakery");
};
const openRestore = async (page: Page) => {
  await page.getByRole("button", { name: "Open the restore of Corner Bakery" }).click();
  await page.getByRole("dialog", { name: "Restore Corner Bakery" }).waitFor();
};
/** What the file of a restore by hand found. pick: one of two databases. */
const openFound = (pick?: string) => async (page: Page) => {
  await openRestore(page);
  await page.getByText("The database it goes into").waitFor();
  if (pick) await page.getByRole("radio", { name: new RegExp(`^${pick}`) }).click();
  if (pick) await page.getByText("Asking the database").waitFor({ state: "detached" });
};
const typeLogin = async (page: Page) => {
  await openFound()(page);
  await page.getByRole("textbox", { name: "Database name" }).fill("customer_48213_bakery_shop_new");
  await page.getByRole("textbox", { name: "User" }).fill("bakery_admin");
  await page.getByLabel("Password").fill("not a real one");
  await page.getByRole("textbox", { name: "Server" }).fill("db-cluster-07.eu-west.hosting-provider.example:3307");
};
const firstBackup = (answers = true) => async (page: Page) => {
  await nav("Backups")(page);
  await page.getByRole("button", { name: "Back up a site" }).click();
  await choose(page.getByRole("combobox", { name: "Site", exact: true }), { value: "1" });
  if (answers) await page.getByText("Time for the first one").waitFor();
};
const firstKey = async (page: Page) => {
  await firstBackup()(page);
  await page.getByRole("button", { name: "Next" }).click();
  await page.getByRole("button", { name: "Start the backup" }).click();
  await page.getByRole("group", { name: "Recovery key" }).waitFor();
};

/** Corner Bakery's report, open on one part of its panel. */
const report = (part?: string) => async (page: Page) => {
  await nav("Reports")(page);
  await page.getByRole("button", { name: "Make the report: Corner Bakery" }).click();
  await page.locator(".rp-paper").first().waitFor();
  if (part) await page.getByRole("button", { name: part, exact: true }).click();
};

/** Reports made each month. */
const toReview = (page: Page) => nav("Reports")(page).then(() => page.getByRole("tab", { name: "To review" }).click());
const lookAt = async (page: Page) => {
  await nav("Reports")(page);
  await page.getByRole("button", { name: /^Review and send/ }).click();
  await page.locator(".rp-paper").first().waitFor();
};
const schedule = async (page: Page) => {
  await nav("Reports")(page);
  await page.getByRole("button", { name: "Schedule: Corner Bakery" }).click();
  await page.getByRole("combobox", { name: "Send from" }).waitFor();
};

/** The card for alerts by email, Slack, Discord and Telegram. */
const channels = async (page: Page) => {
  await nav("Settings")(page);
  await page.getByRole("switch", { name: "A site needs a new sign-in" }).waitFor();
  await page.getByRole("heading", { name: "Alerts elsewhere" }).evaluate((h) => h.scrollIntoView({ block: "start" }));
};
const addChannel = (to: string) => async (page: Page) => {
  await channels(page);
  await page.getByRole("button", { name: `Add ${to}` }).click();
  await page.getByRole("button", { name: "Save and send a test" }).waitFor();
};

/** The Telegram dialog after its bot was checked; the token says what the mock core does. */
const telegram = (token: string, until: string | RegExp, press?: string) => async (page: Page) => {
  await addChannel("Telegram")(page);
  await page.getByLabel("Bot token").fill(token);
  await page.getByRole("button", { name: "Check the token" }).click();
  if (press) await page.getByRole("button", { name: press, exact: true }).click();
  await page.getByText(until).first().waitFor();
};

const alerts = async (page: Page) => {
  await page.getByRole("button", { name: /^Alerts/ }).click();
  await page.getByRole("dialog", { name: "Alerts" }).waitFor();
};

// Update rules: what is on hold, the row menu, What's new, the review and a queued job.
const held = (page: Page) => nav("Updates")(page).then(() => page.getByRole("button", { name: "Show the updates on hold" }).click());
const rowMenu = (site: string, name?: string) => async (page: Page) => {
  await nav("Updates")(page);
  await page.getByRole("button", { name: name ? `More for ${name} on` : new RegExp(`^More for .* on ${site}$`) }).filter({ visible: true }).first().click();
};
const whatsNew = (name: string, until?: string) => async (page: Page) => {
  await rowMenu("", name)(page);
  await page.getByRole("menuitem", { name: "What's new" }).click();
  if (until) await page.getByRole("dialog").getByText(until).first().waitFor();
};
const review = async (page: Page) => {
  await nav("Updates")(page);
  await page.getByRole("button", { name: /^Update all/ }).click();
  await page.getByRole("button", { name: /^Review/ }).click();
};
const queuedJob = async (page: Page) => {
  await nav("Updates")(page);
  await page.getByRole("button", { name: /^Open: / }).click();
  await page.getByRole("dialog", { name: /: queued$/ }).waitFor();
};
const rulesCard = (page: Page) => nav("Settings")(page).then(() => page.getByRole("button", { name: "Save the update rules" }).scrollIntoViewIfNeeded());

/** The job whose pictures have one of each, from its alert, then the comparison of one site. */
const shotsJob = async (page: Page) => {
  await alerts(page);
  await page.getByRole("button", { name: /^Look at the pictures/ }).click();
  await page.getByRole("heading", { name: "Before and after" }).waitFor();
};
const compare = (site: string, view?: string, tab?: string) => async (page: Page) => {
  await shotsJob(page);
  await page.getByRole("button", { name: `Compare: ${site}` }).click();
  if (tab) await page.getByRole("tab", { name: tab }).click();
  if (view) await page.getByRole("button", { name: view, exact: true }).click();
  await page.locator(".cmp img").first().waitFor();
};
const shotsCard = (page: Page) => nav("Settings")(page).then(() => page.getByRole("button", { name: "Delete the pictures" }).scrollIntoViewIfNeeded());

/** Add a site fails, and Find out why opens the connection check over it. */
const findOut = async (page: Page) => {
  await nav("Sites")(page);
  await page.getByRole("button", { name: /^Add a site/ }).click();
  await page.getByRole("textbox", { name: "Site address" }).fill("https://example.com");
  await page.getByRole("button", { name: /Open the sign-in page/ }).click();
  await page.getByRole("button", { name: "Find out why" }).waitFor();
};
const checkOf = (until: RegExp) => async (page: Page) => {
  await findOut(page);
  await page.getByRole("button", { name: "Find out why" }).click();
  await page.locator(".ck-said").getByText(until).waitFor();
};
const seeReport = async (page: Page) => {
  await page.getByRole("button", { name: "See what's in it" }).click();
  await page.getByRole("region", { name: "Report text" }).waitFor();
};

/** The first steps up to the address, and what the app finds there. */
const firstSite = (address = "cornerbakery.example", then?: (page: Page) => Promise<unknown>) => async (page: Page) => {
  await page.getByRole("button", { name: "Add your first site" }).click();
  await page.getByRole("textbox", { name: "Site address" }).fill(address);
  await page.getByRole("button", { name: "Look at the site" }).click();
  await page.locator(".way:not(.quiet), .busy").first().waitFor();
  await then?.(page);
};
const press = (name: string | RegExp) => (page: Page) => page.getByRole("button", { name, exact: typeof name === "string" }).click();
const basicMode = (password?: string) =>
  firstSite(undefined, async (page) => {
    await press("Use Basic mode instead")(page);
    if (!password) return;
    await page.getByRole("textbox", { name: "WordPress username" }).fill("rosa");
    await page.getByLabel("Application password", { exact: true }).fill(password);
    await press("Connect in Basic mode")(page);
    if (password === "wrong") await page.locator(".way .callout.danger").waitFor();
  });
const unlock = (password: string) =>
  firstSite(undefined, async (page) => {
    await page.getByRole("textbox", { name: "Folder username" }).fill("studio");
    await page.getByLabel("Folder password", { exact: true }).fill(password);
    await press("Unlock and look again")(page);
    await page.locator(password === "wrong" ? ".way .callout.danger" : ".way .how").waitFor();
  });
const connect = firstSite(undefined, press("Open the sign-in page"));
const readAll = async (page: Page) => {
  await connect(page);
  await page.getByRole("button", { name: "See what we found" }).and(page.locator(":enabled")).waitFor();
};
const found = async (page: Page) => {
  await readAll(page);
  await press("See what we found")(page);
};
const basicRead = async (page: Page) => {
  await basicMode("abcd efgh")(page);
  await page.getByRole("button", { name: "See what we found" }).and(page.locator(":enabled")).waitFor();
};
const importFile = (name: string, text: string) => async (page: Page) => {
  await press("Import them from a file")(page);
  await page.locator('input[type="file"]').setInputFiles({ name, mimeType: "text/csv", buffer: Buffer.from(text) });
  await page.locator(".import table, .import .alert").first().waitFor();
};
const testNotice = (saw: string) => async (page: Page) => {
  await page.getByRole("switch", { name: "Start with this computer" }).click();
  await press("Send a test notice")(page);
  await page.getByText("Sent. Did you see it?").waitFor();
  if (saw) await press(saw)(page);
};
const demo = (page: Page) => press("Look around with demo sites")(page).then(() => page.getByRole("region", { name: "Demo sites" }).waitFor());
const demoAt = (name: string) => async (page: Page) => {
  await demo(page);
  await nav(name)(page);
};

/** The first steps, by the prototype's names (design/v1/onboarding.html#state=). */
const FIRST: Screen[] = [
  { name: "ob-welcome", fixture: "ob-welcome" },
  { name: "ob-resume-site", fixture: "ob-at-site", open: (page) => page.getByText("Connect through the plugin").waitFor() },
  { name: "ob-resume-read", fixture: "ob-at-read" },
  { name: "ob-resume-found", fixture: "ob-at-found", open: (page) => page.locator(".fd").waitFor() },
  { name: "ob-resume", fixture: "ob-at-watch" },
  { name: "ob-resume-brand", fixture: "ob-at-brand" },
  { name: "ob-addr", fixture: "ob-addr", open: press("Add your first site") },
  {
    name: "ob-addr-bad",
    fixture: "ob-addr",
    open: async (page) => {
      await press("Add your first site")(page);
      await page.getByRole("textbox", { name: "Site address" }).fill("corner bakery");
      await press("Look at the site")(page);
    },
  },
  { name: "ob-looking", fixture: "ob-looking", open: firstSite(undefined, (page) => page.getByText("Looking for the plugin").waitFor()) },
  { name: "ob-plugin", fixture: "ob-plugin", open: firstSite(undefined, (page) => page.getByText("Connect through the plugin").waitFor()) },
  { name: "ob-browser", fixture: "ob-browser", open: connect },
  { name: "ob-cancelled", fixture: "ob-browser", open: async (page) => (await connect(page), press("Cancel the sign-in")(page)) },
  { name: "ob-stillno", fixture: "ob-noplugin", open: firstSite(undefined, async (page) => (await press("Check again")(page), page.getByText("Still no answer from the plugin.").waitFor())) },
  ...["noplugin", "off", "firewall", "moved", "notfound", "notwp", "oldwp", "cert", "down", "folder"].map((n) => ({
    name: `ob-${n}`,
    fixture: `ob-${n}`,
    open: firstSite(undefined, (page) => page.locator(".way:not(.quiet)").waitFor()),
  })),
  { name: "ob-offline", fixture: "ob-offline-now", open: firstSite(undefined, (page) => page.getByText("This computer is offline").waitFor()) },
  { name: "ob-basic", fixture: "ob-basic", open: basicMode() },
  { name: "ob-basic-wrong", fixture: "ob-basic", open: basicMode("wrong") },
  { name: "ob-connected", fixture: "ob-connected", open: async (page) => (await readAll(page), await press("Back")(page), page.getByText("What the app found").waitFor()) },
  { name: "ob-folder-wrong", fixture: "ob-folder", open: unlock("wrong") },
  { name: "ob-foldernoplugin", fixture: "ob-foldernoplugin", open: unlock("right") },
  { name: "ob-read", fixture: "ob-read", open: async (page) => (await connect(page), page.getByText("Asking the site which versions it runs").waitFor()) },
  { name: "ob-read-done", fixture: "ob-done-reading", open: readAll },
  { name: "ob-read-partial", fixture: "ob-partial", open: readAll },
  { name: "ob-read-basic", fixture: "ob-basic", open: basicRead },
  { name: "ob-found", fixture: "ob-found", open: found },
  { name: "ob-found-good", fixture: "ob-good", open: found },
  { name: "ob-found-basic", fixture: "ob-basic", open: async (page) => (await basicRead(page), press("See what we found")(page)) },
  { name: "ob-long", fixture: "ob-long", open: readAll },
  { name: "ob-arabic", fixture: "ob-arabic", open: readAll },
  { name: "ob-import", fixture: "ob-found", open: async (page) => (await found(page), press("Import them from a file")(page)) },
  { name: "ob-import-review", fixture: "ob-found", open: async (page) => (await found(page), importFile("studio-sites.csv", "https://x.example")(page)) },
  { name: "ob-import-bad", fixture: "ob-found", open: async (page) => (await found(page), importFile("contacts.csv", "name,phone")(page)) },
  { name: "ob-watch", fixture: "ob-at-watch-now", open: async (page) => page.getByRole("button", { name: "Start again" }).waitFor() },
  { name: "ob-watch-sent", fixture: "ob-at-watch", open: testNotice("") },
  { name: "ob-watch-blocked", fixture: "ob-at-watch", open: testNotice("No") },
  { name: "ob-watch-saw", fixture: "ob-at-watch", open: testNotice("Yes") },
  {
    name: "ob-watch-fail",
    fixture: "ob-refused",
    open: async (page) => {
      await found(page);
      await press("Continue")(page);
      await page.getByRole("switch", { name: "Start with this computer" }).click();
      await page.getByText("Your computer didn’t allow this.").waitFor();
    },
  },
  {
    name: "ob-brand",
    fixture: "ob-found",
    open: async (page) => {
      await found(page);
      await press("Continue")(page);
      await press("Continue")(page);
      await page.locator(".my-p img").waitFor();
    },
  },
  {
    name: "ob-brand-full",
    fixture: "ob-at-brand",
    open: async (page) => {
      await page.getByRole("textbox", { name: "Business name" }).fill("Studio North");
      await page.locator('input[type="file"]').setInputFiles({ name: "logo.svg", mimeType: "image/svg+xml", buffer: Buffer.from('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 172 32"><path fill="#2743b8" d="M0 2h28v28H0z"/><text x="38" y="23" font-family="sans-serif" font-size="19" font-weight="600">Studio North</text></svg>') });
      await page.locator(".rp-logo").waitFor();
      await page.locator(".my-p img").waitFor();
    },
  },
  { name: "ob-done", fixture: "ob-done" },
  { name: "ob-skipped", fixture: "ob-skipped" },
  { name: "ob-hidden", fixture: "ob-done", open: press("Hide this list") },
  { name: "ob-settings", fixture: "ob-done", open: async (page) => (await nav("Settings")(page), page.getByRole("switch", { name: "Show the setup list on Overview" }).scrollIntoViewIfNeeded()) },
  { name: "ob-palette", fixture: "ob-done", open: async (page) => (await palette(page), page.keyboard.type("setup")) },
  { name: "ob-first-updates", fixture: "ob-done", open: nav("Updates") },
  { name: "ob-first-reports", fixture: "ob-done", open: nav("Reports") },
  { name: "ob-first-ai", fixture: "ob-done", open: nav("AI") },
  { name: "ob-demo", fixture: "ob-welcome", open: demo },
  { name: "ob-demo-updates", fixture: "ob-welcome", open: demoAt("Updates") },
  { name: "ob-demo-monitoring", fixture: "ob-welcome", open: demoAt("Monitoring") },
  { name: "ob-demo-security", fixture: "ob-welcome", open: demoAt("Security") },
  { name: "ob-demo-media", fixture: "ob-welcome", open: demoAt("Media") },
  { name: "news", fixture: "news" },
];

export const SCREENS: Screen[] = [
  { name: "overview" },
  { name: "overview-empty", fixture: "empty" },
  { name: "overview-first-site", fixture: "first" },
  { name: "page-error", fixture: "crash", open: nav("Clients") },
  { name: "sites", open: nav("Sites") },
  {
    name: "sites-selected",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("checkbox", { name: "Select MC A" }).click();
      await page.getByRole("checkbox", { name: "Select Portfolio" }).click();
    },
  },
  {
    name: "sites-check-pages",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("combobox", { name: "Pages to check after an update" }).scrollIntoViewIfNeeded();
      await page.getByRole("button", { name: "Add a folder password" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "sites-check-pages-refused",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("button", { name: "Add shop, cart and checkout" }).click();
      await page.getByText("/checkout/ answered 404. It wasn't added.").waitFor();
      await page.getByRole("button", { name: "Add a folder password" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "sites-check-pages-basic",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^mc-c / }).click();
      await page.getByText("Updates need the WP Sites HQ plugin").scrollIntoViewIfNeeded();
      await page.getByRole("button", { name: "Add a folder password" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "sites-older-plugin",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
      await page.getByRole("button", { name: "Show this site" }).click();
      await page.getByRole("gridcell", { name: /^Portfolio / }).waitFor();
    },
  },
  {
    name: "sites-sign-in-again",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^WP Sites HQ Test / }).click();
    },
  },
  {
    name: "sites-no-tools",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^Studio Blog / }).click();
    },
  },
  {
    name: "sites-basic-get-plugin",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^mc-c / }).click();
      await page.getByRole("complementary").getByRole("button", { name: "Download the WP Sites HQ plugin" }).click();
      await page.getByRole("complementary").getByText(/Saved as/).waitFor();
    },
  },
  { name: "add-site", open: addSite },
  {
    name: "add-site-basic",
    open: async (page) => {
      await addSite(page);
      await page.getByRole("textbox", { name: "Site address" }).fill("https://mc-e.test");
      // The radio sits inside its card; the card is what you click.
      await page.locator("label.choice", { hasText: "Basic mode" }).click();
      await page.getByRole("button", { name: /^Next/ }).click();
    },
  },
  {
    name: "sign-in-again",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^WP Sites HQ Test / }).click();
      await page.getByRole("complementary").getByRole("button", { name: "Sign in again" }).click();
    },
  },
  // Half a minute after the browser was opened.
  ...([
    ["ob", "ob-browser", connect],
    ["add", undefined, async (page: Page) => {
      await addSite(page);
      await page.getByRole("textbox", { name: "Site address" }).fill("https://mc-e.test");
      await page.getByRole("button", { name: /Open the sign-in page/ }).click();
    }],
    ["again", undefined, async (page: Page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^WP Sites HQ Test / }).click();
      await page.getByRole("complementary").getByRole("button", { name: "Sign in again" }).click();
    }],
    ["agents", "lost-page", async (page: Page) => {
      await nav("AI")(page);
      await page.getByRole("tab", { name: "Agent access", exact: true }).click();
      await page.getByRole("switch", { name: "Access for MC A" }).click();
    }],
  ] as const).map(([name, fixture, open]): Screen => ({
    name: `lost-page-${name}`,
    fixture,
    open: async (page) => {
      await page.clock.install();
      await open(page);
      await page.locator(".lost-page").waitFor({ state: "attached" });
      // Its timer runs now, so the clock moves it.
      await settled(page);
      await page.clock.runFor(31_000);
      await page.getByText("Did your site show another page").waitFor();
    },
  })),
  {
    // Left while the browser waits, and opened again.
    name: "lost-page-back",
    fixture: "lost-page",
    open: async (page) => {
      const tab = async () => {
        await nav("AI")(page);
        await page.getByRole("tab", { name: "Agent access", exact: true }).click();
      };
      await tab();
      await page.getByRole("switch", { name: "Access for MC A" }).click();
      await nav("Sites")(page);
      await tab();
      await page.getByRole("button", { name: "Open the page again" }).waitFor();
    },
  },
  { name: "palette", open: palette },
  { name: "settings", open: nav("Settings") },
  { name: "alerts", open: alerts },
  {
    name: "alerts-menu",
    open: async (page) => {
      await alerts(page);
      await page.getByRole("button", { name: /^More for/ }).first().click();
      await page.getByRole("menuitem").waitFor();
    },
  },
  { name: "alerts-past", open: (page) => alerts(page).then(() => page.getByRole("tab", { name: "Past" }).click()) },
  { name: "alerts-none", fixture: "alerts-none", open: alerts },
  { name: "alerts-past-none", fixture: "alerts-none", open: (page) => alerts(page).then(() => page.getByRole("tab", { name: "Past" }).click()) },
  { name: "alerts-hidden", fixture: "alerts-hidden", open: alerts },
  { name: "alerts-hidden-shown", fixture: "alerts-hidden", open: (page) => alerts(page).then(() => page.getByRole("button", { name: "Show", exact: true }).click()) },
  { name: "alerts-loading", fixture: "alerts-loading", open: alerts },
  { name: "alerts-error", fixture: "alerts-error", open: alerts },
  { name: "alerts-offline", fixture: "offline", open: alerts },
  { name: "alerts-many", fixture: "fleet300", open: alerts },
  {
    name: "settings-notices",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("button", { name: "Send a test notice" }).click();
      await page.getByText("Test notice sent.").waitFor();
      await page.getByRole("button", { name: "Send a test notice" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "settings-notices-blocked",
    fixture: "alerts-error",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("button", { name: "Send a test notice" }).click();
      await page.getByText(/^Your system blocks notices/).waitFor();
      await page.getByRole("button", { name: "Send a test notice" }).scrollIntoViewIfNeeded();
    },
  },
  { name: "reports", open: nav("Reports") },
  { name: "rep-review", fixture: "rep", open: nav("Reports") },
  { name: "rep-overview", fixture: "rep", open: (page) => page.getByRole("button", { name: "Open Reports" }).waitFor() },
  { name: "rep-40", fixture: "rep-40", open: nav("Reports") },
  { name: "rep-one", fixture: "rep-one", open: nav("Reports") },
  { name: "rep-none", fixture: "rep-none", open: toReview },
  { name: "rep-loading", fixture: "rep-loading", open: toReview },
  { name: "rep-error", fixture: "rep-error", open: toReview },
  { name: "rep-look", fixture: "rep-one", open: lookAt },
  { name: "rep-look-hole", fixture: "rep", open: (page) => nav("Reports")(page).then(() => page.getByRole("button", { name: /^Review and send: Studio North/ }).click()).then(() => page.locator(".rp-paper").first().waitFor()) },
  { name: "rep-look-again", fixture: "rep-again", open: lookAt },
  { name: "rep-look-gone", fixture: "rep-gone", open: (page) => nav("Reports")(page).then(() => page.getByRole("button", { name: /^Review and send/ }).click()).then(() => page.getByRole("button", { name: "Make it again" }).waitFor()) },
  { name: "rep-change", fixture: "rep-one", open: (page) => lookAt(page).then(() => page.getByRole("button", { name: "Change the report" }).click()).then(() => page.getByRole("button", { name: "Use this report" }).waitFor()).then(() => page.locator(".rp-paper").first().waitFor()) },
  { name: "rep-schedule", fixture: "rep-one", open: schedule },
  { name: "rep-schedule-foot", fixture: "rep-one", open: (page) => schedule(page).then(() => page.getByRole("textbox", { name: "Message" }).fill("Hi {name},")).then(() => page.getByText("means nothing here").scrollIntoViewIfNeeded()) },
  { name: "rep-schedule-new", fixture: "rep-no-mail", open: (page) => toReview(page).then(() => page.getByRole("button", { name: "Set one up" }).click()).then(() => choose(page.getByRole("combobox", { name: "Client", exact: true }), { value: "1" })).then(() => page.getByText("Add your email in Settings first.").scrollIntoViewIfNeeded()) },
  { name: "rep-clients", fixture: "rep", open: nav("Clients") },
  { name: "rep-client-edit", fixture: "rep-one", open: (page) => nav("Clients")(page).then(() => page.getByRole("button", { name: "Corner Bakery" }).first().click()).then(() => page.getByRole("button", { name: "Change the schedule" }).waitFor()) },
  { name: "reports-past", open: (page) => nav("Reports")(page).then(() => page.getByRole("tab", { name: "Past reports" }).click()) },
  { name: "reports-past-empty", fixture: "nopast", open: (page) => nav("Reports")(page).then(() => page.getByRole("tab", { name: "Past reports" }).click()) },
  { name: "reports-no-clients", fixture: "noclients", open: (page) => nav("Reports")(page).then(() => page.locator(".ex img").waitFor()) },
  { name: "reports-no-sites", fixture: "empty", open: nav("Reports") },
  {
    name: "reports-pick",
    open: async (page) => {
      await nav("Reports")(page);
      await page.getByRole("button", { name: "Pick sites" }).click();
      await page.getByRole("checkbox", { name: /^MC A/ }).click();
    },
  },
  { name: "reports-month", open: (page) => nav("Reports")(page).then(() => page.getByRole("button", { name: /^Month: / }).click()) },
  { name: "reports-reading", fixture: "reading", open: (page) => nav("Reports")(page).then(() => page.getByRole("button", { name: "Make the report: Corner Bakery" }).click()) },
  { name: "reports-preview", open: report() },
  {
    name: "reports-letter",
    open: async (page) => {
      await report()(page);
      await choose(page.getByRole("combobox", { name: "Paper" }), { name: "US Letter" });
      await page.waitForTimeout(400);
    },
  },
  { name: "reports-words", open: report("Words") },
  { name: "reports-branding", open: report("Branding") },
  {
    name: "reports-branding-client",
    open: async (page) => {
      await report("Branding")(page);
      await page.getByRole("button", { name: "This client" }).click();
      await page.getByText("Only Corner Bakery gets this.").waitFor();
      await page.getByRole("button", { name: "Remove the logo" }).click();
      await page.getByRole("button", { name: "Choose a logo" }).waitFor();
    },
  },
  { name: "reports-branding-pale", fixture: "pale", open: (page) => report("Branding")(page).then(() => page.getByText("This colour is too light").scrollIntoViewIfNeeded()) },
  { name: "reports-partly", fixture: "partly", open: report() },
  { name: "reports-differs", fixture: "differs", open: report() },
  { name: "reports-no-font", fixture: "letters", open: report() },
  { name: "reports-saved", open: (page) => report()(page).then(() => page.getByRole("button", { name: "Save as PDF" }).click()).then(() => page.getByRole("button", { name: "Open the PDF" }).waitFor()) },
  { name: "reports-not-saved", fixture: "nosave", open: (page) => report()(page).then(() => page.getByRole("button", { name: "Save as PDF" }).click()).then(() => page.getByRole("button", { name: "Save in Documents" }).waitFor()) },
  {
    name: "reports-again",
    open: async (page) => {
      await nav("Reports")(page);
      await page.getByRole("tab", { name: "Past reports" }).click();
      await page.getByRole("button", { name: /^Make again: Corner Bakery/ }).first().click();
      await page.locator(".rp-paper").first().waitFor();
    },
  },
  {
    name: "settings-search-console",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("switch", { name: /Google Search Console/ }).click();
      await page.getByRole("textbox", { name: "Google client ID" }).waitFor();
    },
  },  { name: "store", open: (page) => nav("Store")(page).then(() => page.getByRole("table", { name: "Products" }).waitFor()) },
  {
    name: "store-change",
    open: async (page) => {
      await nav("Store")(page);
      await page.getByRole("button", { name: "Change price or stock of Rye loaf" }).click();
      await page.getByRole("textbox", { name: "Sale price" }).fill("");
      await page.getByRole("textbox", { name: "Stock" }).fill("30");
    },
  },
  {
    name: "store-confirm",
    open: async (page) => {
      await nav("Store")(page);
      await page.getByRole("button", { name: "Change price or stock of Rye loaf" }).click();
      // The same edit as store-change; the dialog was the review, so the change runs and shows its result.
      await page.getByRole("textbox", { name: "Sale price" }).fill("");
      await page.getByRole("textbox", { name: "Stock" }).fill("30");
      await page.getByRole("button", { name: "Change Rye loaf" }).click();
    },
  },
  {
    name: "classic-monks-reports",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("navigation", { name: "Core sections" }).getByRole("button", { name: /^Logs/ }).click();
      await page.getByRole("table", { name: "Pages not found" }).waitFor();
    },
  },
  { name: "clients", open: nav("Clients") },
  { name: "clients-empty", fixture: "empty", open: nav("Clients") },
  {
    name: "client-edit",
    open: async (page) => {
      await nav("Clients")(page);
      await page.getByRole("button", { name: "Corner Bakery" }).click();
    },
  },
  {
    name: "cost-add",
    open: async (page) => {
      await nav("Clients")(page);
      await page.getByRole("button", { name: "Add a cost or charge" }).click();
      await choose(page.getByRole("combobox", { name: "For" }), { name: "MC A (site)" });
      await page.getByRole("textbox", { name: "Name" }).fill("Backups");
      await page.getByRole("textbox", { name: "Amount" }).fill("5.50");
    },
  },
  {
    name: "cost-calendar",
    open: async (page) => {
      await nav("Clients")(page);
      await page.getByRole("button", { name: "Add a cost or charge" }).click();
      await page.getByRole("button", { name: "Choose the renews on from a calendar" }).click();
      await page.getByRole("grid").waitFor();
    },
  },
  {
    name: "settings-exported",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("button", { name: "Export as JSON" }).click();
      await page.getByRole("button", { name: "Show in folder" }).waitFor();
    },
  },
  { name: "security", open: nav("Security") },
  { name: "site-tools", open: siteTools() },
  { name: "site-tools-maybe", open: siteTools("Broken links", (page) => page.getByRole("button", { name: "Maybe" }).click().then(() => page.getByText(/^403/).waitFor())) },
  { name: "site-tools-emails", open: siteTools("Emails") },
  { name: "site-tools-emails-all", open: siteTools("Emails", (page) => page.getByRole("button", { name: "All", exact: true }).click().then(() => page.locator("td", { hasText: "#1041" }).waitFor())) },
  { name: "site-tools-tasks", open: siteTools("Scheduled tasks") },
  { name: "site-tools-snippets", open: siteTools("Snippets") },
  { name: "site-tools-replace", open: siteTools("Broken links", (page) => page.getByRole("button", { name: /^Replace/ }).first().click()) },
  {
    name: "site-tools-replace-bad",
    open: siteTools("Broken links", async (page) => {
      await page.getByRole("button", { name: /^Replace/ }).first().click();
      await page.getByRole("textbox", { name: /^New address/ }).fill("javascript:alert(1)");
      await page.getByRole("button", { name: "Replace the link" }).click();
    }),
  },
  {
    name: "site-tools-replaced",
    open: siteTools("Broken links", async (page) => {
      await page.getByRole("button", { name: /^Replace/ }).first().click();
      await page.getByRole("textbox", { name: /^New address/ }).fill("https://new-supplier.example/flour");
      await page.getByRole("button", { name: "Replace the link" }).click();
      await page.getByRole("button", { name: "Undo" }).waitFor();
    }),
  },
  { name: "site-tools-send", open: siteTools("Emails", (page) => page.getByRole("button", { name: /^Send again: “Your order/ }).click()) },
  { name: "site-tools-sending", fixture: "st-wait", open: siteTools("Emails", (page) => page.getByRole("button", { name: /^Send again: “Your order/ }).click().then(() => page.getByRole("button", { name: "Send again", exact: true }).click())) },
  { name: "site-tools-lost", fixture: "st-lost", open: siteTools("Emails", (page) => page.getByRole("button", { name: /^Send again: “Your order/ }).click().then(() => page.getByRole("button", { name: "Send again", exact: true }).click()).then(() => page.getByText("No answer.").waitFor()).then(() => page.getByRole("button", { name: /^Send again: “Your order/ }).evaluate((b) => Promise.all(b.getAnimations().map((x) => x.finished))))) },
  { name: "site-tools-email-error", open: siteTools("Emails", (page) => page.getByRole("button", { name: /^See the error/ }).first().click()) },
  { name: "site-tools-run", open: siteTools("Scheduled tasks", (page) => page.getByRole("button", { name: /^Run now/ }).first().click()) },
  { name: "site-tools-delete", open: siteTools("Scheduled tasks", (page) => page.getByRole("button", { name: /^Delete/ }).first().click()) },
  { name: "site-tools-no-match", open: siteTools("Snippets", (page) => page.getByRole("searchbox", { name: "Search the list" }).fill("nothing like this")) },
  { name: "site-tools-missing", open: siteTools("Broken links", (page) => page.getByRole("button", { name: "Show the sites that aren't listed" }).click()) },
  ...["Broken links", "Emails", "Scheduled tasks", "Snippets"].flatMap((tab): Screen[] => {
    const word = tab.split(" ").at(-1)!.toLowerCase();
    return [
      { name: `site-tools-empty-${word}`, fixture: "st-empty", open: siteTools(tab) },
      { name: `site-tools-odd-${word}`, fixture: "st-odd", open: siteTools(tab, tab === "Emails" ? (page) => page.getByRole("button", { name: "All", exact: true }).click().then(() => page.getByText("no subject").first().waitFor()) : undefined) },
      { name: `site-tools-many-${word}`, fixture: "st-many", open: siteTools(tab, (page) => page.locator(".card-foot").scrollIntoViewIfNeeded()) },
      ...(tab === "Scheduled tasks" ? [] : [{ name: `site-tools-off-${word}`, fixture: "st-off", open: siteTools(tab) }]),
    ];
  }),
  { name: "site-tools-all-off", fixture: "st-all-off", open: siteTools() },
  { name: "site-tools-fail", fixture: "st-fail", open: siteTools() },
  { name: "site-tools-all-fail", fixture: "st-all-fail", open: siteTools() },
  { name: "site-tools-loading", fixture: "st-loading", open: siteTools("Broken links", undefined, false) },
  { name: "site-tools-slow", fixture: "st-slow", open: siteTools() },
  { name: "site-tools-stuck", fixture: "st-stuck", open: siteTools("Scheduled tasks", (page) => page.getByText(/running on/).scrollIntoViewIfNeeded()) },
  { name: "site-tools-offline", fixture: "offline", open: siteTools() },
  { name: "site-tools-no-pro", fixture: "st-no-pro", open: nav("Site tools") },
  { name: "site-tools-sign-in", fixture: "st-sign-in", open: nav("Site tools") },
  { name: "site-tools-no-sites", fixture: "empty", open: nav("Site tools") },
  { name: "site-tools-settings", fixture: "st-off", open: siteTools("Broken links", (page) => page.getByRole("button", { name: "Open its settings: Corner Bakery" }).click()) },
  { name: "monitoring", open: nav("Monitoring") },
  ...["offline", "again", "refused", "autostart"].flatMap((f): Screen[] => [
    { name: `monitoring-${f}`, fixture: f, open: nav("Monitoring") },
    ...(f === "autostart" ? [{ name: "settings-autostart", fixture: f, open: nav("Settings") }] : [{ name: `overview-${f}`, fixture: f }, { name: `sites-${f}`, fixture: f, open: nav("Sites") }]),
  ]),
  { name: "backups", open: nav("Backups") },
  ...["running", "offline", "moving", "move-failed", "gone", "key", "none", "error", "loading"].map((f): Screen => ({ name: `backups-${f}`, fixture: `bk-${f}`, open: nav("Backups") })),
  { name: "backups-no-sites", fixture: "empty", open: nav("Backups") },
  { name: "backups-site", open: backupsOf("MC A") },
  { name: "backups-site-inside", open: (page) => backupsOf("MC A")(page).then(() => page.getByRole("button", { name: /^What’s in it/ }).last().click()).then(() => page.getByText("wp-content/cache").scrollIntoViewIfNeeded()) },
  { name: "backups-site-delete", open: (page) => backupsOf("MC A")(page).then(() => page.getByRole("button", { name: /^Delete the backup/ }).first().click()) },
  { name: "backups-site-running", fixture: "bk-running", open: backupsOf("MC A") },
  { name: "backups-site-saving", fixture: "bk-saving", open: backupsOf("MC A") },
  { name: "backups-site-failed", open: backupsOf("Corner Bakery") },
  { name: "backups-site-removed", open: backupsOf("Old Shop") },
  { name: "backups-first-what", fixture: "bk-none", open: firstBackup() },
  ...([["lists", "bk-none"], ["goes-on", "bk-goes-on"], ["nothing", "bk-nothing"]] as const).map(([name, fixture]): Screen => ({
    name: `backups-first-${name}`,
    fixture,
    open: async (page) => {
      await firstBackup()(page);
      if (name === "lists") await page.getByRole("button", { name: "Change the lists" }).click();
      await page.getByRole("heading", { name: "Not in the backup" }).evaluate((h) => h.scrollIntoView({ block: "start" }));
    },
  })),
  { name: "backups-first-zips-in", fixture: "bk-none", open: (page) => firstBackup()(page).then(() => page.getByRole("switch", { name: /^Take .zip files/ }).check()).then(() => page.getByText("are in the backup").waitFor()) },
  { name: "backups-first-biggest", fixture: "bk-none", open: async (page) => {
    await firstBackup()(page);
    await page.getByRole("button", { name: "Leave out wp-content/uploads", exact: true }).click();
    await page.getByRole("list", { name: "Left out by your lists" }).getByText("isn't a full copy").waitFor();
    await page.getByRole("button", { name: /^Leave out/ }).last().scrollIntoViewIfNeeded();
  } },
  { name: "backups-leave-out", open: (page) => leaveOutOf("MC A")(page) },
  { name: "backups-leave-out-own", fixture: "bk-lists", open: (page) => leaveOutOf("MC A")(page) },
  { name: "backups-leave-out-pick", fixture: "bk-lists", open: async (page) => {
    await leaveOutOf("MC A")(page);
    await page.getByRole("button", { name: "Take wp-content/uploads off the list" }).click();
    await page.getByRole("button", { name: "Pick a folder" }).click();
    await page.getByRole("group", { name: "Pick a folder" }).getByRole("button").last().scrollIntoViewIfNeeded();
  } },
  { name: "backups-leave-out-refused", fixture: "bk-lists", open: async (page) => {
    await leaveOutOf("MC A")(page);
    await page.getByRole("textbox", { name: "A folder to leave out" }).fill("wp-content/plugins");
    await page.keyboard.press("Enter");
    await page.getByText("can't run without its plugins").scrollIntoViewIfNeeded();
  } },
  { name: "backups-hint", fixture: "bk-hint", open: backupsOf("MC A") },
  { name: "backups-left-names", fixture: "bk-lists", open: async (page) => {
    await backupsOf("MC A")(page);
    await page.getByRole("button", { name: /^What’s in it/ }).first().click();
    await page.getByRole("button", { name: "Show the names" }).click();
    await page.getByRole("button", { name: "Show 100 more" }).scrollIntoViewIfNeeded();
  } },
  { name: "backups-settings-leave-out", open: (page) => backupSettings(page).then(() => page.getByRole("textbox", { name: "A folder to leave out" }).scrollIntoViewIfNeeded()) },
  { name: "backups-first-slow", fixture: "bk-slow", open: firstBackup() },
  { name: "backups-first-looking", fixture: "bk-looking", open: firstBackup(false) },
  { name: "backups-first-stopped", fixture: "bk-looking", open: (page) => firstBackup(false)(page).then(() => page.getByRole("button", { name: "Stop looking" }).click()) },
  { name: "backups-first-refused", fixture: "bk-blind", open: (page) => firstBackup(false)(page).then(() => page.getByRole("alert").waitFor()) },
  { name: "backups-first-where", fixture: "bk-none", open: (page) => firstBackup()(page).then(() => page.getByRole("button", { name: "Next" }).click()) },
  { name: "backups-first-key", fixture: "bk-none", open: firstKey },
  { name: "backups-recovery-key", fixture: "bk-key", open: (page) => nav("Backups")(page).then(() => page.getByRole("button", { name: "Save the recovery key" }).click()).then(() => page.getByRole("group", { name: "Recovery key" }).waitFor()) },
  { name: "backups-settings", open: backupSettings },
  { name: "backups-schedule-off", fixture: "bk-ask", open: backupsOf("MC A") },
  { name: "backups-schedule-week", open: backupsOf("Portfolio") },
  { name: "backups-schedule-ask", fixture: "bk-ask", open: async (page) => {
    await backupsOf("MC A")(page);
    await choose(page.getByRole("combobox", { name: "Back up by itself" }), { value: "day" });
    await page.getByRole("button", { name: "Save the schedule" }).click();
    await page.getByRole("alertdialog").waitFor();
  } },
  { name: "backups-schedule-never", fixture: "bk-ask", open: backupsOf("Portfolio") },
  { name: "backups-site-moving", fixture: "bk-moving", open: backupsOf("MC A") },
  { name: "backups-move", open: (page) => backupSettings(page).then(() => page.getByRole("button", { name: "Move to another folder" }).click()) },
  { name: "backups-settings-moving", fixture: "bk-moving", open: backupSettings },
  { name: "backups-settings-ask", fixture: "bk-ask", open: async (page) => {
    await backupSettings(page);
    await page.getByRole("spinbutton", { name: /^Every backup of the last/ }).fill("2");
    await page.getByRole("button", { name: "Save the numbers" }).click();
    await page.getByRole("alertdialog").scrollIntoViewIfNeeded();
  } },
  { name: "backups-before-update", open: async (page) => {
    await backupSettings(page);
    await choose(page.getByRole("combobox", { name: "Back up a site before it is updated" }), { value: "always" });
    await page.getByText("Also sites that were never backed up.").scrollIntoViewIfNeeded();
  } },
  { name: "restore-what", open: (page) => restoreBackup(page).then(() => page.getByText(/^: 3 orders|3 orders/).first().waitFor()) },
  { name: "restore-what-files", open: (page) => restoreBackup(page).then(() => page.getByRole("radio", { name: /^Only the files/ }).check()) },
  { name: "restore-what-ties", fixture: "rs-ties", open: (page) => restoreBackup(page).then(() => page.getByText(/crm_orders/).waitFor()) },
  { name: "restore-what-blind", fixture: "rs-blind", open: (page) => restoreBackup(page).then(() => page.getByText("couldn't count it").waitFor()) },
  { name: "restore-what-nothing", fixture: "rs-nothing", open: (page) => restoreBackup(page).then(() => page.getByText("has no new or changed").waitFor()) },
  ...["left", "left-all", "left-unknown", "hand-down-left"].map((f): Screen => ({ name: `restore-what-${f}`, fixture: `rs-${f}`, open: (page) => restoreBackup(page).then(() => page.getByText("aren’t in this backup").scrollIntoViewIfNeeded()) })),
  { name: "restore-what-left-names", fixture: "rs-left", open: (page) => restoreBackup(page).then(() => page.getByRole("button", { name: "Show the names" }).click()).then(() => page.getByRole("region", { name: "Files that aren’t on the site any more" }).scrollIntoViewIfNeeded()) },
  { name: "restore-ready-open-names", fixture: "rs-ready-open-many", open: (page) => openRestore(page).then(() => page.getByRole("button", { name: "Show all 7 folders" }).click()) },
  ...["one", "many"].map((f): Screen => ({ name: `restore-kept-open-${f}`, fixture: `rs-ready-open-${f}`, open: async (page) => {
    await openRestore(page);
    await page.getByRole("button", { name: "Keep it" }).click();
    await page.getByRole("button", { name: "Keep the restored site" }).click();
    await page.getByRole("button", { name: "What to do" }).waitFor();
  } })),
  { name: "restore-name-left", fixture: "rs-left", open: restoreNamed },
  { name: "restore-refused", fixture: "rs-refused", open: (page) => restoreBackup(page).then(() => page.getByRole("alert").waitFor()) },
  { name: "restore-name", open: restoreNamed },
  { name: "restore-failed", fixture: "rs-failed", open: (page) => restoreNamed(page).then(() => page.getByRole("button", { name: "Restore Corner Bakery" }).click()).then(() => page.getByRole("alert").waitFor()) },
  ...["look", "compare", "send", "waits", "load", "switch", "check", "ready", "ready-left", "ready-open", "ready-open-one", "ready-open-many", "ready-files", "warned", "uncached", "uncached-warned", "unreached", "keep-stopped", "stopped", "halfway", "undo", "undo-stopped"].map((f): Screen => ({ name: `restore-${f}`, fixture: `rs-${f}`, open: openRestore })),
  { name: "restore-undo-ask", fixture: "rs-ready", open: (page) => openRestore(page).then(() => page.getByRole("button", { name: "Undo the restore" }).click()).then(() => page.getByText("2 orders, 1 comment and 1 changed").waitFor()) },
  { name: "restore-undo-blind", fixture: "rs-unreached", open: (page) => openRestore(page).then(() => page.getByRole("button", { name: "Undo the restore" }).click()).then(() => page.getByText("couldn’t count").waitFor()) },
  ...([["counting", /^Still counting/], ["counted", /^Still looking/], ["check", /^The site is still being checked/], ["ready-files", /^Changed since the restore/]] as const).map(([f, text]): Screen => ({ name: `restore-undo-${f}`, fixture: `rs-${f}`, open: (page) => openRestore(page).then(() => page.getByRole("button", { name: "Undo the restore" }).click()).then(() => page.getByText(text).waitFor()) })),
  // How it ends is said once, over whatever page is open.
  ...([["undone", "rs-ready", "Undo the restore", "Undo the restore"], ["undone-uncached", "rs-uncached", "Undo the restore", "Undo the restore"], ["kept-uncached", "rs-uncached", "Keep it", "Keep the restored site"]] as const).map(([name, fixture, ask, yes]): Screen => ({
    name: `restore-${name}`,
    fixture,
    open: async (page) => {
      await openRestore(page);
      await page.getByRole("button", { name: ask }).click();
      await page.getByRole("alertdialog").getByRole("button", { name: yes }).click();
      await page.getByText(/is back as it was|stays as it was restored/).waitFor();
    },
  })),
  { name: "restore-keep-ask", fixture: "rs-ready", open: (page) => openRestore(page).then(() => page.getByRole("button", { name: "Keep it" }).click()) },
  { name: "restore-network", fixture: "rs-network", open: (page) => restoreBackup(page).then(() => page.getByText("network of 14 sites").waitFor()) },
  ...["down", "signin", "older", "clock", "network"].map((f): Screen => ({ name: `restore-hand-${f}`, fixture: `rs-hand-${f}`, open: (page) => restoreBackup(page).then(() => page.getByText("can’t ask the site").waitFor()) })),
  { name: "restore-hand-name", fixture: "rs-hand-down", open: restoreNamed },
  {
    name: "restore-hand-removed",
    fixture: "rs-hand-removed",
    open: async (page) => {
      await backupsOf("Old Shop")(page);
      await page.getByRole("button", { name: /^Restore the backup/ }).click();
      await page.getByText("isn't in WP Sites HQ any more").waitFor();
    },
  },
  ...["new", "saved", "up", "missing", "outside", "gone", "asking", "login", "login-wrong", "login-discard", "ready"].map((f): Screen => ({ name: `restore-hand-${f}`, fixture: `rs-hand-${f}`, open: openRestore })),
  ...["confirm", "empty", "left", "both", "none", "elsewhere", "ties", "again", "typed"].map((f): Screen => ({ name: `restore-found-${f}`, fixture: `rs-hand-${f}`, open: openFound() })),
  { name: "restore-found-both-backup", fixture: "rs-hand-both", open: openFound("bakery_wp1") },
  { name: "restore-found-login", fixture: "rs-hand-none", open: typeLogin },
  { name: "restore-found-typed-new", fixture: "rs-hand-none", open: (page) => typeLogin(page).then(() => page.getByRole("button", { name: "Try this login" }).click()).then(() => page.getByText("You typed its login in").waitFor()) },
  { name: "restore-hand-strip", fixture: "rs-hand-saved" },
  { name: "restore-hand-strip-login", fixture: "rs-hand-login", open: nav("Backups") },
  { name: "restore-strip", fixture: "rs-halfway" },
  { name: "restore-strip-send", fixture: "rs-send", open: nav("Backups") },
  { name: "restore-site", fixture: "rs-ready", open: backupsOf("Corner Bakery") },
  { name: "backups-other-locked", fixture: "bk-other", open: otherFolder() },
  { name: "backups-other-wrong", fixture: "bk-other", open: otherFolder("WRONG") },
  { name: "backups-other-part", fixture: "bk-other", open: otherFolder("DEMO") },
  { name: "backups-other-all", fixture: "bk-other-all", open: otherFolder("DEMO") },
  { name: "backups-other-mine", fixture: "bk-other-mine", open: otherFolder() },
  { name: "backups-other-none", fixture: "bk-other-none", open: otherFolder() },
  { name: "backups-review", open: (page) => updateAll(page).then(() => page.getByRole("combobox", { name: "Back up first" }).scrollIntoViewIfNeeded()) },
  { name: "backups-review-never", open: async (page) => {
    await updateAll(page);
    await choose(page.getByRole("combobox", { name: "Back up first" }), { value: "never" });
    await page.getByText("No site is backed up first.").scrollIntoViewIfNeeded();
  } },
  { name: "backups-job-first", fixture: "bk-job-first", open: (page) => updateAll(page, true).then(() => page.getByText("Backing up the site first.").waitFor()) },
  { name: "backups-job-none", fixture: "bk-job-none", open: (page) => updateAll(page, true).then(() => page.getByRole("button", { name: "Back up and try again" }).waitFor()) },
  { name: "backups-job-without", fixture: "bk-job-none", open: (page) => updateAll(page, true).then(() => page.getByRole("button", { name: "Run without a backup" }).click()) },
  { name: "backups-alerts", fixture: "bk-alerts", open: alerts },
  { name: "backups-sites-remove", open: async (page) => {
    await nav("Sites")(page);
    await page.getByRole("button", { name: "Remove from WP Sites HQ" }).click();
    await page.getByRole("checkbox", { name: "Delete them too" }).scrollIntoViewIfNeeded();
  } },
  { name: "monitoring-empty", fixture: "empty", open: nav("Monitoring") },
  { name: "security-wordpress", fixture: "core-old", open: nav("Security") },
  { name: "security-wordpress-list", fixture: "core-old", open: (page) => nav("Security")(page).then(() => page.getByRole("button", { name: "Show all 46" }).click()) },
  { name: "security-wordpress-loading", fixture: "core-one", open: (page) => nav("Security")(page).then(() => page.getByRole("button", { name: "Show all 46" }).click()) },
  { name: "security-wordpress-error", fixture: "core-none", open: (page) => nav("Security")(page).then(() => page.getByRole("button", { name: "Show all 46" }).click()) },
  { name: "security-wordpress-many", fixture: "fleet300", open: nav("Security") },
  { name: "security-unanswered", fixture: "core-unknown", open: nav("Security") },
  { name: "overview-wordpress", fixture: "core-one" },
  { name: "updates-wordpress", fixture: "core-one", open: nav("Updates") },
  { name: "alerts-wordpress", fixture: "core-old", open: alerts },
  { name: "security-empty", fixture: "empty", open: nav("Security") },
  { name: "users", open: nav("Users") },
  {
    name: "users-add",
    open: async (page) => {
      await nav("Users")(page);
      await page.getByRole("button", { name: "Add a user" }).click();
      await choose(page.getByRole("combobox", { name: "Role" }), { value: "administrator" });
    },
  },
  {
    name: "users-role",
    open: async (page) => {
      await nav("Users")(page);
      await page.getByRole("button", { name: "Change role for Sam Okafor on MC A" }).click();
      await page.getByRole("dialog", { name: /role$/ }).waitFor();
    },
  },
  {
    name: "classic-monks-leave",
    open: async (page) => {
      await SCREENS.find((s) => s.name === "classic-monks-settings")!.open!(page);
      await nav("Updates")(page);
      await page.getByRole("dialog", { name: "Leave without saving?" }).waitFor();
    },
  },
  {
    name: "client-delete",
    open: async (page) => {
      await SCREENS.find((s) => s.name === "client-edit")!.open!(page);
      await page.getByRole("button", { name: "Delete the client" }).click();
    },
  },
  {
    name: "client-close",
    open: async (page) => {
      await SCREENS.find((s) => s.name === "client-edit")!.open!(page);
      await page.getByRole("dialog").getByLabel("Name").fill("Corner Bakery and Café");
      await page.keyboard.press("Escape");
      await page.getByRole("dialog", { name: "Close without saving?" }).waitFor();
    },
  },
  {
    name: "import-sites",
    open: async (page) => {
      await palette(page);
      await page.keyboard.type("import csv");
      await page.keyboard.press("Enter");
      await page.getByRole("dialog", { name: "Import a list of sites" }).waitFor();
    },
  },
  {
    name: "palette-settings",
    open: async (page) => {
      await palette(page);
      await page.keyboard.type("dark mode");
      await page.getByRole("option", { name: /^Look/ }).waitFor();
    },
  },
  {
    name: "users-delete",
    open: async (page) => {
      await nav("Users")(page);
      await page.getByRole("button", { name: "Delete Sam Okafor from MC A" }).click();
      await page.getByRole("combobox", { name: "Give their posts and pages to" }).waitFor();
    },
  },
  { name: "comments", open: nav("Comments") },
  {
    name: "comments-reply",
    open: async (page) => {
      await nav("Comments")(page);
      await page.getByRole("button", { name: "Reply to Mira Patel on MC A" }).click();
      await page.getByRole("textbox", { name: "Your reply to Mira Patel" }).fill("Plain milk, and a spoon of yoghurt.");
    },
  },
  { name: "classic-monks", open: nav("Classic Monks") },
  {
    name: "classic-monks-undo",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("tab", { name: /^Performance/ }).click();
      await page.getByRole("navigation", { name: "Performance sections" }).getByRole("button", { name: /^Media Enhancements/ }).click();
      await page.getByRole("switch", { name: "SVG Support" }).click();
      await page.getByRole("region", { name: "Unsaved changes" }).getByRole("button", { name: "Save" }).click();
      await page.getByRole("button", { name: "Undo", exact: true }).waitFor();
    },
  },
  {
    name: "classic-monks-settings",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("tab", { name: /^Performance/ }).click();
      await page.getByRole("navigation", { name: "Performance sections" }).getByRole("button", { name: /^Media Enhancements/ }).click();
      await page.getByRole("switch", { name: "SVG Support" }).click();
      await page.getByRole("spinbutton", { name: "Image Quality (%)" }).fill("70");
      await page.getByRole("region", { name: "Unsaved changes" }).waitFor();
    },
  },
  {
    name: "classic-monks-search",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("searchbox", { name: "Search settings" }).fill("lazy");
      await page.getByRole("switch", { name: "Lazy Loading" }).waitFor();
    },
  },
  {
    name: "classic-monks-activity",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("button", { name: "Activity", exact: true }).click();
      await page.getByRole("list", { name: "Activity" }).waitFor();
    },
  },
  {
    name: "classic-monks-undone",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("button", { name: "Activity", exact: true }).click();
      await page.getByRole("list", { name: "Activity" }).getByRole("button", { name: /^Undo/ }).first().click();
      await page.getByText(/^Undone:/).waitFor();
    },
  },
  {
    name: "classic-monks-approvals",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await page.getByRole("button", { name: /^Waiting for approval/ }).click();
      await page.getByRole("list", { name: "Waiting for approval" }).waitFor();
    },
  },
  {
    name: "classic-monks-basic",
    open: async (page) => {
      await nav("Classic Monks")(page);
      await choose(page.getByRole("combobox", { name: "Site", exact: true }), { name: "mc-c (can't change here)" });
    },
  },
  { name: "ai", open: nav("AI") },
  { name: "ai-none", fixture: "empty", open: nav("AI") },
  {
    name: "ai-access",
    open: async (page) => {
      await nav("AI")(page);
      await page.getByRole("tab", { name: "Agent access", exact: true }).click();
      await page.getByRole("tabpanel").getByRole("list", { name: "Agent access" }).waitFor();
    },
  },
  {
    name: "ai-activity",
    open: async (page) => {
      await nav("AI")(page);
      await page.getByRole("tablist", { name: "Show" }).getByRole("tab", { name: "Activity", exact: true }).click();
      await page.getByRole("list", { name: "Activity" }).waitFor();
    },
  },
  {
    name: "ai-connect",
    open: async (page) => {
      await nav("AI")(page);
      await page.getByRole("button", { name: "Connect an AI app", exact: true }).click();
      await page.getByRole("dialog", { name: "Connect an AI app" }).waitFor();
    },
  },
  {
    name: "ai-confirmed",
    open: async (page) => {
      await nav("AI")(page);
      await page.getByRole("button", { name: "Confirm and make 3 changes: Update WooCommerce on 3 sites" }).click();
      await page.getByText(/^Finished\./).waitFor();
    },
  },
  { name: "content", open: nav("Content") },
  {
    name: "content-show-list",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("combobox", { name: "Show", exact: true }).press("ArrowDown");
      await page.getByRole("listbox", { name: "Show" }).waitFor();
    },
  },
  {
    name: "content-editor",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Our menu" }).click();
      await page.getByRole("list", { name: "Blocks" }).waitFor();
    },
  },
  {
    name: "content-classic",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Winter opening hours" }).click();
      await page.locator(".rte .tox-toolbar__group").first().waitFor();
      await page.getByRole("textbox", { name: "Body" }).getByText("Mondays").waitFor();
    },
  },
  {
    name: "content-classic-text",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Winter opening hours" }).click();
      await page.locator(".rte .tox-toolbar__group").first().waitFor();
      await page.getByRole("tab", { name: "Text" }).click();
      await page.getByRole("textbox", { name: "Body, as HTML" }).waitFor();
    },
  },
  {
    name: "content-block-text",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Our menu" }).click();
      await page.getByRole("textbox", { name: "Paragraph (block 2)" }).click();
      await page.locator(".tox-tinymce-inline .tox-toolbar__group").first().waitFor();
    },
  },
  {
    name: "content-acf",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Monks test fields post" }).click();
      await page.getByRole("region", { name: "Monks test fields" }).evaluate((e) => {
        const s = e.closest(".page-main, .page")!;
        s.scrollTop += e.getBoundingClientRect().top - s.getBoundingClientRect().top;
      });
      await page.getByRole("textbox", { name: "Email" }).waitFor();
    },
  },
  {
    name: "content-leave",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Our menu" }).click();
      await page.getByRole("textbox", { name: "Title" }).fill("Our winter menu");
      await page.getByRole("button", { name: "Back to pages" }).click();
      await page.getByRole("dialog", { name: "Leave without saving?" }).waitFor();
    },
  },
  {
    name: "content-builder",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Home" }).click();
      await page.getByText(/built with Elementor/).waitFor();
    },
  },
  {
    name: "content-new",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Books", exact: true }).click();
      await page.getByRole("button", { name: "New book" }).click();
      await page.getByRole("button", { name: "Choose an image" }).click();
      await page.getByRole("button", { name: "Use shop-front" }).waitFor();
    },
  },
  {
    name: "content-trash",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Autumn opening hours" }).click();
      await page.getByRole("region", { name: "Publish" }).getByRole("button", { name: "Move to the trash" }).click();
      await page.getByRole("dialog", { name: /to the trash\?$/ }).waitFor();
    },
  },
  {
    name: "content-history",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Our menu" }).click();
      await page.getByRole("button", { name: "Show earlier versions" }).click();
      await page.getByRole("button", { name: /^Put back the version from .*20.*9:10/ }).click();
    },
  },
  {
    name: "content-bulk",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("checkbox", { name: "Select Autumn opening hours" }).check();
      await page.getByRole("checkbox", { name: "Select Hiring a morning baker" }).check();
    },
  },
  {
    name: "content-bulk-plan",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("checkbox", { name: "Select Autumn opening hours" }).check();
      await page.getByRole("checkbox", { name: "Select Hiring a morning baker" }).check();
      await page.getByRole("button", { name: "Change to draft (2)" }).click();
    },
  },
  {
    name: "content-trashed",
    open: async (page) => {
      await nav("Content")(page);
      await choose(page.getByRole("combobox", { name: "Show", exact: true }), { value: "trash" });
      await page.getByRole("button", { name: "Summer menu" }).click();
      await page.getByRole("button", { name: "Bring back from the trash" }).waitFor();
    },
  },
  {
    name: "publish-many",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Publish on several sites" }).click();
      await page.getByRole("textbox", { name: "Title" }).fill("Open on Sunday");
      await page.getByRole("textbox", { name: /^Text/ }).fill("We open at 9 on Sundays from November.");
      await page.getByRole("checkbox", { name: /mc-c/ }).check();
    },
  },
  {
    name: "publish-many-plan",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Publish on several sites" }).click();
      await page.getByRole("textbox", { name: "Title" }).fill("Open on Sunday");
      await page.getByRole("checkbox", { name: /mc-c/ }).check();
      await page.getByRole("button", { name: "Review the plan" }).click();
    },
  },
  {
    name: "publish-many-leave",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Publish on several sites" }).click();
      await page.getByRole("textbox", { name: "Title" }).fill("Open on Sunday");
      await page.getByRole("checkbox", { name: /mc-c/ }).check();
      await page.getByRole("button", { name: "Review the plan" }).click();
      await page.getByRole("button", { name: "Close without changes" }).click();
    },
  },
  {
    name: "content-unavailable",
    open: async (page) => {
      await nav("Content")(page);
      await choose(page.getByRole("combobox", { name: "Site", exact: true }), { name: "WP Sites HQ Test (not available)" });
    },
  },
  { name: "media", open: nav("Media") },
  {
    name: "media-list",
    open: async (page) => {
      await nav("Media")(page);
      await page.getByRole("button", { name: "List", exact: true }).click();
      await page.getByRole("checkbox", { name: "Select sourdough" }).check();
      await page.getByRole("checkbox", { name: "Select menu-board" }).check();
      await page.getByRole("button", { name: /^shop-front/ }).waitFor();
    },
  },
  {
    name: "media-upload",
    open: async (page) => {
      await nav("Media")(page);
      await page.getByRole("button", { name: "Upload files" }).click();
      const jpg = (name: string) => ({ name, mimeType: "image/jpeg", buffer: Buffer.alloc(180_000) });
      await page.getByLabel("Choose files").setInputFiles([jpg("rye-loaf.jpg"), jpg("bakery-team.jpg"), { name: "setup.exe", mimeType: "application/octet-stream", buffer: Buffer.from("MZ") }]);
      await page.getByRole("list", { name: "Files to upload" }).getByRole("textbox", { name: "Alt text" }).first().fill("A dark rye loaf on a board");
    },
  },
  {
    name: "media-replaced",
    open: async (page) => {
      await nav("Media")(page);
      await page.getByLabel("Choose the new file").setInputFiles({ name: "shop-front-2026.jpg", mimeType: "image/jpeg", buffer: Buffer.alloc(500_000) });
      await page.getByRole("button", { name: "Replace the file" }).click();
      await page.getByRole("button", { name: "Undo the replace" }).waitFor();
    },
  },
  {
    name: "media-picker",
    open: async (page) => {
      await nav("Content")(page);
      await page.getByRole("button", { name: "Pages", exact: true }).click();
      await page.getByRole("button", { name: "Our menu" }).click();
      await page.getByRole("region", { name: "Featured image" }).getByRole("button", { name: /^(Choose|Change) the image$/ }).click();
      await page.getByRole("list", { name: "Images" }).waitFor();
      await page.getByRole("region", { name: "Featured image" }).evaluate((e) => e.scrollIntoView({ block: "start" }));
    },
  },
  { name: "updates", open: nav("Updates") },
  {
    name: "updates-plan",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
    },
  },
  {
    name: "updates-confirm",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("checkbox", { name: "Update Akismet Anti-spam: Spam Protection on MC A", exact: true }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
    },
  },
  {
    name: "updates-progress",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
      await page.getByRole("button", { name: /^Update \d+ now/ }).click();
      await page.getByText(/^Finished\./).waitFor();
    },
  },
  {
    name: "updates-wordpress-broken",
    fixture: "broken",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
      await page.getByRole("button", { name: /^Update \d+ now/ }).click();
      await page.getByText(/^Finished\./).waitFor();
      await page.getByRole("button", { name: "Turn off WooCommerce" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "updates-not-run",
    fixture: "broken",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
      await page.getByRole("button", { name: /^Update \d+ now/ }).click();
      await page.getByText(/^Finished\./).waitFor();
      await page.getByText("Not run", { exact: true }).last().scrollIntoViewIfNeeded();
    },
  },
  {
    name: "updates-review-checks",
    open: async (page) => {
      await nav("Updates")(page);
      await page.getByRole("button", { name: /^Update all/ }).click();
      await page.getByRole("button", { name: /^Review/ }).click();
      await page.getByText(/WordPress can't be put back/).scrollIntoViewIfNeeded();
      await page.getByRole("button", { name: "Show this site" }).scrollIntoViewIfNeeded();
    },
  },
  { name: "shots-review", open: (page) => review(page).then(() => page.getByRole("switch", { name: "Take pictures before and after" }).scrollIntoViewIfNeeded()) },
  { name: "shots-review-none", fixture: "shots-none", open: (page) => review(page).then(() => page.getByRole("switch", { name: "Take pictures before and after" }).scrollIntoViewIfNeeded()) },
  { name: "shots-running", fixture: "shots-running", open: (page) => page.getByRole("button", { name: "See what happened" }).click().then(() => page.getByText("Taking pictures").first().scrollIntoViewIfNeeded()) },
  { name: "shots-job", fixture: "shots", open: (page) => shotsJob(page).then(() => page.getByRole("button", { name: "Compare: Portfolio" }).scrollIntoViewIfNeeded()) },
  { name: "shots-side", fixture: "shots", open: compare("MC A") },
  { name: "shots-slide", fixture: "shots", open: compare("MC A", "Slide") },
  { name: "shots-changes", fixture: "shots", open: compare("Corner Bakery", "Changes") },
  { name: "shots-one", fixture: "shots", open: compare("MC A", undefined, "/checkout/") },
  { name: "shots-roll-back", fixture: "shots", open: (page) => compare("MC A")(page).then(() => page.getByRole("button", { name: "Roll back to 10.2.0" }).click()) },
  {
    name: "shots-gone",
    fixture: "shots-gone",
    open: async (page) => {
      await page.getByRole("button", { name: "See what happened" }).click();
      await page.getByRole("button", { name: "Compare: MC A" }).click();
      await page.getByText(/deleted after 30 days/).waitFor();
    },
  },
  { name: "shots-settings", open: shotsCard },
  { name: "shots-settings-none", fixture: "shots-none", open: shotsCard },
  { name: "shots-settings-delete", open: (page) => shotsCard(page).then(() => page.getByRole("button", { name: "Delete the pictures" }).click()) },
  { name: "closed-halfway", fixture: "closed", open: (page) => page.getByRole("button", { name: "See what happened" }).waitFor() },
  { name: "closed-halfway-job", fixture: "closed", open: (page) => page.getByRole("button", { name: "See what happened" }).click() },
  { name: "plugins", open: nav("Plugins") },
  {
    name: "plugins-inspector",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: /^WooCommerce on MC A/ }).click();
    },
  },
  {
    name: "plugins-rollback",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: /^WooCommerce on MC A/ }).click();
      await page.getByRole("button", { name: "Choose an older version" }).click();
      await page.getByRole("radio", { name: "10.1.0" }).check();
    },
  },
  { name: "themes", open: nav("Themes") },
  {
    name: "themes-inspector",
    open: async (page) => {
      await nav("Themes")(page);
      await page.getByRole("button", { name: /^Twenty Twenty-Five on MC A/ }).click();
    },
  },
  {
    name: "themes-roll-back",
    open: async (page) => {
      await nav("Themes")(page);
      await page.getByRole("button", { name: /^Twenty Twenty-Five on MC A/ }).click();
      await page.getByRole("button", { name: "Roll back to 1.1" }).click();
    },
  },
  {
    name: "install",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: "Install a plugin" }).click();
      await page.getByRole("searchbox", { name: "Search WordPress.org plugins" }).fill("seo");
      await page.keyboard.press("Enter");
      await page.getByRole("list", { name: "Plugins found" }).waitFor();
    },
  },
  {
    name: "install-sites",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: "Install a plugin" }).click();
      await page.getByRole("searchbox", { name: "Search WordPress.org plugins" }).fill("seo");
      await page.keyboard.press("Enter");
      await page.getByRole("button", { name: "Choose Rank Math SEO" }).click();
    },
  },
  {
    name: "install-zip",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: "Install a plugin" }).click();
      await page.getByLabel("Choose a zip file").setInputFiles({ name: "acme-bookings-3.2.zip", mimeType: "application/zip", buffer: Buffer.from("PK\x03\x04") });
      await page.getByRole("checkbox", { name: "Install on MC A" }).waitFor();
    },
  },
  {
    name: "install-bundle-edit",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: "Install a plugin" }).click();
      await page.getByRole("button", { name: "Edit the New shop bundle" }).click();
    },
  },
  {
    name: "install-bundle",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: "Install a plugin" }).click();
      await page.getByRole("button", { name: "Install New shop" }).click();
    },
  },
  {
    // Search lives in the palette: commands, then sites, plugins, themes, clients, posts and pages.
    name: "palette-search",
    open: async (page) => {
      await palette(page);
      await page.getByRole("combobox", { name: "Search or run a command" }).fill("menu");
      await page.getByRole("group", { name: "Posts and pages" }).getByRole("option").first().waitFor();
    },
  },
  { name: "check-add-failed", fixture: "check-ok", open: findOut },
  { name: "check-running", fixture: "check-running", open: checkOf(/step 9 of 18/) },
  { name: "check-problem", fixture: "check-problem", open: checkOf(/^Stopped at: Plugin/) },
  { name: "check-firewall", fixture: "check-firewall", open: checkOf(/^Stopped at: REST API/) },
  { name: "check-moved", fixture: "check-moved", open: checkOf(/^Stopped at: Address change/) },
  { name: "check-good", fixture: "check-ok", open: checkOf(/^Everything a connection needs works/) },
  { name: "check-report", fixture: "check-ok", open: (page) => checkOf(/^Everything/)(page).then(() => seeReport(page)) },
  { name: "check-offline", fixture: "check-offline", open: checkOf(/offline/) },
  {
    name: "check-stopped",
    fixture: "check-running",
    open: async (page) => {
      await checkOf(/step 9 of 18/)(page);
      await page.getByRole("button", { name: "Stop", exact: true }).click();
      await page.getByText("Stopped by you.").waitFor();
    },
  },
  {
    name: "check-notes",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^Corner Bakery / }).click();
      await page.getByRole("button", { name: "Check the connection" }).click();
      await page.getByText("It works, with 1 note.").waitFor();
      await page.getByRole("button", { name: /^Note Sign-in header/ }).click();
    },
  },
  {
    name: "check-ask",
    open: async (page) => {
      await palette(page);
      await page.getByRole("combobox", { name: "Search or run a command" }).fill("check a connection");
      await page.getByRole("option", { name: "Check a connection" }).click();
      await page.getByRole("dialog", { name: "Connection check" }).waitFor();
    },
  },
  {
    name: "check-computer",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("button", { name: "Check this computer" }).click();
      await page.getByText("Everything on this computer works.").waitFor();
    },
  },
  {
    name: "settings-help",
    open: async (page) => {
      await nav("Settings")(page);
      await page.getByRole("button", { name: "Check this computer" }).scrollIntoViewIfNeeded();
    },
  },
  { name: "channels-none", open: channels },
  { name: "channels-list", fixture: "channels", open: channels },
  { name: "channels-loading", fixture: "channels-loading", open: channels },
  { name: "channels-failed", fixture: "channels-error", open: channels },
  { name: "channels-menu", fixture: "channels", open: (page) => channels(page).then(() => page.getByRole("button", { name: /^More for Slack,/ }).click()) },
  { name: "channels-email", open: addChannel("email") },
  {
    name: "channels-email-gmail",
    open: async (page) => {
      await addChannel("email")(page);
      await page.getByRole("dialog").getByRole("textbox", { name: "From" }).fill("corner.bakery@gmail.com");
      await page.getByRole("dialog").getByRole("combobox", { name: "To" }).fill("ann@example.com");
      await page.keyboard.press("Enter");
      await page.getByRole("dialog").getByRole("combobox", { name: "To" }).fill("bob@example.com");
      await page.keyboard.press("Enter");
      await page.getByLabel("Password").fill("wrong");
    },
  },
  {
    name: "channels-email-refused",
    open: async (page) => {
      await addChannel("email")(page);
      await page.getByRole("dialog").getByRole("textbox", { name: "From" }).fill("corner.bakery@gmail.com");
      await page.getByRole("dialog").getByRole("combobox", { name: "To" }).fill("ann@example.com");
      await page.keyboard.press("Enter");
      await page.getByLabel("Password").fill("wrong");
      await page.getByRole("button", { name: "Save and send a test" }).click();
      await page.getByRole("button", { name: "Save without a test" }).waitFor();
    },
  },
  { name: "channels-slack", open: addChannel("Slack") },
  { name: "channels-discord", open: addChannel("Discord") },
  { name: "channels-telegram", open: addChannel("Telegram") },
  { name: "channels-telegram-list", fixture: "telegram", open: channels },
  { name: "channels-telegram-wrong", open: telegram("wrong", /doesn't know this bot token/) },
  { name: "channels-telegram-offline", open: telegram("offline", /This computer is offline/) },
  { name: "channels-telegram-checked", open: telegram("good", "Press Start in the chat that opens.") },
  { name: "channels-telegram-waiting", open: telegram("slow", /^Waiting for you/, "Open Telegram") },
  {
    name: "channels-telegram-found",
    open: async (page) => {
      await telegram("team", "Press Start in the chat that opens.")(page);
      await page.getByRole("radio", { name: "A group" }).check();
      await page.getByRole("button", { name: "Open Telegram" }).click();
      await page.getByText(/^Found/).waitFor();
    },
  },
  {
    name: "channels-telegram-chosen",
    open: async (page) => {
      await telegram("good", /^Found/, "Open Telegram")(page);
      await page.getByRole("button", { name: "Yes, use this chat" }).click();
      await page.getByText(/^Alerts go to/).waitFor();
    },
  },
  { name: "channels-telegram-late", open: telegram("late", /^Nothing came from Telegram/, "Open Telegram") },
  { name: "channels-telegram-webhook", open: telegram("hook", /^This bot already hands/) },
  {
    name: "channels-telegram-hand",
    open: async (page) => {
      await telegram("good", "Press Start in the chat that opens.")(page);
      await page.getByRole("radio", { name: "A channel, or by its ID" }).check();
      await page.getByLabel("Chat ID").fill("@bakery_news");
    },
  },
  {
    name: "channels-telegram-edit",
    fixture: "telegram",
    open: async (page) => {
      await channels(page);
      await page.getByRole("button", { name: /^More for Telegram, to Shop team/ }).click();
      await page.getByRole("menuitem", { name: "Edit" }).click();
      await page.getByText("sent by @corner_alerts_bot").waitFor();
    },
  },
  {
    name: "channels-edit",
    fixture: "channels",
    open: async (page) => {
      await channels(page);
      await page.getByRole("button", { name: /^More for Email, to joe/ }).first().click();
      await page.getByRole("menuitem", { name: "Edit" }).click();
      await page.getByRole("textbox", { name: "Server" }).fill("smtp.example.org");
    },
  },
  {
    name: "channels-delete",
    fixture: "channels",
    open: async (page) => {
      await channels(page);
      await page.getByRole("button", { name: /^More for Slack,/ }).click();
      await page.getByRole("menuitem", { name: "Delete" }).click();
      await page.getByRole("dialog", { name: "Stop sending alerts to Slack?" }).waitFor();
    },
  },
  { name: "channels-alert", fixture: "channel-stopped", open: alerts },
  {
    name: "channels-from-alert",
    fixture: "channel-stopped",
    open: async (page) => {
      await alerts(page);
      await page.getByRole("button", { name: "Open Settings: Alerts to Slack have stopped" }).click();
      await page.getByText(/^Stopped: Slack/).waitFor();
      await expect(page.getByRole("heading", { name: "Alerts elsewhere" })).toBeInViewport();
    },
  },
  { name: "rules-updates", fixture: "rules", open: held },
  { name: "rules-updates-own", fixture: "allheld", open: held },
  { name: "rules-menu", fixture: "rules", open: rowMenu("Corner Bakery") },
  { name: "rules-ignore-fix", open: (page) => rowMenu("", "WooCommerce")(page).then(() => page.getByRole("menuitem", { name: "Ignore version 10.3.0" }).click()) },
  { name: "rules-news", open: whatsNew("WooCommerce", "10.2.1") },
  { name: "rules-news-loading", open: whatsNew("Akismet Anti-spam: Spam Protection") },
  { name: "rules-news-failed", fixture: "window", open: whatsNew("Yoast SEO", "WordPress.org didn't answer.") },
  { name: "rules-news-none", open: whatsNew("Twenty Twenty-Five", "This maker doesn't share its changes with WordPress.") },
  { name: "rules-news-wordpress", open: whatsNew("WordPress", "WordPress describes each release on its own page.") },
  { name: "rules-pick", fixture: "rules", open: (page) => nav("Updates")(page).then(() => page.getByRole("button", { name: /^Update all/ }).click()) },
  { name: "rules-review", fixture: "rules", open: review },
  { name: "rules-review-queue", fixture: "window", open: review },
  {
    name: "rules-queued-list",
    fixture: "missed",
    open: async (page) => {
      await nav("Updates")(page);
      // A short table: a row scrolling under its fixed head is too small a target for axe.
      await page.locator(".updates").getByText(/^Themes/).first().click();
      await page.getByRole("region", { name: "Waiting for the update window" }).scrollIntoViewIfNeeded();
    },
  },
  { name: "rules-queued", fixture: "window", open: queuedJob },
  { name: "rules-run-now", fixture: "window", open: (page) => queuedJob(page).then(() => page.getByRole("button", { name: "Run now" }).click()) },
  { name: "rules-settings", fixture: "rules", open: rulesCard },
  { name: "rules-settings-window", fixture: "window", open: rulesCard },
  {
    name: "rules-site",
    fixture: "own",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^Corner Bakery / }).click();
      await page.getByRole("heading", { name: "Update rules" }).scrollIntoViewIfNeeded();
    },
  },
  {
    name: "rules-site-edit",
    fixture: "own",
    open: async (page) => {
      await nav("Sites")(page);
      await page.getByRole("gridcell", { name: /^Corner Bakery / }).click();
      await page.getByRole("button", { name: "Change", exact: true }).first().click();
      await page.getByRole("button", { name: "Save for this site" }).scrollIntoViewIfNeeded();
    },
  },
  { name: "rules-security", fixture: "rules", open: (page) => nav("Security")(page).then(() => page.getByRole("list", { name: "Fixes on hold" }).scrollIntoViewIfNeeded()) },
  {
    name: "rules-plugins",
    fixture: "rules",
    open: async (page) => {
      await nav("Plugins")(page);
      await page.getByRole("button", { name: /^Akismet.* on MC A:/ }).click();
    },
  },
  { name: "rules-alerts", fixture: "missed", open: alerts },
  { name: "loading", fixture: "loading" },
  { name: "error", fixture: "error" },
  // Everything that can wait for a person, on one Overview.
  { name: "overview-busy", fixture: "rep-busy" },
  // The pages with other sites than the usual six: more, one on its first day, none that can be read, and names with no end.
  ...["fleet12", "fleet300", "first", "signed-out", "basic", "long"].flatMap((fixture) =>
    ["Overview", "Sites", "Updates", "Plugins", "Themes", "Content", "Users", "Comments", "Monitoring", "Security", "Backups", "Clients", "Store", "Reports", "AI"].map((page) => ({ name: `${fixture}-${page.toLowerCase()}`, fixture, open: nav(page) })),
  ),
  ...FIRST,
];

/** SLOW_REACT=100 npx playwright test: React's queue is this many ms late, as on a busy computer, so a step that runs ahead of the page's listeners fails. */
const slowReact = (ms: number) => {
  // Once in a page, however many screens a test opens in it.
  if (Object.hasOwn(MessagePort.prototype.postMessage, "late")) return;
  const later = window.setTimeout.bind(window);
  const post = MessagePort.prototype.postMessage;
  const slow = function (this: MessagePort, ...a: unknown[]) {
    later(() => post.apply(this, a as Parameters<typeof post>), ms);
  };
  MessagePort.prototype.postMessage = Object.assign(slow, { late: true }) as typeof post;
};

/** Load the app with a theme and density already chosen, then open the screen. */
export async function show(page: Page, s: Screen, theme: string, density = "comfortable") {
  await page.addInitScript(
    ([t, d]) => {
      localStorage.setItem("mc-theme", t);
      localStorage.setItem("mc-density", d);
    },
    [theme, density],
  );
  if (process.env.SLOW_REACT) await page.addInitScript(slowReact, Number(process.env.SLOW_REACT));
  await page.goto(`/?fixture=${s.fixture ?? "fleet"}`);
  await page.locator(".app, .ob").first().waitFor();
  if (s.fixture !== "loading" && s.fixture !== "error") await page.locator(".body > *, .ob-main > *").first().waitFor();
  await settled(page);
  await s.open?.(page);
  // A page's code loads as its own chunk; its stand-in goes once the page is drawn.
  if (s.fixture !== "loading" && s.fixture !== "error") await page.locator(".body > :not(.phead):not(.page-loading), .ob-main > *").first().waitFor();
  await page.locator(".page-loading").waitFor({ state: "detached" });
  await page.evaluate(() => document.fonts.ready);
  await settled(page);
}
