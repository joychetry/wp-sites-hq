// SPDX-License-Identifier: GPL-3.0-or-later
// A stand-in for the Tauri core so Playwright can drive the UI in a plain
// browser (vite --mode mock). Pick the data with ?fixture=fleet|fleet300|offline|again|refused|autostart|first|empty|loading|error|crash|check-problem|check-firewall|check-moved|check-folder|check-offline|check-running|bk-none|bk-running|...
// and alerts-none|alerts-hidden|alerts-loading|alerts-error for the Alerts sheet
// (first: one site, as just after adding it).
import { NO_RULES } from "../src/demo";
import SHOT from "../../crates/core/tests/pictures/page.png?inline";
import SHOT_EDITED from "../../crates/core/tests/pictures/edited.png?inline";
import SHOT_NO_MENU from "../../crates/core/tests/pictures/no-menu.png?inline";
import { FIRST_STOPS, firstOf, firstSite, readList } from "./mock-first";
import { version } from "../package.json";
import { ACF_FIELDS } from "./acf-fixture";
import { PRO_TOOLS, proSites, siteTools } from "./site-tools-fixture";
import { vulnTitle } from "../src/format";
import { inWindow } from "../src/fleet";
import type { Action, Backup, BackupBusy, BackupNote, Backups, ActivityRow, Alert, AppSettings, BackupFirst, BackupKeep, BackupLook, LeaveOut, LeftOut, BackupPlan, Channel, ChannelEdit, OpenedBackups, HandLook, Restore, Held, Rule, UpdateWindow, ReportAsk, ReportBranding, ReportEdits, ReportMail, ReportRun, ReportSchedule, ScheduleEdit, OpenReport, PastReport, Bundle, Change, Check, CheckFix, CheckStep, Client, Comment, Cost, Controls, Entry, Item, Job, Kept, Media, Monitor, PicturePage, SitePictures, Post, PostType, Product, Advisory, SecurityReport, Site, SiteInventory, Summary, User } from "../src/api";

const now = Math.floor(Date.now() / 1000);
// Real tool names first, so the screens offer the actions a Classic Monks site has.
const TOOLS = [
  "get-hq-status",
  "get-site-snapshot",
  "update-plugin",
  "rollback-plugin",
  "list-plugin-versions",
  "activate-plugin",
  "deactivate-plugin",
  "uninstall-plugin",
  "set-plugin-auto-update",
  "install-plugin",
  "install-zip",
  "update-theme",
  "restore-previous-version",
  "activate-theme",
  "delete-theme",
  "update-core",
  "update-translations",
  "list-post-types",
  "get-post-meta",
  "list-revisions",
  "restore-revision",
  "untrash-post",
  "get-media",
  "upload-media",
  "update-media",
  "replace-media",
  "restore-replaced-media",
  "trash-media",
  "restore-media",
  "get-acf-fields",
  "update-acf-fields",
  "get-users",
  "create-user",
  "update-user",
  "delete-user",
  "send-password-reset",
  "get-comments",
  "moderate-comment",
  "reply-to-comment",
  "create-login-link",
  "get-features",
  "update-features",
  "get-settings-schema",
  "get-settings",
  "update-settings",
  "list-ai-activity",
  "undo-operation",
  "list-pending-approvals",
  "get-404-report",
  "get-search-report",
  "get-unused-media-report",
  "get-login-security-report",
  "get-2fa-report",
  "list-products",
  "get-store-overview",
  "update-products",
  ...PRO_TOOLS,
];
const ABILITIES = [...TOOLS, ...Array(184 - TOOLS.length).fill("x")];
const fixture = new URLSearchParams(location.search).get("fixture") ?? "fleet";
const none = fixture === "empty" || fixture.startsWith("ob-");

function site(over: Partial<Site>): Site {
  return {
    id: 1,
    url: "https://mc-a.local",
    name: "MC A",
    mode: "classic_monks",
    api_url: "https://example.com/wp-json/classic-monks/v1/mcp",
    username: null,
    wp_version: "7.1.3",
    php_version: "8.4.26",
    cm_version: "2.6.0",
    capabilities: {
      operator: true,
      abilities: ABILITIES,
      hq_status: true,
      approvals: true,
      degraded: false,
      plugin: { name: "Classic Monks Pro", version: "2.6.0" },
      connector: { version: "1.1.0", hosts: [{ name: "Classic Monks Pro", version: "2.6.0", connector: "1.1.0" }] },
    },
    sign_in_again: false,
    health: "ok",
    health_detail: "Answered in 0.8 s.",
    checked_at: now - 120,
    group: null,
    tags: [],
    notes: [],
    added_at: 0,
    agent_access: false,
    client_id: null,
    client: null,
    icon: "v1",
    folder_user: null,
    check_pages: [],
    ...over,
  };
}

// A favicon per site: a coloured rounded square or circle with the name's first letter.
const ICON_COLOURS = ["#e4572e", "#2e86ab", "#3bb273", "#7768ae", "#f4a259", "#1b998b", "#c03221"];
function iconFor(s: Site): string {
  const fill = ICON_COLOURS[(s.id - 1) % ICON_COLOURS.length];
  const shape = s.id % 2 ? `<rect width="32" height="32" rx="7" fill="${fill}"/>` : `<circle cx="16" cy="16" r="16" fill="${fill}"/>`;
  const letter = (s.name.match(/[a-z0-9]/i)?.[0] ?? "W").toUpperCase();
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">${shape}<text x="16" y="22" font-family="sans-serif" font-size="17" font-weight="700" fill="#fff" text-anchor="middle">${letter}</text></svg>`;
  return `data:image/svg+xml,${encodeURIComponent(svg)}`;
}

// WordPress.org pictures: plugin icons (square, their own colours) and theme screenshots (4:3, cropped
// in the tiles). Classic Monks, Bricks and the rest aren't in the directory, so their tiles show monograms.
const svg = (w: number, h: number, body: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}">${body}</svg>`)}`;
const mark = (fill: string, ink: string, letter: string) =>
  svg(128, 128, `<rect width="128" height="128" fill="${fill}"/><text x="64" y="${letter.length > 1 ? 80 : 86}" font-family="sans-serif" font-size="${letter.length > 1 ? 44 : 64}" font-weight="700" fill="${ink}" text-anchor="middle">${letter}</text>`);
const PACKAGE_ICONS: Record<string, string> = {
  "plugin/woocommerce": mark("#7f54b3", "#ffffff", "Woo"),
  "plugin/akismet": mark("#357b49", "#ffffff", "A"),
  "plugin/elementor": svg(128, 128, `<rect width="128" height="128" fill="#92003b"/><rect x="40" y="36" width="12" height="56" fill="#fff"/><rect x="62" y="36" width="28" height="12" fill="#fff"/><rect x="62" y="58" width="28" height="12" fill="#fff"/><rect x="62" y="80" width="28" height="12" fill="#fff"/>`),
  "plugin/wordpress-seo": mark("#a4286a", "#ffffff", "Y"),
  "plugin/seo-by-rank-math": mark("#e1e8f8", "#4b2ea8", "R"),
  "plugin/jetpack": svg(128, 128, `<rect width="128" height="128" fill="#ffffff"/><circle cx="64" cy="64" r="48" fill="#069e08"/><path d="M60 26v54H34zM68 102V48h26z" fill="#fff"/>`),
  "theme/twentytwentyfive": svg(1200, 900, `<rect width="1200" height="900" fill="#fbf7ee"/><rect width="1200" height="120" fill="#ffffff"/><text x="80" y="76" font-family="serif" font-size="40" fill="#111">Twenty Twenty-Five</text><text x="80" y="420" font-family="serif" font-size="140" fill="#111">A calm,</text><text x="80" y="580" font-family="serif" font-size="140" fill="#111">clear voice</text><rect x="80" y="660" width="1040" height="240" fill="#d9c9a8"/>`),
};

const FLEET: Site[] = [
  site({
    group: "Clients",
    tags: ["shop", "woocommerce"],
    check_pages: ["/shop/"],
    capabilities: {
      operator: true,
      abilities: ABILITIES,
      hq_status: true,
      approvals: true,
      degraded: false,
      pending_approvals: 2,
      modules: { ai: true, woocommerce: true, security: false },
      plugin: { name: "Classic Monks Pro", version: "2.6.0" },
      connector: {
        version: "1.1.0",
        hosts: [
          { name: "Classic Monks Pro", version: "2.6.0", connector: "1.1.0" },
          { name: "WP Sites HQ", version: "0.2.0", connector: "1.1.0" },
        ],
      },
    },
    notes: [{ id: 1, body: "Client renews hosting in March.", added_at: now - 86400 * 3 }],
    agent_access: true,
    client_id: 1,
    client: "Corner Bakery",
  }),
  site({ id: 2, client_id: 1, client: "Corner Bakery", name: "Corner Bakery", url: "https://corner-bakery-and-cafe-downtown.local", group: "Clients", health: "down", health_detail: "The site didn't answer within 20 seconds.", checked_at: now - 60 }),
  site({ id: 3, name: "mc-c", url: "https://mc-c.local", mode: "basic", username: "admin", cm_version: null, capabilities: {}, health_detail: "Answered in 0.7 s." }),
  // 4 and 5 have no icon, so their tiles show the monogram.
  site({ id: 4, icon: null, name: "WP Sites HQ Test", url: "https://wpshq-test.local", cm_version: null, php_version: null, sign_in_again: true, capabilities: { abilities: [], hq_status: false, degraded: true }, checked_at: now - 10 }),
  site({ id: 5, icon: null, name: "Studio Blog", url: "https://studio-blog.local", wp_version: "7.1.2", php_version: "8.3.14", cm_version: null, capabilities: { abilities: [], hq_status: false, degraded: true }, health_detail: "Answered in 0.5 s." }),
  site({ id: 6, client_id: 2, client: "Studio North", name: "Portfolio", capabilities: { ...site({}).capabilities, plugin: { name: "WP Sites HQ", version: "0.4.0" }, connector: { version: "1.0.7", hosts: [{ name: "WP Sites HQ", version: "0.4.0", connector: "1.0.7" }] } }, url: "https://portfolio.local", group: "Personal", tags: ["static"], php_version: "8.3.14", health: "ok", health_detail: "Slow: the home page took 4.2 s.", checked_at: now - 3600 * 2 }),
];

// The first steps: nothing is here until a site is added, or one site when they were closed later on.
const first = firstSite(fixture, site({}), fixture === "ob-long" ? "Bäckerei und Konditorei Süßkind-Oberhauser am Marktplatz in Garmisch-Partenkirchen" : fixture === "ob-arabic" ? "مخبز الزاوية للخبز والحلويات" : undefined);
let AT = firstOf(fixture);
const later = fixture === "ob-done" || AT.site_id !== null;
let sites: Site[] = fixture === "empty" || (fixture.startsWith("ob-") && !later) ? [] : fixture.startsWith("ob-") ? [first.site] : fixture === "first" ? [{ ...FLEET[0] }] : proSites(FLEET.map((s) => ({ ...s })), fixture);

let BUNDLES: Bundle[] = none ? [] : [
  { id: 1, name: "New shop", plugins: [{ source: "woocommerce", name: "WooCommerce" }, { source: "wordpress-seo", name: "Yoast SEO" }, { source: "wp-mail-smtp", name: "" }] },
  { id: 2, name: "Blog basics", plugins: [{ source: "akismet", name: "Akismet" }, { source: "jetpack", name: "" }] },
];

let CLIENTS: Client[] = none || fixture === "noclients" ? [] : [
  { id: 1, name: "Corner Bakery", email: "rosa@corner-bakery.test", notes: "Pays by bank transfer, 14 days." },
  { id: 2, name: "Studio North", email: "hello@studio-north.test", notes: "" },
];
const cost = (id: number, on: { site_id?: number; client_id?: number }, kind: Cost["kind"], label: string, cents: number, currency: string, every: Cost["every"], renews_on: string | null = null): Cost => ({
  id, site_id: on.site_id ?? null, client_id: on.client_id ?? null, kind, label, cents, currency, every, renews_on,
});
let COSTS: Cost[] = none ? [] : [
  cost(1, { site_id: 1 }, "cost", "Hosting", 24000, "EUR", "year", "2027-03-01"),
  cost(2, { site_id: 2 }, "cost", "Domain", 1500, "EUR", "year", "2026-12-14"),
  cost(3, { site_id: 1 }, "cost", "WooCommerce Subscriptions licence", 27900, "USD", "year", "2027-05-20"),
  cost(4, { client_id: 1 }, "charge", "Care plan", 9900, "EUR", "month"),
  cost(5, { client_id: 2 }, "charge", "Care plan", 4900, "EUR", "month"),
  cost(6, { site_id: 6 }, "cost", "Hosting", 600, "EUR", "month", "2026-11-01"),
];

const item = (id: string, name: string, version: string, over: Partial<Item> = {}): Item => ({
  id,
  name,
  version,
  active: true,
  auto_update: false,
  update: null,
  ...over,
});
const CM = item("classic-monks/classic-monks.php", "Classic Monks", "2.6.0");
const WOO = "woocommerce/woocommerce.php";
const TT5 = item("twentytwentyfive", "Twenty Twenty-Five", "1.2");
const inv = (site_id: number, over: Partial<SiteInventory["inventory"]>): SiteInventory => ({
  site_id,
  fetched_at: now - 300,
  inventory: {
    wordpress: "7.1.3",
    wordpress_update: null,
    plugins: [],
    themes: [TT5],
    translations: 0,
    updates_known: true,
    needs_credentials: false,
    ...over,
  },
});
let inventory: SiteInventory[] =
  none
    ? []
    : [
        inv(1, {
          wordpress_update: "7.1.4",
          translations: 2,
          plugins: [
            CM,
            item(WOO, "WooCommerce", "10.2.0", { update: "10.3.0" }),
            item("elementor/elementor.php", "Elementor", "3.30.2", { active: false }),
            item("akismet/akismet.php", "Akismet Anti-spam: Spam Protection", "5.3", { update: "5.5", auto_update: true }),
          ],
          themes: [{ ...TT5, kept_version: "1.1" }, item("bricks", "Bricks", "2.4.3", { active: false, auto_update: null })],
        }),
        inv(2, {
          plugins: [item(WOO, "WooCommerce", "10.1.0", { update: "10.3.0" }), item("wordpress-seo/wp-seo.php", "Yoast SEO", "26.1", { update: "26.2" })],
        }),
        inv(3, {
          updates_known: false,
          plugins: [item(WOO, "WooCommerce", "10.3.0", { auto_update: null }), item("elementor/elementor.php", "Elementor", "3.30.2", { auto_update: null })],
        }),
        inv(6, {
          plugins: [CM, item("akismet/akismet.php", "Akismet Anti-spam: Spam Protection", "5.5")],
          themes: [{ ...TT5, update: "1.3" }],
        }),
      ];

const jobs: Job[] = [];
/** A job row's words and versions, as the real core builds them (crates/core/src/fleet.rs). */
function describe(c: Change): { label: string; from: string | null; to: string | null } {
  const i = inventory.find((x) => x.site_id === c.site_id)?.inventory;
  const plugin = (id: string) => i?.plugins.find((p) => p.id === id);
  const theme = (id: string) => i?.themes.find((t) => t.id === id);
  const a = c.action;
  const none = { from: null, to: null };
  switch (a.do) {
    case "update_plugin":
      return { label: `Update ${plugin(a.plugin)?.name ?? a.plugin}`, from: plugin(a.plugin)?.version ?? null, to: plugin(a.plugin)?.update ?? null };
    case "rollback_plugin":
      return { label: `Roll back ${plugin(a.plugin)?.name ?? a.plugin}`, from: plugin(a.plugin)?.version ?? null, to: a.version };
    case "activate_plugin":
      return { label: `Activate ${plugin(a.plugin)?.name ?? a.plugin}`, ...none };
    case "deactivate_plugin":
      return { label: `Deactivate ${plugin(a.plugin)?.name ?? a.plugin}`, ...none };
    case "delete_plugin":
      return { label: `Delete ${plugin(a.plugin)?.name ?? a.plugin}`, from: plugin(a.plugin)?.version ?? null, to: null };
    case "auto_update_plugin":
      return { label: `Turn ${a.on ? "on" : "off"} automatic updates for ${plugin(a.plugin)?.name ?? a.plugin}`, ...none };
    case "install_plugin":
      return { label: `Install ${a.source}`, ...none };
    case "update_theme":
      return { label: `Update the ${theme(a.theme)?.name ?? a.theme} theme`, from: theme(a.theme)?.version ?? null, to: theme(a.theme)?.update ?? null };
    case "rollback_theme":
      return { label: `Roll back the ${theme(a.theme)?.name ?? a.theme} theme`, from: theme(a.theme)?.version ?? null, to: a.version };
    case "activate_theme":
      return { label: `Use the ${theme(a.theme)?.name ?? a.theme} theme`, ...none };
    case "delete_theme":
      return { label: `Delete the ${theme(a.theme)?.name ?? a.theme} theme`, from: theme(a.theme)?.version ?? null, to: null };
    case "update_core":
      return { label: "Update WordPress", from: i?.wordpress ?? null, to: i?.wordpress_update ?? null };
    case "update_translations":
      return { label: "Update translations", ...none };
    case "install_zip":
      return { label: a.kind === "theme" ? `Install the theme from ${a.name}` : `Install ${a.name}`, ...none };
    case "publish_post":
      return { label: a.status === "publish" ? `Publish \u201c${a.title}\u201d` : `Add \u201c${a.title}\u201d as a ${a.status}`, ...none };
    case "set_post_status":
      return { label: a.status === "publish" ? `Publish \u201c${a.title}\u201d` : `Make \u201c${a.title}\u201d a ${a.status}`, ...none };
    case "trash_post":
      return { label: `Move \u201c${a.title}\u201d to the trash`, ...none };
    case "untrash_post":
      return { label: `Bring \u201c${a.title}\u201d back from the trash`, ...none };
    case "update_product":
      return { label: `Change ${a.name}`, ...none };
  }
}
const WOO_FATAL = "PHP Fatal error: Uncaught TypeError: wc_get_page_id(): Argument #1 must be of type string in ABSPATH/wp-content/plugins/woocommerce/includes/wc-page-functions.php on line 63";
/** `?fixture=broken`: the WordPress update breaks MC A, so what comes after it is not run. */
const BROKEN = (it: Job["items"][0]): Partial<Job["items"][0]> => {
  if (it.action.do === "update_core")
    return {
      state: "failed",
      message: `WordPress 7.1.4 is installed, but /shop/ now answers 500: ${WOO_FATAL}. The error comes from WooCommerce. WP Sites HQ doesn't put WordPress back. Open the site, or ask your host to restore a backup.`,
      blamed: { plugin: WOO, name: "WooCommerce" },
      landed: true,
    };
  if (it.action.do === "update_translations") return { state: "skipped", message: "Not run: an earlier change broke this site." };
  if (it.action.do === "deactivate_plugin") return { state: "done", message: "Done." };
  if (it.site_id === 2) return { state: "failed", message: "Updated, but the site no longer answers WP Sites HQ, so 10.1.0 couldn't be put back. The old copy is in wp-content on the server. Ask your host, or rename the plugin's folder to turn it off. The site stopped answering WP Sites HQ after the update." };
  return it.state === "failed" ? { state: "done", message: "Updated. The home page and 1 more page work." } : {};
};
/** `?fixture=closed`: the app closed halfway through a job, and looked at the site on the next start. */
if (fixture === "closed")
  jobs.push({
    id: 1, title: "Update 3 plugins on MC A", created_at: now - 900, finished_at: now - 60, proposed_by: "human", agent_app: null, confirmed_at: now - 900, declined_at: null, expired: false,
    items: (
      [
        ["Update Yoast SEO", "26.1", "26.2", "done", "Updated. The home page and 1 more page work."],
        ["Update WooCommerce", "10.2.0", "10.3.0", "failed", `WP Sites HQ closed during this change. 10.3.0 is installed now. /shop/ now answers 500: ${WOO_FATAL}. Roll back to 10.2.0 under Plugins.`],
        ["Update Akismet Anti-spam: Spam Protection", "5.3", "5.5", "skipped", "Not run: WP Sites HQ closed before it changed anything."],
      ] as const
    ).map(([label, from_version, to_version, state, message], i) => ({ id: i + 1, site_id: 1, site_name: "MC A", action: { do: "update_plugin", plugin: i === 1 ? WOO : "x/x.php" }, label, from_version, to_version, state, message, landed: state === "failed" })),
  });
// Pictures before and after. ?fixture=shots: a finished job with one of each, and its alert; shots-gone: they were
// deleted since; shots-running: they are being taken; shots-none: no browser on this computer.
const shots = fixture.startsWith("shots") || fixture === "rep-busy";
if (shots)
  jobs.push({
    id: 1, title: "Update WooCommerce on 5 sites", created_at: now - 900, finished_at: fixture === "shots-running" ? null : now - 60, proposed_by: "human", agent_app: null, confirmed_at: now - 900, declined_at: null, expired: false,
    items: (
      [
        [1, "MC A", "10.2.0", "done"],
        [2, "Corner Bakery", "10.1.0", fixture === "shots-running" ? "waiting" : "done"],
        [6, "Portfolio", "10.2.0", "done"],
        [5, "Studio Blog", "10.2.0", "done"],
        [4, "WP Sites HQ Test", "10.2.0", "rolled_back"],
      ] as const
    ).map(([site_id, site_name, from_version, state], i) => ({
      id: i + 1, site_id, site_name, action: { do: "update_plugin", plugin: WOO }, label: "Update WooCommerce", from_version, to_version: "10.3.0", state,
      message: state === "done" ? "Updated. The home page works." : state === "waiting" ? "Taking pictures first." : fixture === "shots" ? "Rolled back to 10.2.0. The home page answered 500 after the update." : "WP Sites HQ closed during this change. The site still runs 10.2.0.",
    })),
  });
if (shots) inventory = inventory.map((i) => (i.site_id === 1 ? { ...i, inventory: { ...i.inventory, plugins: i.inventory.plugins.map((p) => (p.id === WOO ? { ...p, kept_version: "10.2.0" } : p)) } } : i));
const shotsAt = new Date().setHours(14, 10, 0, 0) / 1000;
let shotsGone = fixture === "shots-gone" ? "age" : "";
const MENU = { before: [784, 24, 440, 32], after: [784, 24, 440, 32] } as PicturePage["areas"][0];
const lines = (y: number) => ({ before: [56, y, 824, 32], after: [56, y, 824, 32] }) as PicturePage["areas"][0];
function shotsOf(job: number): SitePictures[] {
  const j = jobs[job - 1];
  if (!j || !j.items.some((i) => /^update_/.test(i.action.do))) return [];
  const page = (id: number, over: Partial<PicturePage> = {}): PicturePage => ({ id, path: "/", looks: "same", note: "", areas: [], before: !shotsGone, after: !shotsGone, before_at: shotsAt, taken_at: shotsAt + 360, gone: shotsGone, ...over });
  if (!shots)
    return [...new Set(j.items.filter((i) => i.state !== "waiting").map((i) => i.site_id!))].map((site_id) => ({
      site_id, site_name: sites.find((s) => s.id === site_id)!.name, step: j.finished_at ? "done" : "between", looks: j.finished_at ? "same" : null, pages: [page(site_id * 10, j.finished_at ? {} : { looks: null, after: false })],
    }));
  if (fixture === "shots-running")
    return [
      { site_id: 2, site_name: "Corner Bakery", step: "before", looks: null, pages: [] },
      { site_id: 1, site_name: "MC A", step: "after", looks: null, pages: [page(10, { looks: null, after: false })] },
      { site_id: 6, site_name: "Portfolio", step: "between", looks: null, pages: [page(60, { looks: null, after: false })] },
    ];
  return [
    { site_id: 2, site_name: "Corner Bakery", step: "done", looks: "small", pages: [page(20, { looks: "small", areas: [lines(1432), lines(1656)] })] },
    { site_id: 4, site_name: "WP Sites HQ Test", step: "done", looks: null, pages: [page(40, { looks: null, before: false, after: false, before_at: null, taken_at: null, gone: "", note: "No pictures: this site is behind a folder password." })] },
    {
      site_id: 1, site_name: "MC A", step: "done", looks: "different",
      pages: [
        page(10, { looks: "different", areas: [MENU] }),
        page(11, { path: "/shop/" }),
        page(12, { path: "/checkout/", looks: null, after: false, note: "The after picture didn't work: the page took longer than 45 seconds." }),
      ],
    },
    { site_id: 6, site_name: "Portfolio", step: "done", looks: "same", pages: [page(60)] },
    { site_id: 5, site_name: "Studio Blog", step: "done", looks: null, pages: [page(50, { looks: null, before: false, after: false, before_at: null, taken_at: null, gone: "", note: "The before picture didn't work: the page answered 403." })] },
  ];
}
const shotsKept = (): Kept => ({ browser: fixture === "shots-none" ? null : { name: "Google Chrome", version: "143" }, bytes: none || shotsGone ? 0 : 19_293_798 });
/** Runs the job a step at a time; the second change fails, so the screens show both. */
function startJob(title: string, changes: Change[], labels: string[] = []): Job {
  const job: Job = {
    id: jobs.length + 1,
    title,
    created_at: now,
    finished_at: null,
    proposed_by: "human",
    agent_app: null,
    confirmed_at: now,
    declined_at: null,
    expired: false,
    items: changes.map((c, i) => {
      const d = describe(c);
      return {
        id: i + 1,
        site_id: c.site_id,
        site_name: sites.find((s) => s.id === c.site_id)?.name ?? "a site",
        action: c.action,
        label: labels[i] ?? d.label,
        from_version: d.from,
        to_version: d.to,
        state: "waiting" as Job["items"][0]["state"],
        message: "",
      };
    }),
  };
  jobs.push(job);
  const at = opensOf();
  if (windowed && changes.some((c) => inWindow(c.action))) {
    job.items.forEach((i) => (i.queued_for = at[i.site_id!]));
    return job;
  }
  play(job);
  return job;
}
function play(job: Job) {
  if (fixture === "bk-job-first") return void Object.assign(job.items[0], { state: "waiting", message: "Backing up the site first." });
  if (fixture === "bk-job-none") {
    const site = job.items[0].site_id;
    job.items.filter((i) => i.site_id === site).forEach((i) => Object.assign(i, { state: "skipped", no_backup: true, message: "Not run: the backup before it failed. The site didn't answer within 20 seconds." }));
    job.items.filter((i) => i.site_id !== site).forEach((i) => Object.assign(i, { state: "done", message: "Updated. The home page works." }));
    job.finished_at = now;
    return;
  }
  job.items.forEach((it, i) => {
    setTimeout(() => {
      it.state = "running";
      changed();
    }, 100 + i * 200);
    setTimeout(() => {
      const fail = i === 1;
      // A safe update that broke the site: put back, with the reason.
      const back = !fail && it.action.do === "update_plugin" && it.action.plugin === "akismet/akismet.php";
      it.state = fail ? "failed" : back ? "rolled_back" : "done";
      it.message = fail
        ? "The site took too long to answer. Nothing was changed."
        : back
          ? "Rolled back to 5.3. The home page answered 500 after the update: PHP Fatal error: Uncaught Error: Call to undefined function akismet_boot() in ABSPATH/wp-content/plugins/akismet/akismet.php on line 41. Automatic updates for it were turned off."
          : /^update_(plugin|theme|core)$/.test(it.action.do)
            ? it.site_id === 1
              ? "Updated. The home page and 1 more page work."
              : "Updated. The home page works."
            : it.action.do === "update_product"
              ? "Product changed."
              : "Done.";
      if (fixture === "broken") Object.assign(it, BROKEN(it));
      if (i === job.items.length - 1) job.finished_at = now;
      changed();
    }, 250 + i * 200);
  });
}
// AI: a plan an agent proposed, waiting for you, and who did what.
const planItem = (id: number, site_id: number, site_name: string, from: string) => ({
  id,
  site_id,
  site_name,
  action: { do: "update_plugin", plugin: WOO } as Action,
  label: "Update WooCommerce",
  from_version: from,
  to_version: "10.3.0",
  state: "waiting" as const,
  message: "",
});
let PLANS: Job[] =
  none
    ? []
    : [
        {
          id: 49,
          title: "Turn off Akismet on Portfolio",
          created_at: now - 8 * 86400,
          finished_at: null,
          proposed_by: "agent",
          agent_app: "Claude",
          confirmed_at: null,
          declined_at: null,
          expired: true,
          items: [{ ...planItem(4, 6, "Portfolio", "5.5"), action: { do: "deactivate_plugin", plugin: "akismet/akismet.php" }, label: "Turn off Akismet Anti-spam: Spam Protection", to_version: null }],
        },
        {
          id: 50,
          title: "Update WooCommerce on 3 sites",
          created_at: now - 240,
          finished_at: null,
          proposed_by: "agent",
          agent_app: "Claude",
          confirmed_at: null,
          declined_at: null,
          expired: false,
          items: [planItem(1, 1, "MC A", "10.2.0"), planItem(2, 2, "Corner Bakery", "10.1.0"), planItem(3, 6, "Portfolio", "10.2.0")],
        },
      ];
const entry = (id: number, ago: number, actor: Entry["actor"], site_name: string, what: string, outcome: Entry["outcome"], detail = ""): Entry => ({
  id,
  at: now - ago,
  actor,
  site_id: site_name ? 1 : null,
  site_name,
  what,
  outcome,
  detail,
});
const ENTRIES: Entry[] =
  none
    ? []
    : [
        entry(6, 240, "agent", "", "Proposed a plan: Update WooCommerce on 3 sites", "waiting", "3 changes on 3 sites. Waiting for you to confirm it under AI."),
        entry(5, 600, "agent", "MC A", "update-post", "done"),
        entry(4, 660, "agent", "MC A", "update-post", "waiting", "This change needs approval. Ask the user to open https://mc-a.local/wp-admin/admin.php?page=cm-ai-approve&op=44 and approve it, then call the same tool again with exactly the same arguments."),
        entry(3, 900, "agent", "Portfolio", "activate-plugin", "refused", "AI agents can only read this site: it has no AI agent access."),
        entry(2, 3600, "agent_confirmed", "Corner Bakery", "Update Yoast SEO", "failed", "The site took too long to answer."),
        entry(1, 7200, "human", "MC A", "Turned on AI agent access", "done"),
      ];

// Content: posts, pages and a custom post type, one page built with blocks and one with Elementor.
const tax = (name: string, label: string, hierarchical: boolean) => ({ name, label, hierarchical, can_add: true, rest_base: "" });
const ptype = (name: string, label: string, singular: string, taxonomies: PostType["taxonomies"] = []): PostType => ({
  name,
  label,
  singular,
  hierarchical: name === "page",
  supports: ["title", "editor", "thumbnail"],
  can_publish: true,
  can_delete: true,
  taxonomies,
  rest_base: "",
});
const TYPES = [
  ptype("post", "Posts", "Post", [tax("category", "Categories", true), tax("post_tag", "Tags", false)]),
  ptype("page", "Pages", "Page"),
  ptype("cm_book", "Books", "Book", [tax("cm_genre", "Genres", false)]),
];
const swatch = (fill: string) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="160" height="120"><rect width="160" height="120" fill="${fill}"/></svg>`)}`;
const media = (id: number, title: string, url: string, mime: string, alt: string, date: string, over: Partial<Media> = {}): Media => ({
  id,
  title,
  url,
  mime,
  alt,
  date,
  caption: "",
  description: "",
  file_name: `${title}.${mime === "application/pdf" ? "pdf" : mime === "image/png" ? "png" : "jpg"}`,
  author: "Joy",
  width: mime.startsWith("image/") ? 1600 : 0,
  height: mime.startsWith("image/") ? 1200 : 0,
  size: 284_000,
  thumb: url,
  usage: null,
  ...over,
});
let MEDIA: Media[] = [
  media(31, "shop-front", swatch("#c8a27a"), "image/jpeg", "The bakery's shop front at dawn", "2026-10-20 08:10:00", { caption: "Open from 7 every day", size: 412_000 }),
  media(32, "sourdough", swatch("#8a6a4f"), "image/jpeg", "A sliced sourdough loaf", "2026-10-18 12:00:00"),
  media(33, "menu-board", swatch("#3d5a4c"), "image/png", "", "2026-10-11 16:30:00", { size: 96_000 }),
  media(34, "price-list", "", "application/pdf", "", "2026-10-02 09:00:00", { size: 1_240_000 }),
  media(35, "croissants", swatch("#d9b26f"), "image/webp", "Butter croissants on a tray", "2026-09-28 07:45:00"),
  media(36, "team-photo", swatch("#6b7f8e"), "image/jpeg", "", "2026-09-14 15:20:00", { author: "Sam Okafor" }),
];
let TRASHED: number[] = [];
const STOPS = new Set<string>();
/** Sends a fake upload's progress in four steps, unless Stop comes first. */
async function sendSteps(key: string, size: number) {
  for (let i = 0; i <= 4; i++) {
    if (STOPS.delete(key)) throw "Stopped. Nothing was added.";
    progress.forEach((f) => f({ payload: { key, sent: Math.round((size * i) / 4), total: size } }));
    await new Promise((ok) => setTimeout(ok, 150));
  }
}
const post = (id: number, post_type: string, title: string, status: string, over: Partial<Post> = {}): Post => ({
  id,
  post_type,
  title,
  status,
  date: "2026-10-26 10:00:00",
  modified: "2026-10-27 15:42:00",
  link: `https://mc-a.local/?p=${id}`,
  featured_image: 0,
  featured_url: null,
  terms: {},
  meta: {},
  builder: null,
  blocks: [],
  locked: null,
  preview_link: `https://mc-a.local/?p=${id}&preview=true`,
  slug: title.toLowerCase().replace(/[^a-z0-9]+/g, "-"),
  excerpt: "",
  author_id: 1,
  author: "Joy Chetry",
  parent: 0,
  menu_order: 0,
  template: "",
  password: "",
  page_fields: true,
  choices: {
    authors: [
      { id: 1, name: "Joy Chetry" },
      { id: 3, name: "Ana Lima" },
    ],
    parents: post_type === "page" ? [{ id: 13, title: "Catering" }] : [],
    templates: post_type === "page" ? { "page-wide.php": "Wide page", "page-no-title": "Page No Title" } : {},
  },
  ...over,
});
let APP: AppSettings = { report_name: "Studio North", report_footer: "hello@studio-north.test", report_accent: "#1f6feb", white_label: false, search_console: false, agentedseo: false, auto_update: false, notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true }, ...NO_RULES };
let GSC = { on: false, client: false, connected: false };
const product = (id: number, name: string, regular_price: string, sale_price: string, stock_status: string, stock_quantity: number | null, sku = "", type = "simple"): Product => ({
  id, name, type, status: "publish", sku, price: sale_price || regular_price, regular_price, sale_price, stock_status, manage_stock: stock_quantity != null, stock_quantity, permalink: `https://mc-a.local/product/${id}`,
});
const PRODUCTS: Product[] = [
  product(61, "Sourdough loaf", "6.50", "", "instock", 24, "SD-01"),
  product(62, "Rye loaf", "5.80", "4.90", "instock", 2, "RY-01"),
  product(63, "Cinnamon buns, box of 4", "9.00", "", "outofstock", 0, "CB-04"),
  product(64, "Gift card", "25.00", "", "instock", null, "", "variable"),
];
const POSTS: Post[] = [
  post(11, "page", "Our menu", "publish", {
    meta: { opening_hours: "7:00 to 18:00", menu_pdf: "menu-autumn.pdf", gallery: ["31", "32"] },
    featured_image: 31,
    featured_url: MEDIA[0].url,
    blocks: [
      { index: 0, name: "core/heading", depth: 0, editable: true, html: "Fresh every morning", level: 2 },
      { index: 1, name: "core/paragraph", depth: 0, editable: true, html: "Bread from 7, cakes from 9. Ask about <strong>gluten free</strong> loaves." },
      { index: 2, name: "core/columns", depth: 0, editable: false, html: "Columns" },
      { index: 3, name: "core/image", depth: 1, editable: false, html: "Image" },
      { index: 4, name: "core/paragraph", depth: 1, editable: true, html: "Open Tuesday to Sunday." },
      { index: 5, name: "core/buttons", depth: 0, editable: false, html: "Book a table" },
    ],
  }),
  post(12, "page", "Home", "publish", { builder: "elementor", locked: "This page is built with Elementor, so its body is edited in Elementor. You can still change its title, status and featured image here." }),
  post(13, "page", "Catering", "draft"),
  post(21, "post", "Autumn opening hours", "publish", { terms: { category: [{ id: 2, name: "News" }], post_tag: [] } }),
  post(22, "post", "Pumpkin loaf is back", "future"),
  post(23, "post", "Hiring a morning baker", "pending"),
  post(24, "post", "Summer menu", "trash"),
  post(31, "cm_book", "Kind of Blue", "publish", { terms: { cm_genre: [{ id: 5, name: "Jazz" }] } }),
  post(25, "post", "Winter opening hours", "publish", {
    terms: { category: [{ id: 2, name: "News" }], post_tag: [] },
    excerpt: "Shorter days, the same bread.",
    blocks: [{ index: 0, name: "", depth: 0, editable: true, html: "From December we open at 8.\n\nWe are closed on <strong>Mondays</strong>, and the café shuts at 4.\n<ul>\n<li>Bread from 8</li>\n<li>Cakes from 10</li>\n</ul>" }],
  }),
  post(26, "post", "Monks test fields post", "publish", { terms: { category: [{ id: 1, name: "Uncategorized" }], post_tag: [] } }),
];
// The ACF group on "Monks test fields post": one field of every type.
let ACF = structuredClone(ACF_FIELDS) as { key: string; label: string; type: string; value?: unknown }[];
const TERMS: Record<string, { id: number; name: string }[]> = {
  category: [
    { id: 1, name: "Uncategorized" },
    { id: 2, name: "News" },
  ],
  post_tag: [{ id: 3, name: "seasonal" }],
  cm_genre: [
    { id: 5, name: "Jazz" },
    { id: 6, name: "Blues" },
  ],
};
const summary = (p: Post): Summary => ({ id: p.id, title: p.title, status: p.status, date: p.date, modified: p.modified, author: "Joy", link: p.link });

const user = (id: number, username: string, name: string, role: string): User => ({ id, username, email: `${username}@example.com`, name, role, registered: "2026-01-02 03:04:05" });
const USERS: Record<number, User[]> = {
  1: [user(1, "joy", "Joy Chetry", "administrator"), user(2, "sam", "Sam Okafor", "shop_manager"), user(3, "ana", "Ana Lima", "editor")],
  2: [user(1, "baker", "Rosa Baker", "administrator"), user(4, "till", "Front Till", "subscriber")],
  3: [user(1, "admin", "admin", "administrator"), user(5, "writer", "Guest Writer", "author")],
};
const ROLES = [
  { id: "administrator", name: "Administrator" },
  { id: "editor", name: "Editor" },
  { id: "author", name: "Author" },
  { id: "shop_manager", name: "Shop manager" },
  { id: "subscriber", name: "Subscriber" },
];
const comment = (id: number, author: string, post_title: string, content: string, date: string, status: Comment["status"] = "pending"): Comment => ({
  id,
  post_id: 5,
  post_title,
  author,
  email: `${author.toLowerCase().replace(/ .*/, "")}@example.com`,
  content,
  date,
  status,
  parent: 0,
});
let COMMENTS: Record<number, Comment[]> = {
  1: [
    comment(11, "Mira Patel", "Sourdough pancakes", "Made these on Sunday. Do you use <b>buttermilk</b> or plain milk?", "2026-10-28 09:41:00"),
    comment(12, "Tom", "Autumn opening hours", "Are you open on the bank holiday?", "2026-10-27 18:02:00"),
    comment(13, "Lena", "Sourdough pancakes", "Lovely recipe, thank you.", "2026-10-25 08:00:00", "approved"),
  ],
  3: [comment(14, "Guest", "Hello world", "First visit, nice blog &amp; photos.", "2026-10-28 07:15:00")],
};
// Classic Monks Pro 2.6 as mc-a reads it: the dashboard's tabs (AI, Woo and Bricks are off there), subtabs, and cards.
const tg = (name: string, label: string, on = false, locked = false, description = "") => ({ name, label, description, on, locked });
const num = (name: string, label: string, value: number, min: number, max: number, description = "") => ({ name, label, description, control: "number", options: [], min, max, step: 1, value });
const pick = (name: string, label: string, value: string, options: string[], description = "") => ({ name, label, description, control: "select", options, min: null, max: null, step: null, value });
const card = (title: string, toggles: ReturnType<typeof tg>[], settings: (ReturnType<typeof num> | ReturnType<typeof pick>)[] = [], elsewhere = 0) => ({ title, toggles, settings, elsewhere });
const sub = (key: string, label: string, description: string, cards: ReturnType<typeof card>[]) => ({ key: `subtab-${key}`, label, description, cards });
let CONTROLS: Controls = {
  on: 0,
  total: 803,
  tabs: [
    {
      key: "core",
      label: "Core",
      subtabs: [
        sub("setup", "Setup", "Initial site configuration, analytics tracking, code management, and server utilities.", [
          card(
            "Utilities",
            [
              tg("enable_plugin_download", "Plugin ZIP Download", false, false, "Allows downloading plugin ZIP files directly from the WordPress admin."),
              tg("enable_theme_download", "Theme ZIP Download", false, false, "Allows downloading theme ZIP files directly from the WordPress admin."),
              tg("enable_self_hosted_analytics", "Self-Host Google Analytics v4", true, false, "Self-host Google Analytics with a small, fast tracking script."),
              tg("analytics_disable_for_admins", "Disable for logged in admins", true, false, "Keep administrators out of your analytics."),
              tg("enable_code_manager", "Code Manager", false, true, "Manage PHP, CSS, and JavaScript code without editing theme files."),
            ],
            [],
            2,
          ),
          card("Modular Tabs", [tg("enable_tab_ai", "AI Tab", false, true), tg("enable_tab_woocommerce", "WooCommerce Tab", false, true), tg("enable_tab_bricks", "Bricks Builder Tab", false, true)]),
        ]),
        sub("content", "Content", "Post types, taxonomies, ordering and editorial tools.", [
          card("Custom Post Type & Taxonomy Controls", [tg("enable_post_type_switcher", "Post Type Switcher"), tg("enable_taxonomy_switcher", "Taxonomy Switcher"), tg("enable_order_post_types", "Order Post Types", true)], [], 1),
          card("Editorial Workflow", [tg("disable_edit_author", "Lock Post Author"), tg("enable_content_duplication", "Content Duplication", true), tg("enable_public_preview", "Public Preview")], [], 3),
        ]),
        sub("gutenberg", "Gutenberg", "Block editor tweaks.", [card("Gutenberg Editor", [tg("disable_gutenberg", "Disable Gutenberg"), tg("enable_block_visibility", "Block Visibility")])]),
        sub("users", "Users", "Accounts, roles and switching.", [card("User Management", [tg("enable_user_switching", "User Switching"), tg("enable_disable_user_account", "Disable User Accounts", false, true)])]),
        sub("logs", "Logs", "404s, redirects, searches and the debug log.", [
          card("Logs", [
            tg("enable_404_logging", "Enable 404 Error Logging", true),
            tg("enable_broken_link_detection", "Enable Broken Link Detection"),
            tg("enable_redirect_logging", "Enable Redirection & Logging"),
            tg("enable_search_logging", "Enable Search Logging", true),
            tg("enable_debug_logging", "Enable WP Debug Logging"),
          ]),
        ]),
      ],
    },
    {
      key: "performance",
      label: "Performance",
      subtabs: [
        sub("wp-optimizations", "WP Optimizations", "Trim what WordPress loads on every page.", [
          card(
            "WordPress Optimizations",
            [tg("disable_emojis", "Disable Emojis", true), tg("disable_embeds", "Disable Embeds"), tg("remove_query_strings", "Remove Query Strings")],
            [
              pick("limit_post_revisions", "Limit Post Revisions", "default", ["default", "disable", "1", "2", "3", "5", "10"]),
              pick("autosave_interval", "Autosave Interval", "default", ["default", "120", "300", "600"]),
            ],
          ),
        ]),
        sub("heartbeat", "Heartbeat", "How often the editor and dashboard call home.", [
          card("Heartbeat", [], [pick("disable_heartbeat", "Disable Heartbeat", "default", ["default", "disable_everywhere", "allow_posts"]), pick("heartbeat_frequency", "Heartbeat Frequency", "default", ["default", "30", "60", "120"])]),
        ]),
        sub("media", "Media Enhancements", "Uploads, image sizes and formats.", [
          card(
            "Media Enhancements",
            [
              tg("enable_svg_support", "SVG Support", false, false, "Allow SVG uploads to the media library, cleaned before saving."),
              tg("enable_auto_resize", "Resize Large Images", true, false, "Scale images down to a maximum size on upload."),
            ],
            [num("auto_resize_max_width", "Max Width (px)", 2560, 100, 10000), num("auto_resize_max_height", "Max Height (px)", 2560, 100, 10000), num("auto_resize_quality", "Image Quality (%)", 82, 1, 100, "JPEG and WebP quality, 1 to 100.")],
            3,
          ),
        ]),
        sub("lazy-loading", "Lazy Loading", "Load images and videos as they scroll into view.", [
          card(
            "Lazy Loading",
            [tg("enable_lazy_load", "Lazy Loading", true, false, "Load images and videos as they scroll into view."), tg("lazy_load_youtube", "YouTube Previews")],
            [num("lazy_load_threshold", "Loading Threshold (px)", 200, 0, 2000), num("lazy_load_animation_duration", "Animation Duration (ms)", 300, 0, 3000)],
            12,
          ),
        ]),
      ],
    },
    {
      key: "security",
      label: "Security",
      subtabs: [
        sub("wp-protection", "WP Protection", "Logins, XML-RPC and what WordPress tells strangers.", [
          card("WordPress Protection", [tg("enable_login_lockdown", "Login Lockdown", true, true, "Block an address after repeated failed logins."), tg("disable_xmlrpc", "Disable XML-RPC", false, true), tg("hide_wp_version", "Hide WordPress Version")], [], 18),
        ]),
        sub("2fa", "2FA", "Two-factor sign-in.", [card("Two-Factor Authentication", [tg("enable_2fa_totp", "Authenticator App", false, true), tg("enable_2fa_email", "Email Codes", false, true)], [], 9)]),
      ],
    },
    { key: "white-label", label: "White Label", subtabs: [sub("wp-branding", "Branding", "Your name on the dashboard.", [card("WordPress Branding", [tg("cm_enable_white_label", "White Label", false, true)], [], 5)])] },
    {
      key: "interface",
      label: "Interface",
      subtabs: [
        sub("folders", "Folders", "Folders for media, posts and pages.", [card("Folder Manager", [tg("enable_folder_manager", "Folder Manager"), tg("enable_media_folders", "Media Folders")], [], 5)]),
        sub("laser-loader", "Laser Loader", "A thin bar while pages load.", [
          card("Laser Loader", [tg("enable_laser_loader", "Laser Loader")], [pick("laser_loader_position", "Position", "top", ["top", "bottom"]), num("laser_loader_height", "Height (px)", 3, 1, 10)], 5),
        ]),
      ],
    },
    { key: "email", label: "Email", subtabs: [sub("email-settings", "Email Settings", "", [card("Email Settings", [tg("enable_smtp", "SMTP", false, false), tg("enable_email_log", "Email Log")], [], 1)])] },
    { key: "options", label: "Options", subtabs: [sub("enviroment", "Environment", "Staging, debug and import or export.", [card("Environment", [tg("enable_environment_badge", "Environment Badge", true)], [], 16)])] },
  ],
};
let ACTIVITY: ActivityRow[] = [
  { id: 41, time: "2026-10-28 09:30:12", who: "WP Sites HQ", tool: "update-features", status: "ok", summary: "", can_undo: true },
  { id: 40, time: "2026-10-28 09:12:40", who: "Claude", tool: "delete-post", status: "pending", summary: "", can_undo: false },
  { id: 39, time: "2026-10-27 21:53:28", who: "WP Sites HQ", tool: "update-post", status: "ok", summary: "", can_undo: false },
  { id: 38, time: "2026-10-27 20:10:02", who: "WP-CLI", tool: "update-settings", status: "undone", summary: "", can_undo: false },
];

// Security: what each site's last scan found.
const HAS: Record<string, number> = { "7.1.3": 46, "7.1.4": 24 };
/** A vulnerable WordPress as the core has it (crates/core/src/security.rs): one problem, and what to do. */
const wordpress = (installed: string, version: string | null): SecurityReport["vulnerabilities"][number] => {
  const left = version ? (HAS[version] ?? 0) : null;
  const todo = !version ? "No update is offered on this site yet." : left ? `Update to ${version}, which still has ${left} known vulnerabilities.` : `Update to ${version}, which has none known.`;
  return { kind: "wordpress", id: "", name: "WordPress", installed, title: "Known vulnerabilities in this version of WordPress", severity: installed === "7.1.3" ? "high" : null, fixed_in: null, link: null, count: HAS[installed], urgent: true, offer: { version, left }, todo };
};
const ADVISORIES: Advisory[] = [
  ["Unauthenticated SQL Injection via Nested WP_Meta_Query Relation", null],
  ["Unauthenticated Stored Cross-Site Scripting via Escaped Shortcode Attributes in Comments", null],
  ["Unauthenticated Private Taxonomy Term Disclosure via REST Search", null],
  ["Remote Code Execution during full-package core upgrades (CVE-2026-119977)", "high"],
  ["Authenticated (Author+) Private Note Publication via Admin Comment Type Change", null],
  ["Authenticated (Administrator+) Privilege Escalation to Super Administrator via Customizer Menu Preview", null],
].map(([what, severity]) => ({ title: `WordPress Core 4.1.0 - 7.1.4 - ${what}`, severity, link: "https://www.wordfence.com/threat-intel/vulnerabilities/wordpress-core/", unauthenticated: what!.startsWith("Unauth") }));
let SECURITY: SecurityReport[] =
  none
    ? []
    : [
        {
          site_id: 1,
          checked_at: now - 3 * 3600,
          vulnerabilities: [
            { kind: "plugin", id: WOO, name: "WooCommerce", installed: "10.2.0", title: "WooCommerce < 10.3.0 - Authenticated (Shop Manager+) Stored Cross-Site Scripting via product reviews", severity: "high", fixed_in: "10.3.0", link: "https://www.wordfence.com/threat-intel/vulnerabilities/" },
            { kind: "plugin", id: "elementor/elementor.php", name: "Elementor", installed: "3.30.2", title: "Elementor <= 3.30.2 - Contributor+ DOM-Based Stored XSS", severity: "medium", fixed_in: null, link: null },
          ],
          abandoned: [{ id: "wp-postratings/wp-postratings.php", name: "WP-PostRatings", version: "1.91", last_updated: now - 86400 * 900, closed: false, reason: null }],
          checksums: { checked: 5, not_verifiable: ["Classic Monks"], changed: [{ name: "WordPress", modified: ["wp-includes/version.php"], missing: [], added: ["wp-admin/x-shell.php"] }] },
          notes: [],
        },
        {
          site_id: 3,
          checked_at: now - 3 * 3600,
          vulnerabilities: [],
          abandoned: [{ id: "hello-dolly/hello.php", name: "Hello Dolly", version: "1.7.2", last_updated: null, closed: true, reason: "author-request" }],
          checksums: null,
          notes: ["Comparing files with WordPress.org needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."],
        },
        { site_id: 6, checked_at: now - 2 * 3600, vulnerabilities: [], abandoned: [], checksums: { checked: 3, not_verifiable: [], changed: [] }, notes: [] },
      ];

// Update rules (crates/core/src/rules.rs): ?fixture=rules (some ignored, some wait), allheld, window (updates
// run at night, one job queued), missed (its window went by, a night update broke a site), own (a site's own rules).
const ruled = ["rules", "allheld", "own"].includes(fixture);
const rule = (id: number, kind: Rule["kind"], pkg: string, name: string, version: string | null, site_id: number | null): Rule => ({ id, kind, package: pkg, name, version, site_id, rule: "ignore", created_at: now - 86400 });
const AKISMET = "akismet/akismet.php";
let RULES: Rule[] = !ruled ? [] : [
  rule(1, "plugin", AKISMET, "Akismet Anti-spam: Spam Protection", null, null),
  rule(2, "plugin", WOO, "WooCommerce", "10.3.0", 1),
  ...(fixture !== "allheld" ? [{ ...rule(5, "core", "wordpress", "WordPress", "7.1.4", null), rule: "no_wait" as const }, { ...rule(6, "plugin", WOO, "WooCommerce", "10.3.0", null), rule: "no_wait" as const }] : []),
  ...(fixture === "allheld" ? [rule(3, "core", "wordpress", "WordPress", "7.1.4", null), rule(4, "plugin", WOO, "WooCommerce", null, 2)] : []),
];
if (ruled) (APP = { ...APP, update_wait: 7 }), (inventory = inventory.map((i) => ({ ...i, inventory: { ...i.inventory, translations: 0 } })));
const night = () => {
  const d = new Date();
  d.setHours(2, 0, 0, 0);
  if (d.getTime() < Date.now()) d.setDate(d.getDate() + 1);
  return Math.floor(d.getTime() / 1000);
};
const windowed = fixture === "window" || fixture === "missed";
const NIGHT: UpdateWindow = { on: true, days: [1, 2, 3, 4, 5, 6, 7], from: "02:00", to: "05:00" };
if (windowed) APP = { ...APP, update_window: NIGHT };
if (ruled || windowed) sites = sites.map((s) => (s.id === 2 ? { ...s, health: "ok", health_detail: "Answered in 0.9 s." } : s));
if (fixture === "lost-page") sites = sites.map((s) => ({ ...s, agent_access: false }));
if (fixture === "own") sites = sites.map((s) => (s.id === 2 ? { ...s, update_wait: 0, update_window: { on: true, days: [1, 2, 3, 4, 5], from: "22:00", to: "23:30" } } : s));
const opensOf = () => (windowed ? Object.fromEntries(sites.map((s) => [s.id, night()])) : {});
function heldOf(site: number, kind: Rule["kind"], pkg: string, to: string | null): Held | null {
  if (!to) return null;
  const of = RULES.filter((r) => r.kind === kind && r.package === pkg && (r.site_id ?? site) === site && (r.version ?? to) === to);
  const fixes = !!SECURITY.find((r) => r.site_id === site)?.vulnerabilities.some((v) => v.id === pkg && v.fixed_in === to);
  const by = of.filter((r) => r.rule === "ignore");
  if (by.length) return { by: "ignored", reason: "Ignored by you", fixes, rules: by.map((r) => r.id) };
  if (!APP.update_wait || of.length || (fixes && !APP.update_wait_fixes)) return null;
  const until = new Date((now + 4 * 86400) * 1000);
  const checked = SECURITY.some((r) => r.site_id === site);
  return { by: "waits", reason: `Waits until ${until.toLocaleDateString("en-GB", { day: "numeric", month: "long" })}`, fixes, note: checked ? "" : "It isn't known whether it fixes a vulnerability: the last security scan is missing, old or incomplete." };
}
const withHeld = (all: SiteInventory[]): SiteInventory[] =>
  all.map((i) => ({
    ...i,
    inventory: {
      ...i.inventory,
      wordpress_held: heldOf(i.site_id, "core", "wordpress", i.inventory.wordpress_update),
      plugins: i.inventory.plugins.map((p) => ({ ...p, held: heldOf(i.site_id, "plugin", p.id, p.update) })),
      themes: i.inventory.themes.map((t) => ({ ...t, held: heldOf(i.site_id, "theme", t.id, t.update) })),
    },
  }));
if (windowed) {
  const j = startJob("Update WooCommerce on 2 sites", [1, 2].map((site_id) => ({ site_id, action: { do: "update_plugin", plugin: WOO } })));
  if (fixture === "missed") j.items.forEach((i) => (i.message = "This computer is offline. It starts when it's back, if the update window is still open."));
}

// Monitoring: home pages every 5 minutes, certificates, domains, PageSpeed.
const LOCAL_NOTE = "A local address: there's no domain to renew and PageSpeed can't reach it.";
const monitor = (site_id: number, over: Partial<Monitor> = {}): Monitor => ({
  site_id,
  public: false,
  checked_at: now - 90,
  up: true,
  status: 200,
  ms: 640,
  error: "",
  note: "",
  checking_since: null,
  offline: false,
  down_since: null,
  uptime_day: 100,
  uptime_month: 99.93,
  day: dayOf(site_id, over),
  cert_expires: now + 86400 * 61,
  cert_seen: now - 90,
  domain: null,
  domain_expires: null,
  domain_seen: null,
  domain_note: LOCAL_NOTE,
  pagespeed: null,
  ...over,
});
// 24 hourly points around the site's response time, wobbling a little; a down site's last hours are down.
function dayOf(id: number, over: Partial<Monitor>): Monitor["day"] {
  if (over.uptime_day === null) return Array(24).fill(null);
  const base = over.up === false ? 520 : (over.ms ?? 640);
  const downFrom = over.up === false ? 22 : over.uptime_day != null && over.uptime_day < 100 ? 23 : 24;
  return Array.from({ length: 24 }, (_, h) => (h >= downFrom ? { ms: null, up: false } : { ms: Math.round(base * (1 + 0.05 * Math.sin(h * 0.6 + id) + 0.03 * Math.sin(h * 2.1 + id * 3))), up: true }));
}

let MONITORS: Monitor[] =
  none
    ? []
    : [
        monitor(1, { ms: 412 }),
        monitor(2, { up: false, status: 0, ms: 20000, error: "The site didn't answer within 20 seconds.", down_since: now - 1500, uptime_day: 91.67, uptime_month: 99.42 }),
        monitor(3, { ms: 705, cert_expires: now + 86400 * 12 + 3600 }),
        monitor(4, { checked_at: null, up: null, uptime_day: null, uptime_month: null, cert_expires: null, domain_note: "" }),
        monitor(5, { ms: 530 }),
        monitor(6, {
          public: true,
          ms: 4210,
          uptime_day: 98.96,
          domain: "portfolio.example.com",
          domain_expires: now + 86400 * 23 + 3600,
          domain_seen: now - 3600,
          domain_note: "",
          pagespeed: { score: 72, lcp: "3.1 s", cls: "0.04", tbt: "180 ms", at: now - 86400 },
        }),
      ];

// ?fixture=fleet300: the fleet repeated to 300 sites, to check every list stays quick at that size.
// fleet12: the same with 12, more than one screen of a small window and no more.
if (fixture === "fleet300" || fixture === "fleet12") {
  const n = FLEET.length;
  sites = Array.from({ length: fixture === "fleet12" ? 12 : 300 }, (_, i) => ({ ...FLEET[i % n], id: i + 1, name: `${FLEET[i % n].name} ${i + 1}`, url: `https://site-${i + 1}.local`, group: `Group ${i % 12}` }));
  inventory = sites.map((s, i) => ({ ...inventory[i % inventory.length], site_id: s.id }));
  MONITORS = sites.map((s, i) => ({ ...MONITORS[i % MONITORS.length], site_id: s.id }));
}

// ?fixture=signed-out: every site needs a new sign-in. ?fixture=basic: every site is in Basic mode.
if (fixture === "signed-out") sites = sites.map((s) => ({ ...s, sign_in_again: true, capabilities: { abilities: [], hq_status: false, degraded: true } }));
if (fixture === "basic") sites = sites.map((s) => ({ ...s, mode: "basic", username: "admin", cm_version: null, capabilities: {}, agent_access: false }));

// ?fixture=long: the longest a person or a site may give: names, addresses, tags, errors and numbers.
const LONG = {
  site: "Bäckerei und Konditorei Süßkind-Oberhauser am Marktplatz in Garmisch-Partenkirchen",
  host: "baeckerei-und-konditorei-suesskind-oberhauser-am-marktplatz.garmisch-partenkirchen.example",
  client: "Van der Berg & Zonen Installatietechniek en Onderhoud Noord-Holland B.V.",
  plugin: "Advanced Shipping, Returns and Warehouse Labels for WooCommerce (Business Edition, formerly Shipping Suite)",
  error: "The site answered 503 (Service Unavailable) with the page \u201cScheduled maintenance of the hosting platform, back on Sunday\u201d after 3 tries in 60 seconds, at https://baeckerei-und-konditorei-suesskind-oberhauser-am-marktplatz.garmisch-partenkirchen.example/shop/.",
};
const long = fixture === "long";
if (long) {
  sites = sites.map((s) => ({ ...s, name: s.id === 3 ? "wpwebsitewithoutanyspaceinitsnamebecausesomebodytypeditthatway" : `${LONG.site} ${s.id}`, url: `https://${s.id === 1 ? "" : `site-${s.id}.`}${LONG.host}`, group: "Clients with a yearly maintenance contract", tags: ["woocommerce-with-subscriptions", "to be moved to the new server before spring", "bakery"], client: s.client_id ? LONG.client : null, health_detail: s.health === "down" ? LONG.error : s.health_detail }));
  CLIENTS = CLIENTS.map((c) => ({ ...c, name: `${LONG.client} ${c.id}`, email: `administration.and.accounts.payable@${LONG.host}` }));
  COSTS = COSTS.map((c) => ({ ...c, label: `${c.label} for the shop, the blog and the booking system, paid in advance`, cents: c.cents * 1_234 }));
  inventory = inventory.map((x) => ({ ...x, inventory: { ...x.inventory, plugins: x.inventory.plugins.map((p, i) => (i === 1 ? { ...p, name: LONG.plugin, version: "2026.10.31.1845-beta.2", update: "2026.12.24.0915-beta.14" } : p)) } }));
  MONITORS = MONITORS.map((m) => ({ ...m, ms: m.up ? (m.site_id === 1 ? 7 : 28_640) : m.ms, error: m.up === false ? LONG.error : m.error, uptime_month: m.uptime_month && (m.site_id === 1 ? 100 : 0.04), domain: m.domain && LONG.host }));
  SECURITY = SECURITY.map((x) => ({ ...x, vulnerabilities: x.vulnerabilities.map((v) => ({ ...v, name: LONG.plugin, installed: "2026.10.31.1845-beta.2", fixed_in: v.fixed_in && "2026.12.24.0915-beta.14" })) }));
  PRODUCTS.forEach((p, i) => Object.assign(p, { name: `${p.name}, baked in the wood-fired oven, sliced and packed for restaurants, hotels and markets`, sku: "SOURDOUGH-WOODFIRED-SLICED-0000000001", regular_price: i ? "1234567.89" : "0.05", sale_price: "", price: i ? "1234567.89" : "0.05", stock_quantity: p.stock_quantity && 1_234_567 }));
  for (const list of Object.values(USERS)) list.forEach((u) => Object.assign(u, { name: `Maximiliane-Friederike ${u.name} von Hohenstein-Oberhauser`, email: `${u.username}.von.hohenstein-oberhauser@${LONG.host}` }));
}

// The monitoring states a healthy week never shows, each on the usual sites.
const REFUSED = "Answered, but refused the check (403). A firewall or password may be blocking it.";
if (fixture === "offline") MONITORS = MONITORS.map((m) => ({ ...m, offline: true, checked_at: m.checked_at && now - 45 * 60 }));
if (fixture === "again") MONITORS = MONITORS.map((m) => (m.site_id === 1 ? { ...m, checking_since: now - 25, checked_at: now - 330 } : m));
if (fixture === "refused") {
  MONITORS = MONITORS.map((m) => (m.site_id === 1 ? { ...m, status: 403, note: REFUSED } : m));
  sites = sites.map((s) => (s.id === 1 ? { ...s, health_detail: REFUSED } : s));
}
// WordPress itself: "core-old" on two versions, "core-none" without an update, "core-one" the only problem, "core-unknown" not answered for.
if (fixture.startsWith("core-")) {
  const only = (site_id: number, v: SecurityReport["vulnerabilities"]): SecurityReport => ({ site_id, checked_at: now - 3 * 3600, vulnerabilities: v, abandoned: [], checksums: null, notes: [] });
  const offer = (id: number, from: string, to: string | null) => (inventory = inventory.map((i) => (i.site_id === id ? { ...i, inventory: { ...i.inventory, wordpress: from, wordpress_update: to } } : i)));
  if (fixture === "core-unknown") SECURITY = [{ ...only(1, []), unanswered: 1, notes: ["WPVulnerability didn't answer for 1 of the things this site runs. Scan again later."] }];
  else if (fixture === "core-none") (offer(1, "7.1.3", null), (SECURITY = [only(1, [wordpress("7.1.3", null)])]));
  else if (fixture === "core-one") (offer(1, "7.1.3", "7.2"), (SECURITY = [only(1, [wordpress("7.1.3", "7.2")])]));
  else {
    (offer(1, "7.1.3", "7.1.4"), offer(3, "7.1.3", "7.2"), offer(6, "7.1.4", "7.2"));
    SECURITY = SECURITY.map((r) => ({ ...r, vulnerabilities: [wordpress(...((r.site_id === 1 ? ["7.1.3", "7.1.4"] : r.site_id === 3 ? ["7.1.3", "7.2"] : ["7.1.4", "7.2"]) as [string, string])), ...r.vulnerabilities] }));
  }
}
if (fixture === "fleet300") SECURITY = sites.map((s, i) => ({ ...SECURITY[i % SECURITY.length], site_id: s.id, vulnerabilities: [wordpress("7.1.3", "7.2"), ...SECURITY[i % SECURITY.length].vulnerabilities] }));
// Alerts read the same facts as the screens, as the core does (crates/core/src/alerts.rs).
function alertsOf(): Alert[] {
  const nameOf = (id: number) => sites.find((s) => s.id === id)!.name;
  const row = (kind: string, site_id: number, severity: Alert["severity"], title: string, body: string, ago: number) => ({ kind, site_id, site: nameOf(site_id), severity, title, body, opened_at: now - ago });
  const days = (end: number) => `ends in ${Math.floor((end - now) / 86400)} days`;
  const list = [
    ...MONITORS.filter((m) => m.up === false).map((m) => row("down", m.site_id, "danger", `${nameOf(m.site_id)} is down`, m.error, 1500)),
    ...SECURITY.flatMap((r) => r.vulnerabilities.map((v) => row("vulnerability", r.site_id, v.severity === "high" || v.urgent ? "danger" : "warning", vulnTitle(v), `On ${nameOf(r.site_id)}. ${v.todo ? v.todo : v.fixed_in ? `Fixed in ${v.fixed_in}.` : "No fix yet."}`, 3 * 3600))),
    ...MONITORS.filter((m) => m.cert_expires && m.cert_expires < now + 15 * 86400).map((m) =>
      row("certificate", m.site_id, "warning", `The certificate ${days(m.cert_expires!)}`, `${sites.find((s) => s.id === m.site_id)!.url.slice(8)}. Free certificates usually renew by themselves before this. Check it with the host.`, 2 * 86400),
    ),
    ...MONITORS.filter((m) => m.domain_expires).map((m) => row("domain", m.site_id, "warning", `${m.domain} ${days(m.domain_expires!)}`, "Renew it where the domain was bought.", 7 * 86400)),
    ...sites.filter((s) => s.sign_in_again).map((s) => row("sign_in", s.id, "warning", `${s.name} needs you to sign in again`, "Checks, updates and reports leave it out until then.", 86400)),
  ];
  const order = { danger: 0, warning: 1, info: 2 };
  return list.sort((a, b) => order[a.severity] - order[b.severity]).map((a, i) => ({ ...a, id: i + 1, resolved_at: null, hidden: false, seen: i > 2 }));
}
if (fixture === "missed") queueMicrotask(() => {
  const at = { hidden: false, seen: false, resolved_at: null };
  ALERTS = [
    { id: 801, kind: "broke", site_id: 1, site: "MC A", severity: "danger", title: "MC A broke in your update window", body: "Update WordPress: WordPress 7.1.4 is installed, but /shop/ now answers 500. WP Sites HQ doesn't put WordPress back.", opened_at: now - 6 * 3600, ...at },
    { id: 802, kind: "missed", site_id: null, site: null, severity: "warning", title: "Updates missed their window", body: "Update WooCommerce on 2 sites: this computer was off, asleep or offline, or WP Sites HQ wasn't running. It waits for the next window.", opened_at: now - 3 * 3600, ...at },
  ];
});
if (fixture === "shots" || fixture === "rep-busy") queueMicrotask(() => {
  ALERTS = [{ id: 803, kind: "looks", site_id: null, site: null, job: 1, severity: "warning", title: "MC A looks different after its updates", body: "They ran by themselves. Look at the pictures and decide.", opened_at: now - 60, resolved_at: null, hidden: false, seen: false }, ...ALERTS];
});
const BK_ALERTS = (): Alert[] =>
  [
    { id: 811, site_id: 2, site: "Corner Bakery", severity: "danger" as const, title: "Corner Bakery isn't being backed up", body: "The last 3 backups failed or aren't complete. The site didn't answer within 20 seconds. The last complete backup is 3 days old." },
    { id: 812, site_id: 6, site: "Portfolio", severity: "warning" as const, title: "Portfolio wasn't updated", body: "The backup before the update failed or isn't complete, so nothing was changed. The disk is full." },
    { id: 813, site_id: null, site: null, severity: "danger" as const, title: "The backup folder isn't there", body: "3 sites wait for it. Connect its disk, or choose another folder under Backups. Nothing was deleted." },
    { id: 814, site_id: null, site: null, severity: "warning" as const, title: "Backups are catching up", body: "This computer was off, asleep or offline, or WP Sites HQ wasn't running. 3 sites wait for a backup, and they are made now, one after another." },
  ].map((a, i) => ({ ...a, kind: "backup", opened_at: now - 1800 * (i + 1), resolved_at: null, hidden: false, seen: false }));
let ALERTS: Alert[] = fixture === "bk-alerts" ? BK_ALERTS() : none || ["first", "alerts-none"].includes(fixture) ? [] : alertsOf().map((a, i) => (fixture === "alerts-hidden" ? { ...a, seen: true, hidden: i > 3 } : a));
let PAST_ALERTS: Alert[] = !ALERTS.length
  ? []
  : [
      { id: 901, kind: "down", site_id: 6, site: "Portfolio", severity: "danger", title: "Portfolio is back up", body: "It was down for 25 minutes.", opened_at: now - 7 * 3600, resolved_at: now - 6 * 3600, hidden: false, seen: true },
      { id: 902, kind: "vulnerability", site_id: 5, site: "Studio Blog", severity: "warning", title: "Contact Form 7 6.0.1 has a known vulnerability", body: "On Studio Blog. Fixed in 6.0.2.", opened_at: now - 9 * 86400, resolved_at: now - 4 * 86400, hidden: false, seen: true },
    ];
// Where alerts go: one of each state with ?fixture=channels, and one that stopped with ?fixture=channel-stopped.
const place = (id: number, kind: Channel["kind"], over: Partial<Channel> = {}): Channel => ({
  id, kind, name: { email: "Email", slack: "Slack", discord: "Discord", telegram: "Telegram" }[kind], kinds: ["all"], on: true, last_ok: null, error: "", next_at: null, offline: false, ...over,
  settings: { host: "", port: 0, user: "", from: "", to: [], sign: true, ends: kind === "email" || kind === "telegram" ? "" : "x4Tq", chat: "", chat_name: "", bot: "", ...(kind === "telegram" ? { chat: "-1001234567890", chat_name: "Shop team", bot: "corner_alerts_bot" } : {}), ...(kind === "email" ? { host: "smtp.example.com", port: 587, user: "joe@example.com", from: "joe@example.com", to: ["joe@example.com"] } : {}), ...over.settings },
});
const STOPPED = place(2, "slack", { on: false, last_ok: now - 86400, error: "Slack doesn't know this address. Make a new one." });
let CHANNELS: Channel[] =
  fixture === "channels"
    ? [
        place(1, "email", { last_ok: now - 2 * 3600 - 60 }),
        STOPPED,
        place(3, "discord", { name: "Discord, night shift", error: "Discord didn't answer.", next_at: now + 1800 }),
        place(4, "slack", { name: "Shop team", kinds: ["down"] }),
        place(5, "email", { offline: true, settings: { ...place(5, "email").settings, to: ["ann.longname-in-the-support-team@bakery.example.com", "bob@example.com", "cleo@example.com"] } }),
        place(6, "email", { last_ok: now - 90, error: "The mail server refused the address joe@exmaple.com. The others got it." }),
        place(7, "discord", { on: false }),
      ]
    : fixture === "telegram"
      ? [
          place(1, "telegram", { last_ok: now - 2 * 3600 - 60 }),
          place(2, "telegram", { name: "On call", on: false, error: "The bot can't write in this chat: it was blocked, removed or never started there. Start or add it again.", settings: { ...place(2, "telegram").settings, chat: "77", chat_name: "Ann Baker" } }),
          place(3, "telegram", { offline: true, settings: { ...place(3, "telegram").settings, chat: "@bakery_news", chat_name: "" } }),
          place(4, "telegram", { error: "Telegram asks to wait: too many messages.", next_at: now + 1800, settings: { ...place(4, "telegram").settings, chat_name: "Corner Bakery, all shops and the night shift" } }),
        ]
    : fixture === "channel-stopped"
      ? [STOPPED]
      : [];
if (fixture === "channel-stopped")
  queueMicrotask(() => {
    ALERTS = [{ id: 901, kind: "channel", site_id: null, site: null, severity: "warning", title: "Alerts to Slack have stopped", body: STOPPED.error, opened_at: now - 600, hidden: false, seen: false, resolved_at: null }, ...ALERTS];
  });
let tgToken = "";
let autostart = fixture === "autostart";

if (fixture.startsWith("ob-")) {
  inventory = later ? [first.inventory] : [];
  MONITORS = later ? [monitor(1, first.monitor)] : [];
  SECURITY = later && first.security ? [first.security] : [];
}
const addFirst = (basic = false) => {
  sites = [{ ...first.site, ...(basic ? { mode: "basic" as const, username: "rosa" } : {}) }];
  setTimeout(changed);
  return sites[0];
};
let refuse = () => {};
const folderAsked = fixture.startsWith("ob-folder");

const listeners: Array<() => void> = [];
const progress: Array<(e: { payload: unknown }) => void> = [];
const changed = () => listeners.forEach((f) => f());

// Backups (crates/core/src/backup), its words as the core says them. ?fixture=bk-none (no backups yet), bk-running,
// bk-offline, bk-gone (the disk is away), bk-key (the recovery key isn't saved), bk-slow, bk-blind, bk-error, bk-loading,
// bk-moving, bk-move-failed, bk-ask (a schedule or lower numbers would delete some), bk-alerts, bk-job-first and bk-job-none (a job that
// backs up first, and one whose backup failed), bk-other (another computer's folder, its key opens a part), bk-other-all, bk-other-mine, bk-other-none,
// bk-lists (a site with lists of its own, names of every kind, and a backup by them), bk-nothing (the lists leave nothing out), bk-goes-on (a look
// at a site with an unfinished backup), bk-hint (.zip files its first backup left out, not said yet), bk-old-look (too old to answer for other lists).
const LEFT: BackupNote[] = [
  { level: "miss", title: "Folders outside WordPress", why: "Only a setting or a plugin names them, so the site doesn't hand them out. If they hold uploads, copy them yourself.", names: ["/srv/shared/invoices"], more: 0 },
  { level: "info", title: "Caches", why: "The site makes them again by itself.", names: ["wp-content/cache"], more: 0 },
  { level: "info", title: "Sign-ins of connected apps", why: "Left out on purpose, so a backup can't be used to sign in.", names: ["wp_wpshq_tokens", "wp_wpshq_clients"], more: 0 },
];
const backup = (over: Partial<Backup>): Backup => ({
  id: 1, site_id: 1, site_name: "MC A", site_url: "https://mc-a.local", folder: "mc-a-1", why: "you", state: "complete", files: 14210, tables: 42, rows: 318_204,
  bytes: 1_842_000_000, new_bytes: 21_400_000, started_at: now - 7200, ended_at: now - 6990, checked_at: now - 6990, damaged: false, keep: false, odd_clock: false, notes: LEFT.slice(1), message: "", leave_out: { types: [".zip"], folders: [] }, ...over,
});
const BK = fixture.startsWith("bk-") ? fixture.slice(3) : "";
let BACKUPS: Backup[] =
  none || fixture.startsWith("ob-") || ["none", "slow", "blind", "looking", "nothing", "goes-on", "old-look"].includes(BK)
    ? []
    : [
        backup({ id: 9, why: "schedule", checked_at: now - 86400 * 12 }),
        backup({ id: 8, site_id: 6, site_name: "Portfolio", site_url: "https://mc-a.local", folder: "portfolio-6", files: 5120, tables: 18, rows: 9120, bytes: 412_000_000, started_at: now - 9000, ended_at: now - 8940, checked_at: now - 8940, notes: LEFT }),
        backup({ id: 7, site_id: 2, site_name: "Corner Bakery", site_url: "https://corner-bakery-and-cafe-downtown.local", folder: "corner-bakery-2", state: "failed", files: 0, tables: 0, rows: 0, bytes: 0, new_bytes: 0, started_at: now - 12000, ended_at: now - 11900, checked_at: null, notes: [], message: "The site didn't answer within 20 seconds." }),
        backup({ id: 6, why: "update", keep: true, started_at: now - 86400 * 2, ended_at: now - 86400 * 2 + 1260, checked_at: now - 86400, bytes: 1_838_000_000, new_bytes: 64_000_000 }),
        backup({ id: 5, site_id: 2, site_name: "Corner Bakery", site_url: "https://corner-bakery-and-cafe-downtown.local", folder: "corner-bakery-2", files: 8011, tables: 31, rows: 77_410, bytes: 960_000_000, started_at: now - 86400 * 3, ended_at: now - 86400 * 3 + 600, checked_at: null }),
        backup({ id: 4, state: "incomplete", started_at: now - 86400 * 9, ended_at: now - 86400 * 9 + 2400, checked_at: now - 86400 * 9 + 2400, bytes: 1_600_000_000, new_bytes: 1_600_000_000, notes: [{ level: "bad", title: "Tables the database couldn't read", why: "They may be damaged. The host can repair them.", names: ["wp_wc_order_stats"], more: 0 }, ...LEFT.slice(1)] }),
        backup({ id: 3, site_id: null, site_name: "Old Shop", site_url: "https://old-shop.local", folder: "old-shop-9", files: 2200, tables: 14, rows: 1204, bytes: 220_000_000, new_bytes: 220_000_000, started_at: now - 86400 * 40, ended_at: now - 86400 * 40 + 300, checked_at: now - 86400 * 40 + 300, damaged: true }),
      ];
const busyOf = (over: Partial<BackupBusy>): BackupBusy => ({ id: 20, site_id: 1, doing: "files", done: 773_000_000, total: 1_842_000_000, message: "", stopping: false, left: 2400, scheduled: false, ...over });
let BUSY: BackupBusy[] = BK === "saving" ? [busyOf({ doing: "save", left: 200 })] : BK === "running" ? [busyOf({}), busyOf({ id: 8, site_id: 6, doing: "check", left: null, done: 60, total: 100 })] : BK === "offline" ? [busyOf({ left: null, message: "This computer is offline. Backups go on when it's back." })] : BK === "moving" ? [busyOf({ id: 0, site_id: null, left: null, doing: "move", done: 1.1e9, total: 2.4e9 })] : [];
if (BUSY[0]?.id === 20) BACKUPS = [backup({ id: 20, state: "running", files: 0, tables: 0, rows: 0, bytes: 0, new_bytes: 0, started_at: now - 240, ended_at: null, checked_at: null, notes: [] }), ...BACKUPS];
if (BK === "ask") BACKUPS = BACKUPS.filter((b) => b.site_id !== 6);
let KEY_SAVED: number | null = BACKUPS.length && BK !== "key" ? now - 86400 * 9 : null;
let BACKUP_FOLDER = BK === "gone" ? "/run/media/anna/Backup disk/WP Sites HQ backups" : "/home/anna/Documents/WP Sites HQ backups";
const GiB = 1024 ** 3;
/** The next time it is this hour, so many days on. */
const atHour = (hour: number, days = 0) => {
  const d = new Date(now * 1000);
  d.setHours(hour, 0, 0, 0);
  return d.getTime() / 1000 + (days + (d.getTime() / 1000 > now ? 0 : 1)) * 86400;
};
let BK_PLANS: Backups["plans"] = BACKUPS.length && BK !== "ask" ? [{ site_id: 1, every: "day", hour: 2, weekday: 1, next: atHour(2) }, { site_id: 6, every: "week", hour: 3, weekday: 7, next: atHour(3, (13 - new Date(now * 1000).getDay()) % 7) }] : [];
/** Names a site may give: long, from right to left, not UTF-8, with markup in them. */
const ODD = ["wp-content/uploads/client-files/2019/finished-projects-that-nobody-has-opened-since-the-move-to-the-new-office/print/high-resolution", "wp-content/uploads/صور-قديمة", `b64:${btoa("wp-content/uploads/caf\xe9")}`, "wp-content/uploads/<b>old</b> & \"new\""];
let LISTS: LeaveOut = { types: BK === "nothing" ? [] : [".zip"], folders: [] };
let OWN: Backups["leave_out_of"] = BK === "lists" ? { 1: { types: [".mp4", ".tar.gz", ".zip"], folders: [...ODD, "wp-content/plugins/shop-exports", "wp-content/uploads"] } } : {};
let HINTS: Backups["zip_hints"] = BK === "hint" ? { 1: { files: 14, bytes: 1_288_490_189 } } : {};
const byLists = (all: string, names: string[]): BackupNote => ({ level: "miss", title: `Left out by your lists: ${all}`, why: "They can't come back from this backup. A restore leaves those that are on the site then where they are.", names, more: 0 });
if (BK === "hint") BACKUPS = [backup({ id: 9, notes: [byLists("14 files, 1.2 GB", [".zip: 14 files, 1.2 GB"]), ...LEFT.slice(1)] }), ...BACKUPS.filter((b) => b.site_id !== 1)];
if (BK === "lists")
  BACKUPS = [
    backup({ id: 10, state: "stopped", files: 0, tables: 0, rows: 0, bytes: 0, started_at: now - 3000, ended_at: now - 2900, checked_at: null, notes: [] }),
    ...BACKUPS.map((b) => (b.id === 9 ? { ...b, leave_out: OWN[1], notes: [byLists("312 files, 1.2 GB", [".zip: 14 files, 1.1 GB", "wp-content/uploads/صور-قديمة: 210 files, 64 MB", "wp-content/uploads/caf\ufffd: 80 files, 31 MB", `${ODD[0]}: 8 files, 12 MB`]), ...LEFT.slice(1)] } : b)),
  ];
/** As the core keeps a list, or its sentence on why not. */
const cleaned = (l: LeaveOut): LeaveOut => {
  const types = l.types.map((t) => `.${t.trim().toLowerCase().replace(/^\*?\.?/, "")}`);
  const folders = l.folders.map((f) => f.trim().replace(/\\/g, "/").replace(/^\/+|\/+$/g, ""));
  for (const t of types) {
    if (/^\.(php|css|js)$/.test(t)) throw `A site can't run without its ${t} files, so backups always have them.`;
    if (/[\s/*?]/.test(t) || t === ".") throw `${t.slice(1)} isn't the end of a file name. Type one like .zip or .mp4.`;
  }
  for (const f of folders) {
    if (f === "wp-content/plugins") throw "A site can't run without its plugins, so backups always have that folder. You can choose the folder of one plugin.";
    if (/^wp-(admin|includes)/.test(f)) throw `${f.split("/")[0]} is WordPress itself, so backups always have it.`;
  }
  return { types: [...new Set(types)].sort(), folders: [...new Set(folders)].sort() };
};
/** What the last look listed: a folder, how it ends, files and bytes. */
const LISTED: [string, string, number, number][] = [
  ["wp-content/uploads/old-videos", ".mp4", 42, 940_000_000],
  ["wp-content/uploads/2025", ".jpg", 5210, 412_000_000],
  ["wp-content/uploads/2024", ".jpg", 3904, 301_000_000],
  ["wp-content/plugins/shop-exports", ".csv", 380, 96_000_000],
  [ODD[1], ".jpg", 210, 44_000_000],
  [ODD[0], ".tif", 18, 21_000_000],
  ["wp-content/themes/bakery", ".php", 640, 9_000_000],
  ["wp-includes", ".php", 3806, 19_000_000],
  ["wp-content/uploads/shop", ".zip", 306, 1_212_000_000],
  ["wp-content/plugins/shop-exports", ".zip", 6, 76_000_000],
];
const lookNow = (id: number): BackupLook => {
  const lists = BK === "goes-on" ? { types: [".zip"], folders: [] } : (OWN[id] ?? LISTS);
  const of = ([at, end]: (typeof LISTED)[0]) => lists.folders.find((f) => at === f || at.startsWith(`${f}/`)) ?? lists.types.find((t) => t === end);
  const sum = (all: typeof LISTED) => ({ files: all.reduce((n, x) => n + x[2], 0), bytes: all.reduce((n, x) => n + x[3], 0) });
  const listed = BK === "nothing" ? LISTED.filter((x) => x[1] !== ".zip") : LISTED;
  const [out, have] = [listed.filter(of), listed.filter((x) => !of(x))];
  const by = [...new Set(out.map((x) => of(x)!))].map((entry) => ({ entry, name: entry, ...sum(out.filter((x) => of(x) === entry)) }));
  const folders = ["wp-content/uploads", ...new Set(listed.map((x) => x[0]).filter((f) => f !== "wp-includes"))];
  const biggest = folders.map((entry) => ({ entry, name: entry, ...sum(have.filter((x) => x[0] === entry || x[0].startsWith(`${entry}/`))) }));
  const zips = sum(listed.filter((x) => x[1] === ".zip" && x[0].startsWith("wp-content/uploads") && !lists.folders.some((f) => x[0] === f || x[0].startsWith(`${f}/`))));
  const big = BK === "slow";
  return {
    ...sum(have), ...(big ? { files: 214_000, bytes: 31 * GiB } : {}), tables: big ? 88 : 42, least: big ? 12 * 3600 : 1100, most: big ? 40 * 3600 : 2900, slow: big, big, left_out: LEFT, free: 212 * GiB,
    leave_out: lists, left: { ...sum(out), by: by.sort((a, b) => b.bytes - a.bytes) }, goes_on: BK === "goes-on", biggest: biggest.filter((b) => b.bytes > 0).sort((a, b) => b.bytes - a.bytes), zips: zips.files, zip_bytes: zips.bytes,
  };
};
const LEFT_NAMES = Array.from({ length: 312 }, (_, i) => ({ path: i < 4 ? [`${ODD[0]}/poster-final-final-2.zip`, `${ODD[1]}/صورة.zip`, "wp-content/uploads/caf\ufffd/menu.zip", `${ODD[3]}.zip`][i] : `wp-content/uploads/shop/pattern-${i}.zip`, bytes: 9_400_000 - i * 21_000 }));
let BK_KEEP: BackupKeep = { days: 7, weeks: 4, months: 3, updates: 7 };
let BK_FIRST: BackupFirst = "day";
const elsewhere = (name: string, opens: boolean, n = 0): OpenedBackups["sites"][0] => ({
  name, url: `https://${name.toLowerCase().replace(/ /g, "-")}.example.com`, opens,
  backups: Array.from({ length: n }, (_, i) => ({ started_at: now - 86400 * (i * 3 + 2), complete: true, bytes: 1_300_000_000 - i * 9e6 })),
});
const openedFolder = (key?: string): OpenedBackups => {
  const open = !!key || BK === "other-mine";
  return {
    folder: BK === "other-mine" ? BACKUP_FOLDER : "/run/media/anna/Old laptop/WP Sites HQ backups", unreadable: open && BK === "other" ? 2 : 0, mine: BK === "other-mine",
    sites: [elsewhere("Harbour Cafe", open, open ? 9 : 0), elsewhere("Riverside Dental Practice and Orthodontics", open, open ? 4 : 0), ...(BK === "other" ? [elsewhere("Old Shop", false)] : [])],
  };
};
const backupsNow = (): Backups => ({
  plans: BK_PLANS, keep: BK_KEEP, first: BK_FIRST, leave_out: LISTS, leave_out_of: OWN, zip_hints: HINTS, message: BK === "move-failed" ? "The new folder has no room left. Everything is still in the old one." : "",
  folder: BACKUP_FOLDER, ready: BK !== "gone", can_choose: !BACKUPS.length, free: BK === "gone" ? null : 212 * GiB, has_key: BACKUPS.length > 0, key_saved_at: KEY_SAVED,
  backups: BACKUPS, busy: BUSY, looks: BK === "looking" ? { 1: 10_151 } : {}, used: BK === "gone" ? {} : Object.fromEntries([...new Set(BACKUPS.map((b) => b.folder))].map((f) => [f, f.startsWith("mc-a") ? 1.4 * GiB : 0.3 * GiB])),
});
// A restore (crates/core/src/backup/restore.rs), its words as the core says them. ?fixture=rs-<state>: one of Corner Bakery that is
// there already, but rs-refused (the site can't), rs-ties (only its files), rs-blind (it couldn't count), rs-nothing (nothing new) and rs-failed (one that is begun).
// rs-hand-<state>: a site that can't be asked. The first ones are what its dialog begins with, the others one that waits for a person.
const RS = fixture === "rep-busy" ? "ready" : fixture.startsWith("rs-") ? fixture.slice(3) : "";
if (RS === "hand-removed") BACKUPS = BACKUPS.map((b) => (b.site_id == null ? { ...b, damaged: false } : b));
const restoreOf = (over: Partial<Restore>): Restore => ({
  id: 3, backup_id: 5, backup_at: now - 86400 * 3, site_id: 2, site_name: "Corner Bakery", site_url: "https://corner-bakery-and-cafe-downtown.local", what: "everything",
  step: "send", state: "running", until: now + 86400 - 600, started_at: now - 900, switched_at: null, ended_at: null, well: true, reach: true, message: "", waits: "", hand: null, cache: "cleared", left_out: null, open_folders: [], signed_out: false, busy: null, ...over,
});
const HAND_FILE = "wpshq-restore-7be01f94c2ad5063e81b9fd4427ac650.php";
const HAND: NonNullable<Restore["hand"]> = { base: "https://corner-bakery-and-cafe-downtown.local", config_up: false, file: HAND_FILE, path: `/home/you/Downloads/${HAND_FILE}`, database: null };
const TYPED = { which: "typed", name: "bakery_shop_new", host: "db-cluster-07.eu-west.hosting-provider.example:3307", user: "bakery_admin", config: "changed", agreed: true } as const;
const waits = (what: Restore["waits"], over: Partial<Restore> = {}): Partial<Restore> => ({ step: "begin", state: "waiting", waits: what, hand: HAND, signed_out: true, ...over });
const at = (doing: Restore["step"], done = 0, total = 0, message = ""): Partial<Restore> => ({ step: doing, state: "running", busy: { doing, done, total, message, stopping: false } });
/** rs-left: some of what the lists left out isn't on the site any more. rs-left-all: all of it is there. rs-left-unknown: nobody knows yet. */
const LEFT_OUT = { files: 312, bytes: 1_288_490_189, gone: null, gone_bytes: null };
const GONE: Record<string, Partial<LeftOut>> = { left: { gone: 14, gone_bytes: 129_689_000 }, "left-all": { gone: 0, gone_bytes: 0 }, "left-unknown": {}, "hand-down-left": {} };
const RS_STATES: Record<string, Partial<Restore>> = {
  look: at("look"),
  compare: at("compare", 700, 1600),
  send: at("send", 42e6, 1e8),
  waits: at("send", 42e6, 1e8, "The site didn't answer. Trying again in 20 seconds."),
  load: at("load", 71e6, 1e8),
  switch: { ...at("switch", 120, 640) },
  check: { ...at("check"), switched_at: now - 5 },
  ready: { step: "check", state: "ready", switched_at: now - 600 },
  counting: { step: "check", state: "ready", switched_at: now - 600 },
  counted: { step: "check", state: "ready", switched_at: now - 600 },
  "ready-left": { step: "check", state: "ready", switched_at: now - 600, left_out: { files: 312, bytes: 1_288_490_189, gone: 14, gone_bytes: 129_689_000 } },
  "ready-open": { step: "check", state: "ready", switched_at: now - 600, left_out: { files: 312, bytes: 1_288_490_189, gone: 0, gone_bytes: 0 }, open_folders: ["wp-content/uploads/woocommerce_uploads", ODD[1]] },
  "ready-open-one": { step: "check", state: "ready", switched_at: now - 600, open_folders: [ODD[0]] },
  "ready-open-many": { step: "check", state: "ready", switched_at: now - 600, open_folders: ["wp-content/uploads/woocommerce_uploads", ODD[1], ODD[0], ODD[3], "wp-content/uploads/form-files", "wp-content/uploads/invoices", "wp-content/uploads/exports"] },
  "ready-files": { step: "check", state: "ready", what: "files", switched_at: now - 600 },
  unreached: { step: "check", state: "ready", switched_at: now - 600, well: false, reach: false, message: "Undo can't be reached: the file on the site through which it works doesn't answer. A restored .htaccess or .user.ini, or a security plugin, may block it. Rename that file on the server, for example over FTP, then choose Check again." },
  "keep-stopped": { step: "keep", state: "stopped", switched_at: now - 90000, message: "The site didn't answer for ten minutes. The site hasn't confirmed that the restore is kept, so it stays open here. What was there before the restore may still be on the site and take room." },
  warned: { step: "check", state: "ready", switched_at: now - 600, well: false, message: "The home page doesn't load as it should: The home page answered 500. Undo the restore if that isn't how it was." },
  uncached: { step: "check", state: "ready", switched_at: now - 600, cache: "failed" },
  "uncached-warned": { step: "check", state: "ready", switched_at: now - 600, cache: "failed", well: false, message: "The home page doesn't load as it should: The home page answered 500. Undo the restore if that isn't how it was." },
  stopped: { step: "send", state: "stopped", message: "The site didn't answer for ten minutes." },
  halfway: { step: "switch", state: "stopped", message: "WP Sites HQ was closed." },
  undo: { ...at("undo", 80, 640), switched_at: now - 600 },
  "hand-new": waits("upload", { hand: { ...HAND, file: "", path: "" } }),
  "hand-saved": waits("upload"),
  "hand-up": waits("upload", { hand: { ...HAND, base: `${HAND.base}/shop/wordpress`, config_up: true } }),
  "hand-missing": waits("upload", { message: `The file isn't at ${HAND.base}/${HAND_FILE} yet. It may be in another folder or have another name, or its upload isn't done.` }),
  "hand-outside": waits("upload", { message: "The backup has files for the folder /home/bakery/domains/corner-bakery.local/private_html/app, and that belongs to another WordPress now. Nothing was changed. If you know that folder, move the other WordPress away. Otherwise restore by hand: the guide says how." }),
  "hand-gone": waits("upload", { step: "load", message: "The restore file isn't on the site any more. Save it again and upload it: the restore goes on where it was." }),
  "hand-asking": { ...waits("upload", at("begin")), state: "running" },
  "hand-confirm": waits("confirm", { step: "look" }),
  "hand-empty": waits("confirm", { step: "look" }),
  "hand-left": waits("confirm", { step: "look" }),
  "hand-both": waits("confirm", { step: "look" }),
  "hand-none": waits("confirm", { step: "look" }),
  "hand-typed": waits("confirm", { step: "look" }),
  "hand-elsewhere": waits("confirm", { step: "look" }),
  "hand-ties": waits("confirm", { step: "look" }),
  "hand-again": waits("confirm", { step: "look", message: "The site names another database, or its wp-config.php changed, since you looked. Nothing was changed. Have a look at it again." }),
  "hand-login": waits("login", { step: "load", hand: { ...HAND, database: TYPED }, message: "WP Sites HQ doesn't save the password of the database. Type it again." }),
  "hand-login-wrong": waits("login", { step: "undo", switched_at: now - 600, hand: { ...HAND, database: TYPED }, message: "The database doesn't open with this password. Type it again." }),
  "hand-login-discard": waits("login", { step: "discard", hand: { ...HAND, database: TYPED }, message: "WP Sites HQ doesn't save the password of the database. Type it again." }),
  "hand-ready": { step: "check", state: "ready", switched_at: now - 600, hand: { ...HAND, path: "" }, signed_out: true },
  "undo-stopped": { step: "undo", state: "stopped", switched_at: now - 600, message: "WP Sites HQ was closed." },
};
let RESTORES: Restore[] = RS_STATES[RS] ? [restoreOf(RS_STATES[RS])] : [];
const DB = { site: { name: "bakery_wp1", host: "localhost", user: "bakery_wp1", opens: true, tables: 31, why: "" }, other: { name: "tmp_x81", host: "203.0.113.40", user: "root", opens: true, tables: 0, why: "" } };
/** What the file of rs-hand-<state> found. */
const handLook = (which: string | null, typed: { name: string; host: string; user: string } | null): HandLook => {
  const none = { ...DB.site, opens: false, tables: 0, why: "There is no database bakery_wp1 on this server." };
  const look: HandLook = {
    site: DB.site, backup: DB.site, typed: null, database: { which: "site", name: DB.site.name, host: DB.site.host, user: DB.site.user, config: "keep", agreed: false }, error: "", tables: 31,
    gained: { posts: 1, media: 2, changed: 4, comments: 12, orders: 3, users: 2, admins: ["lena"] }, admins: ["old-agency"], outside: [], others: [], files_only: "", left_out: null,
  };
  const empty = { tables: 0, gained: null, admins: ["maria", "old-agency"] };
  if (typed) return { ...look, ...empty, site: none, backup: none, typed: { ...typed, opens: true, tables: 0, why: "" }, database: { ...typed, which: "typed", config: "changed", agreed: false } };
  switch (RS) {
    case "hand-left":
      return { ...look, ...empty, site: null, database: { ...look.database!, which: "backup", config: "backup" }, left_out: { ...LEFT_OUT, gone: 312, gone_bytes: LEFT_OUT.bytes } };
    case "hand-empty":
      return { ...look, ...empty, site: null, database: { ...look.database!, which: "backup", config: "backup" }, outside: ["/home/bakery/domains/corner-bakery.local/private_html/app"], others: ["new_commentmeta", "new_comments", "new_links", "new_options", "new_postmeta", "new_posts", "new_users"] };
    case "hand-both": {
      const l = { ...look, site: DB.other };
      return which === "backup" ? { ...l, database: { ...look.database!, which: "backup", config: "backup" } } : which === "site" ? { ...l, ...empty, database: { ...DB.other, which: "site", config: "keep", agreed: false } } : { ...l, ...empty, database: null };
    }
    case "hand-none":
      return { ...look, ...empty, site: null, backup: none, database: null };
    case "hand-typed":
      return { ...look, ...empty, site: null, backup: none, typed: { ...TYPED, opens: true, tables: 0, why: "" }, database: { ...TYPED, agreed: false } };
    case "hand-elsewhere":
      return { ...look, site: null, database: { ...look.database!, which: "backup", config: "elsewhere" } };
    case "hand-ties":
      return { ...look, files_only: "Tables of another program point into this site's: crm_customers, crm_orders. A restore of the database would break that, so only the files can be restored." };
    default:
      return look;
  }
};
const restoreTo = (id: number, over: Partial<Restore>) => {
  RESTORES = RESTORES.map((r) => (r.id === id ? { ...r, busy: null, message: "", ...over } : r));
  changed();
};
const edit = (id: number, over: Partial<Site>) => {
  sites = sites.map((s) => (s.id === id ? { ...s, ...over } : s));
  changed();
  return sites.find((s) => s.id === id);
};

// The connection check (crates/core/src/check.rs), its words as the core says them. ?fixture=check-<which>.
const checkers: Array<(e: { payload: unknown }) => void> = [];
type Row = [string, string, CheckStep["level"], string, Partial<CheckFix>?];
const act = (does: CheckFix["acts"][number]["do"], label: string, value: string | null = null) => ({ do: does, label, value });
const COMPUTER: Row[] = [
  ["data", "Data folder", "ok", "~/.local/share/com.goodmonks.wpsiteshq"],
  ["database", "Database", "ok", "It opens (version 21)."],
  ["keychain", "Keychain", "ok", "It keeps a secret and gives it back."],
  ["internet", "Internet", "ok", "This computer is online."],
  ["certificates", "Certificates", "ok", "This computer's own list is used."],
];
const SITE: Row[] = [
  ["address", "Address", "ok", "example.com"],
  ["name", "Name", "ok", "The name leads to a server."],
  ["secure", "Secure connection", "ok", "The certificate is valid."],
  ["home", "Home page", "ok", "Answered in 0.8 seconds."],
  ["folder", "Folder password", "ok", "The host doesn't ask for one."],
  ["redirect", "Address change", "ok", "Visitors stay on this address."],
  ["wordpress", "WordPress", "ok", "It is a WordPress site."],
  ["version", "Version", "ok", "Version 7.1.3."],
  ["rest", "REST API", "ok", "It answers."],
  ["plugin", "Plugin", "ok", "WP Sites HQ plugin."],
  ["switch", "Connection on", "ok", "The plugin takes connections."],
  ["page", "Sign-in page", "ok", "The site's sign-in page answers."],
  ["posting", "Posting", "ok", "The site takes messages, and asks for a sign-in."],
];
const KNOWN: Row[] = [
  ["header", "Sign-in header", "note", "The host removes the sign-in header.", { title: "The app copes with this by itself", why: "It also sends the sign-in in a header of its own. Nothing to do." }],
  SITE[12],
  ["sign_in", "Your sign-in", "ok", "The site accepts it."],
  ["tools", "Tools", "ok", "184 tools, updates included."],
];
const FIREWALL: Partial<CheckFix> = {
  title: "A firewall is turning the app away",
  why: "The site refuses requests from this app. A security plugin on the site or the host's own firewall does this.",
  steps: [
    "Look at the site's security plugin. For example BBQ Firewall, Wordfence or All In One WP Security. Allow WP Sites HQ there, or turn the firewall off while you add the site.",
    "No security plugin? Send this message to your host.",
  ],
  message: 'Please allow requests to example.com/wp-json/ from the app "WP Sites HQ". Your firewall answers them with 403 (forbidden).',
};
const NO_PLUGIN: Partial<CheckFix> = {
  title: "Put the free plugin on the site",
  why: "The app works through a small plugin. With it, you can update, undo a plugin or theme update and sign in with one click. Classic Monks does the same job.",
  steps: [
    "Download the plugin. It is a zip file: leave it zipped.",
    "Add it to the site. Under Plugins, Add Plugin, press Upload Plugin and choose the file.",
    "Press Install Now, then Activate.",
    "Already there? If you use a caching plugin, empty its cache, then check again.",
  ],
  acts: [act("download_plugin", "Download the plugin"), act("basic", "Use Basic mode instead")],
};
const MOVED: Partial<CheckFix> = { title: "Use the address the site uses", why: "The app must talk to the address WordPress itself uses.", acts: [act("use_address", "Use that address", "https://www.example.com")] };
const FOLDER: Partial<CheckFix> = {
  title: "This site is behind a folder password",
  why: "The hosting asks for it before WordPress loads, often on a test site. It is not your WordPress password. Whoever set up the hosting has it.",
  acts: [act("folder", "Enter the folder password")],
};
const CHECK_STOPS: Record<string, Row> = {
  "check-problem": ["plugin", "Plugin", "problem", "No WP Sites HQ plugin found.", NO_PLUGIN],
  "check-firewall": ["rest", "REST API", "problem", "A firewall or the host blocks the REST API (403).", FIREWALL],
  "check-moved": ["redirect", "Address change", "problem", "The site sends visitors to www.example.com.", MOVED],
  "check-folder": ["folder", "Folder password", "problem", "The host asks for a folder password.", FOLDER],
};
let check: Check | null = null;
let checkId = 0;
const tellCheck = () => checkers.forEach((f) => f({ payload: JSON.parse(JSON.stringify(check)) }));
function startCheck(args: { url?: string; siteId?: number; folder?: { username: string; password: string } }): number {
  const site = !!(args.url || args.siteId);
  const pass = args.folder?.password && args.folder.password !== "wrong";
  const at =
    CHECK_STOPS[fixture] ??
    (args.siteId || !fixture.startsWith("ob-")
      ? undefined
      : folderAsked && !pass
        ? args.folder
          ? (["folder", "Folder password", "problem", "The hosting didn't accept this username and password. Check both and try again.", FOLDER] as Row)
          : CHECK_STOPS["check-folder"]
        : fixture === "ob-firewall"
          ? CHECK_STOPS["check-firewall"]
          : fixture === "ob-moved"
            ? args.url?.includes("www.") ? undefined : CHECK_STOPS["check-moved"]
            : fixture === "ob-noplugin" || fixture === "ob-basic"
              ? CHECK_STOPS["check-problem"]
              : fixture === "ob-foldernoplugin"
                ? (["plugin", "Plugin", "problem", "No WP Sites HQ plugin found.", { ...NO_PLUGIN, why: "Basic mode can't work behind a folder password, so this site needs the plugin.", acts: NO_PLUGIN.acts!.slice(0, 1) }] as Row)
                : FIRST_STOPS[fixture.slice(3)]);
  let rows: Row[] = [...COMPUTER, ...(site ? (args.siteId ? [...SITE.slice(0, 12), ...KNOWN] : SITE) : [])];
  if (at && site) {
    const i = rows.findIndex(([id]) => id === at[0]);
    rows = rows.map((row, n) => (n < i ? row : n === i ? at : [row[0], row[1], "skipped", "Not checked."]));
  }
  if (fixture === "check-offline" || (fixture === "ob-offline" && !navigator.onLine) || fixture === "ob-offline-now") {
    const fix = { title: "This computer is offline", why: "Nothing is wrong with the address. Connect to the internet, then check again." };
    rows = rows.map((row, n) => (row[0] === "internet" ? ["internet", "Internet", "problem", "This computer is offline.", fix] : n > 4 ? [row[0], row[1], "skipped", "Not checked: this computer is offline."] : row));
  }
  const id = ++checkId;
  const steps: CheckStep[] = rows.map(([sid, title], n) => ({ id: sid, group: n < COMPUTER.length ? "computer" : "site", title, level: null, detail: "", fix: null }));
  const mine: Check = {
    id,
    state: "running",
    said: "",
    now: 0,
    host: args.siteId ? sites.find((x) => x.id === args.siteId)!.url.replace(/^https?:\/\//, "") : args.url ? args.url.replace(/^https?:\/\//, "").replace(/\/$/, "") : null,
    site_id: args.siteId ?? null,
    steps,
    found: { home_status: null, home_ms: null, wordpress: null, version: null, plugin: null, plugin_version: null, connector_version: null, folder: null, firewall: false, way: null },
  };
  check = mine;
  const next = (n: number) => {
    if (check !== mine || mine.state !== "running") return;
    if (n === rows.length) {
      const bad = mine.steps.find((s) => s.level === "problem");
      const notes = mine.steps.filter((s) => s.level === "note").length;
      Object.assign(mine, {
        state: "done",
        now: null,
        said: bad ? `Stopped at: ${bad.title}. ${bad.detail}` : notes ? `It works, with ${notes} note${notes > 1 ? "s" : ""}.` : site ? "Everything a connection needs works." : "Everything on this computer works.",
      });
      return tellCheck();
    }
    Object.assign(mine, { now: n, said: `Checking, step ${n + 1} of ${rows.length}` });
    tellCheck();
    if ((fixture === "check-running" && n === 8) || (fixture === "ob-looking" && n === 14)) return;
    setTimeout(() => {
      if (mine.state !== "running") return;
      const [step, , level, detail, fix] = rows[n];
      const found = mine.found;
      if (step === "home" && level === "ok") Object.assign(found, { home_status: 200, home_ms: 800 });
      if (step === "folder" && level !== "skipped") found.folder = level === "ok" ? (args.folder ? "accepted" : "none") : args.folder ? "wrong" : "needed";
      if (step === "wordpress" && level === "ok") found.wordpress = true;
      if (step === "version" && level === "ok") found.version = "7.1.3";
      if (step === "rest" && level === "problem") found.firewall = true;
      if (step === "plugin") Object.assign(found, level === "ok" ? { plugin: "WP Sites HQ plugin", plugin_version: "1.0.6" } : level === "problem" ? { way: "install_plugin" } : {});
      if (step === "switch" && level === "problem") found.way = "switch_on";
      if (step === "page" && level === "ok") found.way = "plugin";
      mine.steps[n] = { ...mine.steps[n], level, detail, fix: fix ? { title: "", why: "", steps: [], message: null, acts: [], ...fix } : null };
      next(n + 1);
    }, 5);
  };
  setTimeout(() => next(0), 5);
  return id;
}
const reportText = () =>
  [
    "WP Sites HQ connection check",
    "",
    `App          ${version}`,
    "System       Ubuntu 26.04 LTS, x86_64",
    "Time         2026-12-27 09:41 UTC",
    ...(check?.host ? [`Address      https://${check.host}`] : []),
    `Result       ${check?.said}`,
    ...(["computer", "site"] as const).flatMap((g) => {
      const steps = check?.steps.filter((s) => s.group === g) ?? [];
      return steps.length ? ["", g === "computer" ? "This computer" : check!.host!, ...steps.map((s) => `  ${s.level!.padEnd(8)} ${s.title.padEnd(22)} ${s.detail}`)] : [];
    }),
    "",
  ].join("\n");

const readers: Array<(e: { payload: unknown }) => void> = [];
const told = (payload: { site: number; what: string }) => readers.forEach((f) => f({ payload }));

// Reports: six pages of the design's example as the real layout draws them (crates/report/tests/facts/base.json).
const REPORT_PAGES = import.meta.glob<string>("./report/*.png", { eager: true, query: "?url", import: "default" });
const dataUrl = async (url: string) => {
  const b = await (await fetch(url)).blob();
  return new Promise<string>((ok) => {
    const f = new FileReader();
    f.onload = () => ok(String(f.result));
    f.readAsDataURL(b);
  });
};
const NOTE = "Hello Rosa,\nA calm month. The fix to the booking form on 10 November was the one that mattered, and it went in the day after we found the problem.\nMaya, Studio North";
const NORTH = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 172 32"><path fill="#12100e" d="M0 2h8v28H0zM20 2h8v28h-8z"/><path fill="#2743b8" d="M8 2h6l8 28h-6z"/><text x="38" y="23" font-family="sans-serif" font-size="19" font-weight="600" fill="#12100e">Studio North</text></svg>`;
let BRAND: ReportBranding = { name: "Studio North", contact: "hello@studio-north.test", accent: fixture === "pale" ? "#f3ecd2" : "#2743b8", white_label: false, logo: { ext: "svg", data: btoa(NORTH) } };
let report: OpenReport | null = null;
let tried = false;
const monthsAgo = (n: number) => {
  const d = new Date();
  const m = new Date(d.getFullYear(), d.getMonth() - n, 1);
  return `${m.getFullYear()}-${String(m.getMonth() + 1).padStart(2, "0")}`;
};
const pastOf = (id: number, client_id: number, ago: number, days: number, here = true): PastReport => {
  const client = CLIENTS.find((c) => c.id === client_id)?.name ?? "";
  return { id, client_id, client, month: monthsAgo(ago), sites: client_id === 1 ? 2 : 1, made_at: now - days * 86400, pdf: `/home/you/Downloads/report-${id}.pdf`, html: `/home/you/Downloads/report-${id}.html`, here, sent_at: null, sent_to: "" };
};
let PAST_REPORTS: PastReport[] = none || ["noclients", "nopast"].includes(fixture) ? [] : [pastOf(4, 2, 1, 2), pastOf(3, 1, 2, 31), pastOf(2, 2, 2, 31, false), pastOf(1, 1, 3, 62)];

// Reports made each month: every state with ?fixture=rep, one client with rep-one, 40 with rep-40, and
// rep-none (no schedule), rep-loading, rep-error, rep-no-mail (no email account), rep-gone (the file was changed).
const rep = fixture.startsWith("rep");
if (rep && fixture !== "rep-no-mail") CHANNELS = [place(1, "email", { settings: { ...place(1, "email").settings, host: "smtp.studio-north.test", port: 465, user: "maya", from: "maya@studio-north.test", to: ["maya@studio-north.test"] } })];
const REP_CLIENTS = ["Corner Bakery", "Studio North", "Lindqvist Joinery", "Harbour Dental", "Maple Street Yoga", "Old Mill Brewery", "Van der Berg & Zonen Installatietechniek Noord-Holland"];
if (fixture === "rep" || fixture === "rep-busy") CLIENTS = REP_CLIENTS.map((name, i) => ({ id: i + 1, name, email: `anna@${name.toLowerCase().replace(/[^a-z]+/g, "")}.test`, notes: "" }));
if (fixture === "rep-40") CLIENTS = Array.from({ length: 40 }, (_, i) => ({ id: i + 1, name: `${REP_CLIENTS[i % 7]} ${i + 1}`, email: `client${i + 1}@example.test`, notes: "" }));
const firstOfNext = () => {
  const d = new Date();
  return Math.floor(new Date(d.getFullYear(), d.getMonth() + 1, 1, 9).getTime() / 1000);
};
const planned = rep && !["rep-none", "rep-no-mail"].includes(fixture);
const SUBJECT = "Website report for {month}";
const MESSAGE = "Hi,\n\nHere is the website report for {month}. Reply to this email if you have questions.\n\n{business}";
let SCHEDULES: Map<number, Partial<ReportSchedule>> = new Map(
  planned ? CLIENTS.map((c) => [c.id, { saved: true, on: c.id !== 6, reviewed: c.id !== 2, send: c.id === 4, channel_id: 1, last_sent: c.id === 2 ? null : now - 31 * 86400, missed: c.id === 3 && fixture === "rep" ? [monthsAgo(2), monthsAgo(3)] : [] }]) : [],
);
const scheduleOf = (c: Client): ReportSchedule => {
  const s = SCHEDULES.get(c.id);
  const on = s?.on ?? false;
  return {
    client_id: c.id, client: c.name, email: c.email, sites: rep ? 1 + (c.id % 3) : sites.filter((x) => x.client_id === c.id).length, saved: false, day: 1, hour: 9, send: false, channel_id: null,
    mail: { to: c.email ? [c.email] : [], copy: true, subject: SUBJECT, message: MESSAGE }, reviewed: false, business: BRAND.name, missed: [], last_sent: null, ...s,
    on, next: on ? { month: monthsAgo(0), at: firstOfNext() } : null, last_month: RUNS.some((r) => r.client_id === c.id && r.month === monthsAgo(1)) ? null : monthsAgo(1),
  };
};
const runOf = (id: number, state: ReportRun["state"], over: Partial<ReportRun> = {}): ReportRun => ({
  id, client_id: id, client: CLIENTS.find((c) => c.id === id)?.name ?? "", month: monthsAgo(1), state, goes: false, report_id: state === "making" ? null : id, holes: [], message: "", next_at: null, made_at: now - 3600, sent_at: null, sent_to: "", maybe_at: null, ...over,
});
let RUNS: ReportRun[] =
  fixture === "rep" || fixture === "rep-busy" // everything that can wait for a person at once
    ? [
        runOf(1, "ready"),
        runOf(2, "ready", { holes: ["Studio North needs you to sign in again.", "Studio North wasn't checked for 3 days in November."] }),
        runOf(3, "unsure", { message: "WP Sites HQ stopped while sending. Look in your Sent folder or ask the client.", maybe_at: now - 1800 }),
        runOf(4, "failed", { message: "The mail server refused the address anna@harbourdental.test." }),
        runOf(5, "failed", { goes: true, message: "smtp.studio-north.test didn't take the message.", next_at: now + 3000 }),
        runOf(6, "making", { message: "Waits until this computer is online." }),
        runOf(7, "failed", { report_id: null, message: "The database is busy." }),
      ]
    : fixture === "rep-40"
      ? CLIENTS.map((c) => runOf(c.id, "ready", c.id % 9 === 0 ? { holes: ["The shop is down."] } : {}))
      : ["rep-one", "rep-gone"].includes(fixture)
        ? [runOf(1, "ready")]
        : fixture === "rep-again"
          ? [runOf(1, "ready", { sent_at: now - 5 * 86400, sent_to: "rosa@corner-bakery.test" })]
          : [];
// ?fixture=fleet300, continued: a year behind it, as crates/core/examples/fleet.rs makes for the core.
if (fixture === "fleet300") {
  CLIENTS = Array.from({ length: 60 }, (_, i) => ({ id: i + 1, name: `${REP_CLIENTS[i % 7]} ${i + 1}`, email: `client${i + 1}@example.test`, notes: "" }));
  sites = sites.map((s, i) => ({ ...s, client_id: (i % 60) + 1 }));
  COSTS = sites.flatMap((s, i) => [cost(i * 2 + 1, { site_id: s.id }, "cost", "Hosting", 24000, "EUR", "year", "2027-03-01"), cost(i * 2 + 2, { site_id: s.id }, "charge", "Care plan", 9900, "EUR", "month")]);
  BACKUPS = Array.from({ length: 30 }, (_, day) =>
    sites.map((s, i) => {
      const at = now - day * 86400 - i * 60;
      return backup({ id: 9000 - day * 300 - i, site_id: s.id, site_name: s.name, site_url: s.url, folder: `site-${s.id}`, why: "schedule", started_at: at, ended_at: at + 50, checked_at: at + 50 });
    }),
  ).flat();
  BK_PLANS = sites.map((s) => ({ site_id: s.id, every: "day", hour: 2, weekday: 1, next: atHour(2) }));
  PAST_REPORTS = Array.from({ length: 720 }, (_, i) => pastOf(720 - i, (i % 60) + 1, Math.floor(i / 60) + 1, Math.floor(i / 60) * 30 + 2));
  RUNS = CLIENTS.map((c) => runOf(c.id, "ready", c.id % 9 === 0 ? { holes: ["The shop is down."] } : {}));
  SCHEDULES = new Map(CLIENTS.map((c) => [c.id, { saved: true, on: true, reviewed: true, channel_id: 1, last_sent: now - 31 * 86400 }]));
  PAST_ALERTS = Array.from({ length: 100 }, (_, i) => ({ ...PAST_ALERTS[0], id: 9000 - i, title: `${sites[i].name} is back up`, site_id: sites[i].id, site: sites[i].name }));
  for (let id = 1; id <= 20; id++)
    jobs.push({
      id, title: "Update Yoast SEO on 300 sites", created_at: now - 86400 * (21 - id), finished_at: now - 86400 * (21 - id) + 900, proposed_by: "human", agent_app: null, confirmed_at: now - 86400 * (21 - id), declined_at: null, expired: false,
      items: sites.map((s, i) => ({ id: id * 1000 + i, site_id: s.id, site_name: s.name, action: { do: "update_plugin", plugin: "x/x.php" }, label: "Update Yoast SEO", from_version: "26.1", to_version: "26.2", state: i % 9 ? "done" : "failed", message: i % 9 ? "Updated. The home page works." : "The update could not be installed." })),
    });
}
if (long) BACKUPS = BACKUPS.map((b) => ({ ...b, site_name: b.site_id ? sites.find((s) => s.id === b.site_id)!.name : `${LONG.site} (old shop)`, site_url: `https://${LONG.host}`, message: b.message && LONG.error, bytes: b.bytes * 4_321 }));
const mailOf = (r: ReportRun): ReportMail => {
  const s = scheduleOf(CLIENTS.find((c) => c.id === r.client_id)!);
  const [y, m] = r.month.split("-").map(Number);
  const month = new Date(y, m - 1, 1).toLocaleString("en-GB", { month: "long", year: "numeric" });
  const put = (t: string) => t.replace("{month}", month).replace("{business}", s.business);
  return { ...s.mail, subject: put(s.mail.subject), message: put(s.mail.message) };
};
const runTo = (id: number, over: Partial<ReportRun>) => {
  RUNS = RUNS.map((r) => (r.id === id ? { ...r, ...over } : r));
  setTimeout(changed);
  return RUNS.find((r) => r.id === id)!;
};

/** The real core answers in text: every answer is new, so a page that draws all of it again shows here too. */
export async function invoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const v = await answer<T>(cmd, args);
  return fixture === "fleet300" && v && typeof v === "object" ? JSON.parse(JSON.stringify(v)) : v;
}

async function answer<T>(cmd: string, args: Record<string, unknown>): Promise<T> {
  const id = args.id as number;
  const r = (v: unknown) => v as T;
  const pro = siteTools(cmd, args, sites, fixture);
  if (pro) return (await pro) as T;
  switch (cmd) {
    case "onboarding_get":
      return r({ ...AT });
    case "onboarding_save":
      AT = { ...(args.at as typeof AT) };
      return r({ ...AT });
    case "site_list_read":
      return r(readList(args.text as string));
    case "site_list_add":
      sites = [...sites, ...(args.list as { url: string; name: string }[]).map((l, i) => site({ id: 90 + i, name: l.name, url: l.url, api_url: "", sign_in_again: true, health: "unknown", health_detail: "", wp_version: null, php_version: null, capabilities: {}, icon: null }))];
      changed();
      return r((args.list as unknown[]).length);
    case "notice_settings_open":
      return r(true);
    case "report_branding":
      return r({ name: "", contact: "", accent: "#1f4e79", white_label: false, logo: null });
    case "core_status":
      if (fixture === "error") throw "The core didn't start: another copy is still closing.";
      return r({ version, pid: 1, role: "operator", headless: false, home: "" });
    case "sites_list":
      if (fixture === "loading") return new Promise<T>(() => {});
      return r(sites);
    case "site_icon": {
      const s = sites.find((x) => x.id === id);
      return r(s?.icon ? iconFor(s) : null);
    }
    case "pictures_of":
      return r(shotsOf(args.job as number));
    case "picture":
      return r(!args.after ? SHOT : id === 10 ? SHOT_NO_MENU : id === 20 ? SHOT_EDITED : SHOT);
    case "pictures_browser":
      return r(shotsKept());
    case "pictures_delete":
      shotsGone = "person";
      changed();
      return r(shotsKept());
    case "pictures_seen":
      ALERTS = ALERTS.filter((a) => a.kind !== "looks");
      changed();
      return r(null);
    case "picture_open_page":
      return r(null);
    case "package_icons":
      return r(Object.fromEntries(Object.keys(PACKAGE_ICONS).map((k) => [k, 1])));
    case "package_icon":
      return r(PACKAGE_ICONS[`${args.kind}/${args.slug}`] ?? null);
    case "site_check":
      await new Promise((ok) => setTimeout(ok, 300));
      return r(null);
    case "site_set_group":
      return r(edit(id, { group: args.group as string | null }));
    case "site_set_folder": {
      const folder = args.folder as { username: string } | null;
      return r(edit(id, { folder_user: folder ? folder.username : null }));
    }
    case "site_set_check_pages": {
      await new Promise((ok) => setTimeout(ok, 150));
      const had = sites.find((s) => s.id === id)!.check_pages;
      const why = (p: string) =>
        had.includes(p) ? null : !/^\/[^/\s][^\s]*$/.test(p) ? "Write the part after the address, like /shop/." : /nope|checkout/.test(p) ? `${p} answered 404. It wasn't added.` : null;
      const pages = args.pages as string[];
      return r({ site: edit(id, { check_pages: pages.filter((p) => !why(p)) }), not_added: pages.filter(why).map((path) => ({ path, why: why(path) })) });
    }
    case "site_set_tags":
      return r(edit(id, { tags: args.tags as string[] }));
    case "site_add_note":
      return r(edit(id, { notes: [...sites.find((s) => s.id === id)!.notes, { id: Date.now(), body: args.body as string, added_at: now }] }));
    case "site_delete_note":
      return r(edit(id, { notes: sites.find((s) => s.id === id)!.notes.filter((n) => n.id !== args.noteId) }));
    case "site_remove":
      sites = sites.filter((s) => s.id !== id);
      changed();
      return r({ signed_out: true, message: "Removed. WP Sites HQ signed out on the site." });
    case "site_remove_with_backups":
      BACKUPS = BACKUPS.filter((b) => b.site_id !== id);
      sites = sites.filter((s) => s.id !== id);
      changed();
      return r({ signed_out: true, message: "Removed, with its backups. WP Sites HQ signed out on the site." });
    case "backups_list":
      if (BK === "loading") return new Promise<T>(() => {});
      if (BK === "error") throw "The database is busy.";
      return r(JSON.parse(JSON.stringify(backupsNow())));
    case "backups_of": {
      if (BK === "loading") return new Promise<T>(() => {});
      if (BK === "error") throw "The database is busy.";
      const all = backupsNow();
      return r({ backups: all.backups.filter((b) => b.site_id === id), used: all.used });
    }
    case "backup_look_stop":
      return r(null);
    case "backup_look":
      if (BK === "looking") return new Promise<T>(() => {});
      if (BK === "blind") throw "This site's plugin can't make backups yet. Update WP Sites HQ on the site.";
      return r(lookNow(id));
    case "backup_look_again":
      if (BK === "old-look") throw "That look at the site is too old. Look at it again.";
      return r(lookNow(id));
    case "backups_leave_out":
      LISTS = cleaned(args.lists as LeaveOut);
      changed();
      return r(LISTS);
    case "backup_leave_out": {
      const own = args.lists ? cleaned(args.lists as LeaveOut) : null;
      const { [id]: _, ...rest } = OWN;
      OWN = own ? { ...rest, [id]: own } : rest;
      changed();
      return r(own ?? LISTS);
    }
    case "backup_zips_said":
      HINTS = { ...HINTS, [id]: { files: 0, bytes: 0 } };
      changed();
      return r(null);
    case "backup_big_folders":
      return r({ started_at: BACKUPS.find((b) => b.site_id === id && (b.state === "complete" || b.state === "incomplete"))!.started_at, folders: lookNow(id).biggest });
    case "backup_left": {
      const names = args.gone ? LEFT_NAMES.slice(0, 14) : LEFT_NAMES;
      return r({ total: names.length, files: names.slice(args.from as number, (args.from as number) + 100) });
    }
    case "backup_left_save":
      return r(true);
    case "backup_start": {
      const s = sites.find((x) => x.id === id)!;
      BACKUPS = [backup({ id: 21, site_id: id, site_name: s.name, site_url: s.url, folder: `new-${id}`, state: "running", files: 0, tables: 0, rows: 0, bytes: 0, new_bytes: 0, started_at: now, ended_at: null, checked_at: null, notes: [] }), ...BACKUPS];
      BUSY = [...BUSY, busyOf({ id: 21, site_id: id, done: 210_000_000, left: null })];
      changed();
      return r(21);
    }
    case "backup_stop":
      BUSY = BUSY.filter((b) => b.id !== id);
      BACKUPS = BACKUPS.map((b) => (b.id === id && b.state === "running" ? { ...b, state: "stopped", ended_at: now } : b));
      changed();
      return r(null);
    case "backup_check":
      BUSY = [...BUSY, busyOf({ id, site_id: BACKUPS.find((b) => b.id === id)!.site_id, doing: "check", left: null, done: 1, total: 4 })];
      changed();
      return r(null);
    case "backup_delete":
      BACKUPS = BACKUPS.filter((b) => b.id !== id);
      changed();
      return r(null);
    case "restore_list":
      return r(JSON.parse(JSON.stringify(RESTORES)));
    case "restore_look": {
      if (RS === "refused") throw "This site's plugin can't restore yet. Update WP Sites HQ on the site.";
      const b = BACKUPS.find((x) => x.id === id)!;
      const gained = RS === "blind" || RS.startsWith("hand") ? null : RS === "nothing" ? { posts: 0, media: 0, changed: 0, comments: 0, orders: 0, users: 0, admins: [] } : { posts: 1, media: 2, changed: 4, comments: 12, orders: 3, users: 2, admins: ["lena"] };
      return r({ backup_id: b.id, site_name: b.site_name, at: b.started_at, files: b.files, tables: b.tables, gained, returning: RS === "blind" ? null : RS === "nothing" ? [] : ["old-agency"], left_out: GONE[RS] ? { ...LEFT_OUT, ...GONE[RS] } : null,
        files_only: RS === "ties" ? "Tables of another program point into this site's: crm_customers, crm_orders. The site's tables have triggers: stock_log on wp_postmeta. A restore of the database would break that, so only the files can be restored." : "",
        network: RS.endsWith("network") ? 14 : 0, by_hand: RS.startsWith("hand"), sign_in: RS === "hand-signin", older: RS === "hand-older", clock: RS === "hand-clock" ? 3 * 3600 + 40 : 0,
        reason: !RS.startsWith("hand") ? "" : RS === "hand-signin" ? "The site answers, but WP Sites HQ isn't signed in to it. Sign in again: then its restore needs no file."
          : b.site_id == null ? "This site isn't in WP Sites HQ any more. If it still works, add it and sign in first: then its restore needs no file." : "The home page answered with HTTP 500 from the server." });
    }
    case "restore_start": {
      const b = BACKUPS.find((x) => x.id === id)!;
      const s = sites.find((x) => x.id === b.site_id) ?? { ...sites[0], id: 99, name: b.site_name, url: b.site_url };
      const over: Partial<Restore> = RS === "failed" ? { step: "discard", state: "failed", ended_at: now, message: "The site's disk has 310 MB free. This restore needs up to 2.1 GB. Nothing was changed on the site." } : args.byHand ? RS_STATES["hand-new"] : at("look");
      RESTORES = [restoreOf({ id: 4, backup_id: b.id, backup_at: b.started_at, site_id: s.id, site_name: s.name, site_url: s.url, what: args.what as Restore["what"], ...over })];
      changed();
      return r(4);
    }
    case "restore_save_file":
      restoreTo(id, { hand: HAND });
      return r(true);
    case "restore_uploaded":
      restoreTo(id, { waits: "confirm", step: "look" });
      return r(null);
    case "restore_hand_look":
      return r(handLook(args.which as string | null, args.typed as { name: string; host: string; user: string } | null));
    case "restore_confirm":
    case "restore_password":
      restoreTo(id, { ...at("send", 42e6, 1e8), waits: "" });
      return r(null);
    case "restore_stop":
      restoreTo(id, { state: "stopped" });
      return r(null);
    case "restore_continue":
      restoreTo(id, { state: "ready", step: "check", switched_at: now, well: true, reach: true });
      return r(null);
    case "restore_undo":
      restoreTo(id, { state: "undone", step: "discard", ended_at: now });
      return r(null);
    case "restore_keep":
      restoreTo(id, { state: "kept", step: "keep", ended_at: now });
      return r(null);
    case "restore_discard":
      restoreTo(id, { state: "discarded", step: "discard", ended_at: now });
      return r(null);
    case "restore_undo_look":
      if (RS === "unreached") throw "The site doesn't answer.";
      if (RS === "counting") return new Promise<T>(() => {});
      return r({ gained: { posts: 0, media: 0, changed: 1, comments: 1, orders: 2, users: 0, admins: [] }, since: now - 600 });
    case "restore_undo_files":
      if (RS === "counted") return new Promise<T>(() => {});
      return r(["the plugin woocommerce", "files in uploads"]);
    case "restore_undo_look_stop":
      return r(null);
    case "backup_recovery_key":
      // Not a real one: the words around it are what is looked at.
      return r("DEMO-0000-1111-2222-3333-4444-5555-6666-7777-8888-9999-AAAA-BBBB");
    case "backup_key_saved":
      KEY_SAVED = now;
      changed();
      return r(null);
    case "backup_choose_folder":
      BACKUP_FOLDER = "/run/media/anna/Backup disk/WP Sites HQ backups";
      changed();
      return r(true);
    case "backups_to_go":
      return r(BK !== "ask" ? 0 : args.keep ? 23 : 4);
    case "backup_plan":
      BK_PLANS = [...BK_PLANS.filter((p) => p.site_id !== id), ...((args.plan as BackupPlan).every === "off" ? [] : [{ ...(args.plan as BackupPlan), site_id: id, next: atHour((args.plan as BackupPlan).hour) }])];
      changed();
      return r(null);
    case "backup_keep":
      BACKUPS = BACKUPS.map((b) => (b.id === id ? { ...b, keep: args.on as boolean } : b));
      changed();
      return r(null);
    case "backups_keep":
      BK_KEEP = args.keep as BackupKeep;
      changed();
      return r(null);
    case "backups_before_update":
      BK_FIRST = args.first as BackupFirst;
      changed();
      return r(null);
    case "backup_folder_open":
      if (BK === "other-none") throw "There are no backups of WP Sites HQ in this folder.";
      if ((args.key as string | undefined)?.startsWith("WRONG")) throw "This key doesn't open these backups. Compare it with what you saved.";
      return r(openedFolder(args.key as string | undefined));
    case "backup_folder_take":
      changed();
      return r(null);
    case "sign_in_cancel":
      refuse();
      return r(null);
    case "site_open":
      return r(null);
    case "inventory_list":
      return r(withHeld(inventory));
    case "inventory_refresh":
      if (fixture === "ob-read") return new Promise<T>(() => {});
      await new Promise((ok) => setTimeout(ok, 300));
      if (fixture.startsWith("ob-") && !inventory.length) inventory = [first.inventory];
      inventory = inventory.map((i) => ({ ...i, fetched_at: Math.floor(Date.now() / 1000) }));
      changed();
      return r(null);
    case "plugin_versions":
      return r({ installed: "10.2.0", versions: ["10.3.0", "10.2.0", "10.1.0", "10.0.4"].map((version) => ({ version })) });
    case "plugin_search": {
      const q = String(args.query ?? "").toLowerCase();
      return r(
        [
          { slug: "wordpress-seo", name: "Yoast SEO – Advanced SEO with real-time guidance", version: "26.2", active_installs: 10000000, summary: "Improve your SEO with real-time feedback and schema." },
          { slug: "seo-by-rank-math", name: "Rank Math SEO", version: "1.0.250", active_installs: 3000000, summary: "SEO made easy for everyone." },
        ].filter((f) => `${f.slug} ${f.name} ${f.summary}`.toLowerCase().includes(q)),
      );
    }
    case "content_types":
      return r(TYPES);
    case "content_list": {
      const q = args.query as { post_type: string; status?: string; search?: string };
      const rows = POSTS.filter((p) => p.post_type === q.post_type && (q.status ? p.status === q.status : p.status !== "trash") && (!q.search || p.title.toLowerCase().includes(q.search.toLowerCase())));
      return r({ posts: rows.map(summary), total: rows.length, page: 1, pages: 1 });
    }
    case "content_get":
      return r(POSTS.find((p) => p.id === args.postId));
    case "content_terms":
      return r(TERMS[args.taxonomy as string] ?? []);
    case "content_create":
    case "content_edit":
      await new Promise((ok) => setTimeout(ok, 300));
      return r(POSTS.find((p) => p.id === args.postId) ?? post(99, args.postType as string, "New entry", "draft"));
    case "content_trash":
      return r(null);
    case "content_acf": {
      if (args.postId !== 26) return r({ post_id: args.postId, groups: [], refs: {} });
      const pic = (id: number) => MEDIA.find((m) => m.id === id)!;
      const ref = (id: number) => ({ title: pic(id).title, url: pic(id).url, thumbnail: pic(id).url, mime_type: pic(id).mime });
      return r({
        post_id: 26,
        groups: [{ key: "group_monks_test_fields", title: "Monks test fields", fields: ACF }],
        refs: { media: { 31: ref(31), 32: ref(32) }, posts: { 21: { title: "Autumn opening hours", type: "post" }, 11: { title: "Our menu", type: "page" } }, terms: { 1: { name: "Uncategorized" } }, users: { 1: { name: "Joy Chetry" } } },
      });
    }
    case "content_acf_save": {
      await new Promise((ok) => setTimeout(ok, 300));
      const sent = args.fields as Record<string, unknown>;
      const mail = sent.field_monks_test_fields_email;
      if (typeof mail === "string" && mail.endsWith("@")) return Promise.reject(`Email: '${mail}' is not a valid email address`);
      ACF = ACF.map((f) => (f.key in sent ? { ...f, value: sent[f.key] } : f));
      return r({ values: sent, undo: 77 });
    }
    case "autostart_get":
      return r(autostart);
    case "autostart_set":
      if (fixture === "ob-refused") throw "The folder for start-up apps can't be written to.";
      return r((autostart = args.on as boolean));
    case "app_settings_get":
      return r(APP);
    case "alerts_list":
      if (fixture === "alerts-loading") return new Promise<T>(() => {});
      if (fixture === "alerts-error") throw "The database is busy.";
      return r(args.past ? PAST_ALERTS : ALERTS);
    case "alerts_seen":
      ALERTS = ALERTS.map((a) => ({ ...a, seen: true }));
      changed();
      return r(null);
    case "alert_hide":
      ALERTS = ALERTS.map((a) => (a.id === id ? { ...a, hidden: args.on as boolean } : a));
      changed();
      return r(null);
    case "channels_list":
      if (fixture === "channels-loading") return new Promise<T>(() => {});
      if (fixture === "channels-error") throw "The database is busy.";
      return r(CHANNELS);
    case "channel_save": {
      const c = args.channel as ChannelEdit;
      await new Promise((ok) => setTimeout(ok, 200));
      if (args.test && /wrong/.test(String(args.secret))) throw c.kind === "email" ? "The server refused this username and password. Gmail and some others need an app password." : "Slack doesn't know this address. Make a new one.";
      const saved = place(c.id ?? CHANNELS.length + 1, c.kind, { ...c, id: c.id ?? CHANNELS.length + 1, name: c.name || c.kind, last_ok: args.test ? Math.floor(Date.now() / 1000) : null });
      CHANNELS = c.id ? CHANNELS.map((x) => (x.id === c.id ? saved : x)) : [...CHANNELS, saved];
      return r(null);
    }
    case "channel_test":
      await new Promise((ok) => setTimeout(ok, 200));
      return r(null);
    case "channel_set_on":
      CHANNELS = CHANNELS.map((c) => (c.id === id ? { ...c, on: args.on as boolean, error: "", next_at: null, offline: false } : c));
      return r(null);
    case "channel_delete":
      CHANNELS = CHANNELS.filter((c) => c.id !== id);
      return r(null);
    // The token says what happens: wrong, offline, hook, late, slow (keeps waiting), team (a group).
    case "telegram_start":
      await new Promise((ok) => setTimeout(ok, 200));
      if (args.token) tgToken = String(args.token);
      if (/wrong/.test(tgToken)) throw "Telegram doesn't know this bot token. Copy the one @BotFather shows for the bot now.";
      if (/offline/.test(tgToken)) throw "This computer is offline. Try again once it is online.";
      return r({ name: "Corner Bakery alerts", bot: "corner_alerts_bot", link: "https://t.me/corner_alerts_bot?start=x", group_link: "https://t.me/corner_alerts_bot?startgroup=x", blocked: /hook/.test(tgToken) ? "webhook" : null });
    case "telegram_wait":
      if (/slow/.test(tgToken)) return new Promise<T>(() => {});
      await new Promise((ok) => setTimeout(ok, 200));
      if (/late/.test(tgToken)) return r({ state: "timed_out" });
      return r(/team/.test(tgToken) ? { state: "found", chat: "-4242", chat_name: "Shop team", group: true } : { state: "found", chat: "77", chat_name: "Ann Baker", group: false });
    case "telegram_stop":
      return r(null);
    case "notice_test":
      await new Promise((ok) => setTimeout(ok, 200));
      if (fixture === "alerts-error") throw "Your system blocks notices from WP Sites HQ. Allow them in its notification settings.";
      return r(null);
    case "app_update_status":
    case "app_update_check":
      return r({
        current: "0.4.0",
        checked_at: Math.floor(Date.now() / 1000) - 600,
        found: fixture === "update" ? { version: "0.5.0", notes: "### Media\n- Grid and list views.\n- Upload several files at once.", date: 1761696000 } : null,
        ready: false,
        progress: null,
      });
    case "app_update_install":
      return r(false);
    case "app_settings_save":
      APP = args.settings as AppSettings;
      GSC = { ...GSC, on: APP.search_console };
      return r(APP);
    case "gsc_status":
      return r(GSC);
    case "gsc_set_client":
      GSC = { ...GSC, client: true };
      return r(GSC);
    case "gsc_connect":
      await new Promise((ok) => setTimeout(ok, 300));
      GSC = { ...GSC, connected: true };
      return r(GSC);
    case "gsc_forget":
      GSC = { ...GSC, client: false, connected: false };
      return r(GSC);
    case "report_open": {
      const past = PAST_REPORTS.find((p) => p.id === args.again);
      const ask = { ...(args.ask as ReportAsk), ...(past && { client_id: past.client_id, month: past.month }) };
      const own = sites.filter((s) => (ask.site_ids.length ? ask.site_ids.includes(s.id) : s.client_id === ask.client_id));
      for (const what of ["posts", "shop sales"]) {
        for (const s of own.slice(what === "posts" ? 0 : 1)) told({ site: s.id, what });
        if (own.length > 1) told({ site: own[0].id, what: what === "posts" ? what : "" });
        if (fixture === "reading" && what === "shop sales") return new Promise<T>(() => {});
        await new Promise((ok) => setTimeout(ok, 100));
      }
      const client = CLIENTS.find((c) => c.id === ask.client_id)?.name ?? null;
      const failed = fixture === "partly" && !tried;
      tried = true;
      report = {
        id: (report?.id ?? 0) + 1,
        ask,
        client,
        sites: own.map((s) => s.name),
        parts: (["uptime", "speed", "updates", "security", "published", "store", "search"] as const).map((part) => ({ part, live: part !== "search" || failed, why: part === "search" && !failed ? "Off in Settings" : "" })),
        misses: failed
          ? [
              { site: own.at(-1)!.name, what: "sales", why: "The shop refused the request." },
              { site: own[0].name, what: "Google search", why: "Sign in to Google again in Settings." },
            ]
          : [],
        changed: past ? [["Updates made", "23", "24"]] : [],
        differs: fixture === "differs" ? [[own[0].name, "WordPress"]] : [],
        choices: {
          off: [], order: [], letter: false,
          note: past ? "Hello Rosa,\nA quiet month." : NOTE,
          next: [{ title: "Put the Christmas opening hours on the home page", why: "It is one of the things people search for most." }],
        },
        branding: { ...BRAND },
        own: false,
      };
      return r(report);
    }
    case "report_draw": {
      const { choices, branding } = args.edits as ReportEdits;
      if (branding.accent) BRAND = { ...BRAND, accent: branding.accent };
      // A change gives the first page a new name, like the real one: its band, its note and its words are there.
      const first = `1 ${branding.accent} ${branding.name} ${choices.note.length} ${choices.letter}`;
      const pale = parseInt(branding.accent.slice(1, 3) || "11", 16) > 200;
      return r({
        pages: [first, ...[2, 3, 4, 5, 6].map((n) => `${n}`)],
        missing: fixture === "letters" ? "\u{16a0}\u{16a2}" : "",
        darker: pale ? "#797669" : null,
        summary: ["Both sites were up for 99.92% of the 16,944 checks we made in November.", "We made 23 updates, and every one of them worked."],
      });
    }
    case "report_page": {
      const page = String(args.page);
      const letter = page.endsWith("true");
      const [w, h] = letter ? [816, 1056] : [794, 1123];
      const url = await dataUrl(REPORT_PAGES[`./report/page-${page[0]}.png`]);
      const band = page[0] === "1" ? `<rect width="${w}" height="24" fill="${page.split(" ")[1] || "#111111"}"/>` : "";
      return r(`<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${w} ${h}"><g id="${encodeURIComponent(page)}"/><rect width="${w}" height="${h}" fill="#fff"/><image href="${url}" width="${w}" height="${h}" preserveAspectRatio="none"/>${band}</svg>`);
    }
    case "report_example":
      return invoke<T>("report_page", { page: "1 #2743b8" });
    case "report_save": {
      await new Promise((ok) => setTimeout(ok, 200));
      if (fixture === "nosave" && !args.documents) throw "Couldn't save the report: the disk Downloads is on is full.";
      const { ask, client, sites: own } = report!;
      const name = client ?? "Websites";
      const [y, m] = ask.month.split("-").map(Number);
      const month = new Date(y, m - 1, 1).toLocaleString("en", { month: "long" }).toLowerCase();
      const file = `/home/you/${args.documents ? "Documents" : "Downloads"}/${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${month}-${y}`;
      PAST_REPORTS = [{ id: 100 + PAST_REPORTS.length, client_id: ask.client_id, client: client ?? "", month: ask.month, sites: own.length, made_at: now, pdf: `${file}.pdf`, html: `${file}.html`, here: true, sent_at: null, sent_to: "" }, ...PAST_REPORTS];
      return r({ id: PAST_REPORTS[0].id, pdf: `${file}.pdf`, html: `${file}.html` });
    }
    case "runs_list":
      if (fixture === "rep-loading") return new Promise<T>(() => {});
      if (fixture === "rep-error") throw "The database is busy.";
      return r(RUNS.filter((x) => x.state !== "sent" && x.state !== "dismissed"));
    case "schedules_list":
      return r(CLIENTS.map(scheduleOf));
    case "schedule_save": {
      const e = args.edit as ScheduleEdit;
      await new Promise((ok) => setTimeout(ok, 200));
      const was = SCHEDULES.get(e.client_id);
      SCHEDULES = new Map(SCHEDULES).set(e.client_id, { ...was, ...e, saved: true, send: e.send && !!was?.reviewed });
      setTimeout(changed);
      return r(scheduleOf(CLIENTS.find((c) => c.id === e.client_id)!));
    }
    case "run_look": {
      if (fixture === "rep-gone") throw "The file was changed or moved. Make it again.";
      const run = RUNS.find((x) => x.id === id)!;
      const pages = await Promise.all(["1 #2743b8", "2", "3"].map((page) => invoke<string>("report_page", { page })));
      return r({ run, pages, summary: ["Both sites were up for 99.92% of the 16,944 checks we made in November."], sha: "a1", mail: mailOf(run), from: "maya@studio-north.test", stops: null });
    }
    case "run_send": {
      await new Promise((ok) => setTimeout(ok, 300));
      const { mail } = args.press as { mail: ReportMail };
      return r(runTo(id, { state: "sent", sent_at: now, sent_to: mail.to.join(", ") }));
    }
    case "run_make": {
      const month = String(args.month);
      const client = args.client as number;
      const s = SCHEDULES.get(client);
      SCHEDULES = new Map(SCHEDULES).set(client, { ...s, missed: (s?.missed ?? []).filter((m) => m !== month) });
      RUNS = [...RUNS.filter((x) => x.client_id !== client || x.month !== month), { ...runOf(100 + RUNS.length, "making"), client_id: client, client: CLIENTS.find((c) => c.id === client)!.name, month }];
      setTimeout(changed);
      return r(null);
    }
    case "run_make_again":
    case "run_use":
      runTo((args.run as number) ?? id, cmd === "run_use" ? { state: "ready", holes: [] } : { state: "making", report_id: null, holes: [], message: "" });
      return r(null);
    case "run_dismiss":
      return r(runTo(id, { state: args.undo ? "ready" : "dismissed" }));
    case "run_mark_sent":
      runTo(id, { state: "sent", sent_at: now });
      return r(null);
    case "run_save":
      return r("/home/you/Downloads/corner-bakery-november-2026.pdf");
    case "reports_list":
      return r(PAST_REPORTS);
    case "report_own_branding":
      return r({ ...BRAND });
    case "report_logo": {
      const data = args.data as string | null;
      if (data && !/^(iVBOR|\/9j|PHN2|PD94)/.test(data)) throw "Use a PNG, JPG or SVG file.";
      BRAND = { ...BRAND, logo: data ? { ext: data.startsWith("iVBOR") ? "png" : data.startsWith("/9j") ? "jpg" : "svg", data } : null };
      return r(BRAND.logo);
    }
    case "file_open":
      return r(null);
    case "store_overview":
      return r({
        currency: "EUR", from: "2026-09-28", to: "2026-10-28", orders: 214, revenue: "6420.50", average_order: "30.00",
        by_status: { completed: 205, processing: 6, refunded: 3 }, low_stock: [{ id: 62, name: "Rye loaf", stock_quantity: 2 }], out_of_stock: 1, processing: 6,
      });
    case "store_products": {
      const q = args.query as { search?: string; stock_status?: string };
      const list = PRODUCTS.filter((p) => (!q.search || p.name.toLowerCase().includes(q.search.toLowerCase())) && (!q.stock_status || p.stock_status === q.stock_status));
      return r({ products: list, total: list.length, pages: 1, currency: "EUR" });
    }
    case "cm_reports":
      await new Promise((ok) => setTimeout(ok, 150));
      return r({
        not_found: { count: 3, urls: [
          { id: 1, url: "/old-menu", hits: 41, last_seen: "2026-10-27 18:02", status: "new", referrer: "https://www.google.com/" },
          { id: 2, url: "/wp-content/uploads/2023/05/cake.jpg", hits: 9, last_seen: "2026-10-26 08:15", status: "new", referrer: "" },
        ] },
        searches: { total_searches: 182, zero_result_searches: 14, top_searches: [{ query: "gluten free", searches: 38 }, { query: "opening hours", searches: 22 }], zero_result_queries: [{ query: "vegan cake", searches: 6 }] },
        unused_media: { has_results: true, scanned_at: "2026-10-20 09:00", counts: { unused: 27, used: 340 }, listed_size: 48_200_000, items: [] },
        logins: { lockdown_enabled: true, period: { attempts: 96, lockouts: 4 }, top_ips: [{ value: "203.0.113.9", attempts: 61 }], top_usernames: [{ value: "admin", attempts: 70 }] },
        two_factor: { stats: { total_users: 6, users_with_2fa: 4 }, enforcement: { enabled: true, roles: ["administrator"] }, roles: [{ role: "administrator", users: 2, with_2fa: 2, enforced: true }, { role: "editor", users: 4, with_2fa: 2, enforced: false }] },
        failed: [],
      });
    case "content_search": {
      await new Promise((ok) => setTimeout(ok, 200));
      const q = (args.query as string).toLowerCase();
      const own = POSTS.filter((p) => p.post_type !== "product" && p.status !== "trash" && p.title.toLowerCase().includes(q));
      const hits = [1, 6].flatMap((site_id) => own.map((p) => ({ site_id, post_type: p.post_type, id: p.id, title: p.title, status: p.status, link: p.link })));
      return r({ hits, failed: [[2, "The site didn't answer within 20 seconds."]] });
    }
    case "bundles_list":
      return r(BUNDLES);
    case "bundle_save": {
      const b = args.bundle as Bundle;
      const saved = { ...b, id: b.id || BUNDLES.length + 1 };
      BUNDLES = [...BUNDLES.filter((x) => x.id !== saved.id), saved];
      return r(saved);
    }
    case "bundle_delete":
      BUNDLES = BUNDLES.filter((b) => b.id !== id);
      return r(null);
    case "zip_stage":
      await new Promise((ok) => setTimeout(ok, 200));
      return r({ file: `${"a".repeat(64)}.zip`, name: args.name, size: 2_400_000 });
    case "clients_list":
      // ?fixture=crash: a malformed answer that makes Clients throw, to show the page error inside the shell.
      return r(fixture === "crash" ? {} : CLIENTS);
    case "client_save": {
      const c = args.client as Client;
      const saved = { ...c, id: c.id || CLIENTS.length + 1 };
      CLIENTS = [...CLIENTS.filter((x) => x.id !== saved.id), saved];
      return r(saved);
    }
    case "client_delete":
      CLIENTS = CLIENTS.filter((c) => c.id !== id);
      return r(null);
    case "site_set_client":
      edit(id, { client_id: args.client as number | null, client: CLIENTS.find((c) => c.id === args.client)?.name ?? null });
      return r(null);
    case "costs_list":
      return r(COSTS);
    case "cost_save": {
      const c = args.cost as Cost;
      const saved = { ...c, id: c.id || COSTS.length + 1 };
      COSTS = [...COSTS.filter((x) => x.id !== saved.id), saved];
      return r(saved);
    }
    case "cost_delete":
      COSTS = COSTS.filter((c) => c.id !== id);
      return r(null);
    case "sites_export":
      return r(`/home/you/Downloads/wp-sites-hq-sites-2026-10-28.${args.csv ? "csv" : "json"}`);
    case "sites_import":
      return r({ sites: 2, clients: 1, costs: 3, not_connected: ["https://old-shop.example"] });
    case "file_show":
      return r(null);
    case "content_revisions":
      return r([
        { id: 81, date: "2026-10-27 15:42:00", author: "Joy", title: "Our menu" },
        { id: 80, date: "2026-10-20 09:10:00", author: "Sam Okafor", title: "Menu" },
      ]);
    case "content_restore_revision":
      return r("Restored the revision.");
    case "content_untrash":
      return r("draft");
    case "media_list": {
      const q = args.query as { page?: number; search?: string; kind?: string; month?: string };
      const list = MEDIA.filter((m) => !TRASHED.includes(m.id) && m.mime.startsWith(q.kind ?? "") && m.date.startsWith(q.month ?? "") && m.title.includes(q.search ?? ""));
      const page = q.page ?? 1;
      return r({ items: list.slice((page - 1) * 30, page * 30), total: list.length, allowed: { "jpg|jpeg|jpe": "image/jpeg", png: "image/png", webp: "image/webp", pdf: "application/pdf", mp4: "video/mp4" }, limit: 64 * 1024 * 1024 });
    }
    case "media_get":
      return r({ ...MEDIA.find((m) => m.id === args.mediaId), usage: args.mediaId === 31 ? 3 : 0 });
    case "media_upload": {
      const name = args.name as string;
      const d = args.details as { alt?: string; title?: string; caption?: string };
      await sendSteps(args.key as string, 300_000);
      const ext = name.split(".").pop() ?? "jpg";
      const m = media(Math.max(...MEDIA.map((x) => x.id)) + 1, d.title || name.replace(/\.[^.]+$/, ""), swatch("#9bb59a"), ext === "pdf" ? "application/pdf" : `image/${ext === "jpg" ? "jpeg" : ext}`, d.alt ?? "", "2026-10-29 10:00:00", { caption: d.caption ?? "", file_name: name, size: 300_000 });
      MEDIA = [m, ...MEDIA];
      return r(m);
    }
    case "media_replace": {
      await sendSteps(args.key as string, 500_000);
      MEDIA = MEDIA.map((m) => (m.id === args.mediaId ? { ...m, size: 500_000, url: args.keepName ? m.url.replace(/[^/]*$/, args.name as string) : m.url } : m));
      return r(MEDIA.find((m) => m.id === args.mediaId));
    }
    case "media_stop":
      STOPS.add(args.key as string);
      return r(null);
    case "media_update":
      MEDIA = MEDIA.map((m) => (m.id === args.mediaId ? { ...m, ...(args.details as Partial<Media>) } : m));
      return r(MEDIA.find((m) => m.id === args.mediaId));
    case "media_restore_file":
      MEDIA = MEDIA.map((m) => (m.id === args.mediaId ? { ...m, size: 284_000 } : m));
      return r(MEDIA.find((m) => m.id === args.mediaId));
    case "media_trash": {
      const ids = args.ids as number[];
      TRASHED = args.back ? TRASHED.filter((i) => !ids.includes(i)) : [...TRASHED, ...ids];
      return r({ done: ids, skipped: [] });
    }
    case "media_import":
      await new Promise((ok) => setTimeout(ok, 300));
      return r(MEDIA[0]);
    case "users_list": {
      const q = String(args.search ?? "").toLowerCase();
      const list = (USERS[id] ?? []).filter((u) => !q || `${u.name} ${u.username} ${u.email}`.toLowerCase().includes(q));
      return r({ users: list, total: list.length, roles: ROLES, can_reset: id !== 3 });
    }
    case "user_create":
      await new Promise((ok) => setTimeout(ok, 300));
      return r({ ...user(9, (args.user as { username: string }).username, "", (args.user as { role: string }).role) });
    case "user_set_role":
    case "user_delete":
      return r(null);
    case "user_reset":
      return r(`${(USERS[id] ?? []).find((u) => u.id === args.userId)?.username}@example.com`);
    case "comments_list": {
      const list = (COMMENTS[id] ?? []).filter((c) => c.status === args.status);
      return r({ comments: list, total: list.length });
    }
    case "comment_moderate": {
      const to = { approve: "approved", unapprove: "pending", spam: "spam", trash: "trash" }[args.action as string] as Comment["status"];
      COMMENTS = { ...COMMENTS, [id]: (COMMENTS[id] ?? []).map((c) => (c.id === args.commentId ? { ...c, status: to } : c)) };
      return r(null);
    }
    case "comment_reply":
    case "site_login":
    case "cm_approval_open":
      return r(null);
    case "cm_controls": {
      const on = CONTROLS.tabs.flatMap((t) => t.subtabs.flatMap((s) => s.cards.flatMap((c) => c.toggles))).filter((x) => x.on).length;
      // The rest of the site's 803 features: 47 more are on in tabs the mock leaves out.
      return r({ ...CONTROLS, on: on + 47 });
    }
    case "cm_set_feature":
      CONTROLS = { ...CONTROLS, tabs: CONTROLS.tabs.map((t) => ({ ...t, subtabs: t.subtabs.map((s) => ({ ...s, cards: s.cards.map((c) => ({ ...c, toggles: c.toggles.map((x) => (x.name === args.name ? { ...x, on: args.on as boolean } : x)) })) })) })) };
      ACTIVITY = [{ id: 42, time: "2026-10-28 10:00:00", who: "WP Sites HQ", tool: "update-features", status: "ok", summary: "", can_undo: true }, ...ACTIVITY];
      return r(42);
    case "cm_set_setting":
      CONTROLS = { ...CONTROLS, tabs: CONTROLS.tabs.map((t) => ({ ...t, subtabs: t.subtabs.map((s) => ({ ...s, cards: s.cards.map((c) => ({ ...c, settings: c.settings.map((x) => (x.name === args.name ? { ...x, value: args.value } : x)) })) })) })) };
      ACTIVITY = [{ id: 43, time: "2026-10-28 10:01:00", who: "WP Sites HQ", tool: "update-settings", status: "ok", summary: "", can_undo: true }, ...ACTIVITY];
      return r(43);
    case "cm_activity":
      return r({ rows: ACTIVITY, total: ACTIVITY.length, page: 1, pages: 1 });
    case "cm_undo":
      ACTIVITY = ACTIVITY.map((a) => (a.id === args.row ? { ...a, status: "undone", can_undo: false } : a));
      return r(null);
    case "cm_approvals":
      return r([
        { id: 40, tool: "delete-post", who: "Claude", time: "2026-10-28 09:12:40", expires_in: 540, input: { post_id: 12 }, preview: { id: 12, title: "Spring menu" } },
        { id: 37, tool: "update-user", who: "Cursor", time: "2026-10-28 09:05:11", expires_in: 120, input: { user_id: 4 }, preview: { id: 4, display_name: "Sam Baker" } },
      ]);
    case "job_start":
      return r(startJob(args.title as string, args.changes as Change[]));
    case "rules_list":
      return r({ rules: RULES, opens: opensOf() });
    case "rule_add":
      RULES = [...RULES, { ...(args.rule as Rule), id: Math.max(0, ...RULES.map((x) => x.id)) + 1, created_at: now }];
      changed();
      return r({ rules: RULES, opens: opensOf() });
    case "rule_remove":
      RULES = RULES.filter((x) => x.id !== id);
      changed();
      return r({ rules: RULES, opens: opensOf() });
    case "site_set_rules":
      return r(edit(id, { update_wait: args.wait as number | null, update_window: args.window as UpdateWindow | null }));
    case "job_run_now": {
      const job = jobs[id - 1];
      job.items.forEach((i) => (i.queued_for = null));
      play(job);
      changed();
      return r(structuredClone(job));
    }
    case "job_cancel": {
      const job = jobs[id - 1];
      job.items.forEach((i) => i.queued_for && Object.assign(i, { state: "skipped", queued_for: null, message: "Not run: you cancelled it." }));
      job.finished_at = now;
      changed();
      return r(structuredClone(job));
    }
    case "package_changes": {
      if (args.kind === "core") return r({ releases: [], note: "WordPress describes each release on its own page.", link: "https://wordpress.org/documentation/wordpress-version/version-7-1-4/" });
      if (args.package === AKISMET) return new Promise<T>(() => {});
      if (args.package === "wordpress-seo/wp-seo.php") throw "WordPress.org didn't answer.";
      if (args.package !== WOO) return r({ releases: [], note: "This maker doesn't share its changes with WordPress.", link: null });
      return r({
        releases: [
          { version: "10.3.0", date: "2026-12-14", text: "Enhancements\n• Orders load faster in shops with more than 100,000 of them.\n• The checkout block remembers the delivery choice when the address changes.\nFixes\n• Product reviews no longer run code a shop manager put in them (CVE-2026-20815).\n• Tax totals round the same way in the cart, the checkout and the confirmation email." },
          { version: "10.2.1", date: "2026-11-30", text: "• Coupons with a limit per person count guest orders again.\n• Refunds in currencies without decimals no longer fail." },
        ],
        note: "",
        link: "https://wordpress.org/plugins/woocommerce/#developers",
      });
    }
    case "jobs_list":
      return r(structuredClone([...jobs].reverse()));
    case "job_get":
      return r(structuredClone(jobs[(args.id as number) - 1]));
    case "plans_waiting":
      return r(PLANS);
    case "plan_confirm": {
      const plan = PLANS.find((p) => p.id === id)!;
      PLANS = PLANS.filter((p) => p.id !== id);
      // The rows keep the words the plan showed.
      return r(startJob(plan.title, plan.items.map((i) => ({ site_id: i.site_id!, action: i.action })), plan.items.map((i) => i.label)));
    }
    case "plan_decline":
      PLANS = PLANS.filter((p) => p.id !== id);
      changed();
      return r(null);
    case "agent_access_on":
      if (fixture === "lost-page") return new Promise<T>(() => {});
      await new Promise((ok) => setTimeout(ok, 300));
      return r(edit(id, { agent_access: true }));
    case "agent_access_off":
      return r(edit(id, { agent_access: false }));
    case "activity_list":
      return r(args.before ? [] : later ? [{ ...entry(1, 60, "human", "Corner Bakery", "Added https://cornerbakery.example", "done"), site_id: null, site_name: "" }] : ENTRIES);
    case "security_list":
      return r(SECURITY);
    case "security_wordpress":
      if (fixture === "core-none") throw "The list couldn't be read: WPVulnerability didn't answer.";
      if (fixture === "core-one") return new Promise(() => {});
      return r(Array.from({ length: HAS[args.version as string] }, (_, i) => ADVISORIES[Math.floor((i * ADVISORIES.length) / HAS[args.version as string])]));
    case "security_scan":
      await new Promise((ok) => setTimeout(ok, 300));
      if (fixture === "ob-partial") throw "The list of known problems didn't answer.";
      if (fixture.startsWith("ob-") && first.security) (SECURITY = [first.security]), changed();
      return r(null);
    case "link_open":
    case "snippet_open":
      return r(null);
    case "site_add_basic":
      await new Promise((ok) => setTimeout(ok, 150));
      if (args.password === "wrong") throw "WordPress didn't accept this username and application password. Check them. If they are right, the host may be removing the Authorization header, which Basic mode needs: ask the host to pass it through, or install Classic Monks.";
      return fixture.startsWith("ob-") ? r(addFirst(true)) : new Promise<T>(() => {});
    case "site_add_oauth":
      if (fixture.startsWith("ob-") && fixture !== "ob-browser") return r(addFirst());
      if (fixture === "ob-browser") return new Promise<T>((_, no) => (refuse = () => no("The sign-in was cancelled.")));
      if (fixture.startsWith("check-")) throw "This site has no WP Sites HQ connection. Install the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on it and switch its connection on, or add the site in Basic mode with an application password.";
      return new Promise<T>(() => {});
    case "check_start":
      return r(startCheck(args as { url?: string; siteId?: number }));
    case "check_stop":
      if (check?.state === "running") {
        check.steps.forEach((s) => s.level ?? Object.assign(s, { level: "skipped", detail: "Not checked." }));
        Object.assign(check, { state: "stopped", said: "Stopped by you.", now: null });
        tellCheck();
      }
      return r(null);
    case "check_report":
      return r(reportText());
    case "plugin_download":
      await new Promise((ok) => setTimeout(ok, 300));
      return r({ version: "1.2.0", path: "/home/me/Downloads/wp-sites-hq-1.2.0.zip" });
    case "site_connect_plugin": {
      if (fixture === "lost-page") return new Promise<T>(() => {});
      const s = sites.find((x) => x.id === id)!;
      Object.assign(s, { mode: "classic_monks", cm_version: "1.2.0", capabilities: { ...FLEET[0].capabilities, plugin: { name: "WP Sites HQ", version: "1.2.0" } } });
      return r({ ...s });
    }
    case "monitors_list":
      return r(MONITORS);
    case "monitors_check":
      await new Promise((ok) => setTimeout(ok, 300));
      if (fixture.startsWith("ob-") && !MONITORS.length) (MONITORS = [monitor(1, first.monitor)]), changed();
      return r(null);
    case "pagespeed_run": {
      await new Promise((ok) => setTimeout(ok, 300));
      const ps = { score: 81, lcp: "2.2 s", cls: "0.02", tbt: "90 ms", at: now };
      MONITORS = MONITORS.map((m) => (m.site_id === id ? { ...m, pagespeed: ps } : m));
      changed();
      return r(ps);
    }
    default:
      // Adding and signing in need a real site.
      return new Promise<T>(() => {});
  }
}

export async function listen(event: string, f: (e: { payload: unknown }) => void) {
  // A test says that one kind of thing changed: window.dispatchEvent(new Event("core:monitors-changed")).
  window.addEventListener(`core:${event}`, () => f({ payload: null }));
  const to = event === "media-progress" ? progress : event === "report-reading" ? readers : event === "check-step" ? checkers : listeners;
  to.push(f as () => void);
  return () => to.splice(to.indexOf(f as () => void), 1);
}
