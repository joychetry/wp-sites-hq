// SPDX-License-Identifier: GPL-3.0-or-later
// Five made-up sites to look around in. They are only here, in memory: no file, no request, nothing the
// core or an AI app can see. Reads are answered from this file; anything that would do something says no.
import { version } from "../package.json";
import { DEMO_SAYS } from "./start";
import type { Alert, AppSettings, Changes, Client, CoreStatus, Entry, Held, Item, Kept, Monitor, Rules, SecurityReport, Site, SiteInventory } from "./api";

const TOOLS = ["get-hq-status", "update-plugin", "rollback-plugin", "activate-plugin", "deactivate-plugin", "uninstall-plugin", "install-plugin", "update-theme", "activate-theme", "update-core", "list-post-types", "get-users", "get-comments", "create-login-link"];

/** Fresh each time, so what is changed in one look around is gone in the next. */
export function demoSites() {
  const now = Math.floor(Date.now() / 1000);
  const DAY = 86400;
  const clients: Client[] = [
    { id: -1, name: "Corner Bakery", email: "rosa@cornerbakery.example", notes: "" },
    { id: -2, name: "Fennel Yoga", email: "hello@fennelyoga.example", notes: "" },
  ];
  // Below zero, so nothing kept by a site's number is ever about a real one.
  const site = (id: number, name: string, over: Partial<Site> = {}): Site => ({
    id,
    url: `https://${name === "Corner Bakery Shop" ? "shop.cornerbakery" : name.toLowerCase().replace(/ /g, "")}.example`,
    name,
    mode: "classic_monks",
    api_url: "demo",
    username: null,
    wp_version: "7.1.3",
    php_version: "8.4.26",
    cm_version: "1.0.6",
    capabilities: { operator: true, hq_status: true, abilities: TOOLS, pending_approvals: 0, plugin: { name: "WP Sites HQ", version: "1.0.6" }, connector: { version: "1.1.0", hosts: [] } },
    sign_in_again: false,
    health: "ok",
    health_detail: "Answered in 0.8 s.",
    checked_at: now - 30,
    group: null,
    tags: [],
    notes: [],
    added_at: now - 40 * DAY,
    agent_access: false,
    client_id: null,
    client: null,
    icon: null,
    folder_user: null,
    check_pages: [],
    ...over,
  });
  const bakery = { client_id: -1, client: "Corner Bakery" };
  const sites = [
    site(-1, "Corner Bakery", { ...bakery, wp_version: "7.1.2" }),
    site(-2, "Corner Bakery Shop", { ...bakery, health_detail: "Answered in 1.1 s." }),
    site(-3, "Fennel Yoga", { client_id: -2, client: "Fennel Yoga", wp_version: "7.1.2" }),
    site(-4, "Harbour Dental", { health: "down", health_detail: "The site didn't answer three times in a row." }),
    site(-5, "Lindqvist Joinery", { mode: "basic", username: "mirela", sign_in_again: true, health: "warning", health_detail: "The saved sign-in can't be used." }),
  ];
  const item = (id: string, name: string, v: string, update: string | null = null, held?: Held): Item => ({ id, name, version: v, active: true, auto_update: false, update, held });
  const until = new Date((now + 4 * DAY) * 1000);
  const WAITS: Held = { by: "waits", reason: `Waits until ${until.toLocaleDateString("en-GB", { day: "numeric", month: "long" })}`, fixes: false };
  const IGNORED: Held = { by: "ignored", reason: "Ignored by you", fixes: false, rules: [1] };
  const COMMON = [item("wp-sites-hq/wp-sites-hq.php", "WP Sites HQ", "1.0.6"), item("wordpress-seo/wp-seo.php", "Yoast SEO", "28.4")];
  const inv = (site_id: number, wordpress: string, plugins: Item[], themes: Item[]): SiteInventory => ({
    site_id,
    fetched_at: now - 30,
    inventory: { wordpress, wordpress_update: wordpress === "7.1.2" ? "7.1.3" : null, plugins, themes, translations: 0, updates_known: site_id !== -5, needs_credentials: false },
  });
  const inventory = [
    inv(-1, "7.1.2", [...COMMON, item("wp-mail-smtp/wp_mail_smtp.php", "WP Mail SMTP", "4.8.0", "4.9.0"), item("redirection/redirection.php", "Redirection", "5.7.0", "5.7.1")], [item("twentytwentyfive", "Twenty Twenty-Five", "1.5")]),
    inv(-2, "7.1.3", [...COMMON, item("woocommerce/woocommerce.php", "WooCommerce", "11.2.0", "11.2.1"), item("order-slip-printer/order-slip-printer.php", "Order Slip Printer", "1.8.2", "1.9.0", IGNORED)], [item("storefront", "Storefront", "5.0.1", "5.0.2")]),
    inv(-3, "7.1.2", [COMMON[0], item("wordpress-seo/wp-seo.php", "Yoast SEO", "28.1", "28.4"), item("table-booker/table-booker.php", "Table Booker", "2.3.1", "2.3.2"), item("contact-form-7/wp-contact-form-7.php", "Contact Form 7", "6.2.1", "6.2.3", WAITS)], [item("twentytwentyfive", "Twenty Twenty-Five", "1.4", "1.5")]),
    inv(-4, "7.1.3", COMMON, [item("twentytwentyfive", "Twenty Twenty-Five", "1.5")]),
    inv(-5, "7.1.3", COMMON.slice(1), [item("twentytwentyfive", "Twenty Twenty-Five", "1.5")]),
  ];
  const monitors: Monitor[] = sites.map((s, i) => {
    const up = s.health !== "down";
    const ms = [840, 1120, 610, 0, 930][i];
    return {
      site_id: s.id,
      public: true,
      checked_at: now - 30,
      up,
      status: up ? 200 : 0,
      ms,
      error: up ? "" : s.health_detail,
      note: "",
      checking_since: null,
      offline: false,
      down_since: up ? null : now - 1500,
      uptime_day: up ? 100 : 98.3,
      uptime_month: [100, 99.98, 100, 99.4, 99.97][i],
      day: Array.from({ length: 24 }, (_, h) => ({ ms: up || h < 23 ? (ms || 700) + ((h * 37) % 90) : null, up: up || h < 23 })),
      cert_expires: now + 77 * DAY,
      cert_seen: now - 30,
      domain: s.url.slice(8),
      domain_expires: now + 210 * DAY,
      domain_seen: now - 3600,
      domain_note: "",
      pagespeed: null,
    };
  });
  const security: SecurityReport[] = sites.map((s) => ({
    site_id: s.id,
    checked_at: now - 3600,
    vulnerabilities:
      s.id === -3
        ? [{ kind: "plugin", id: "table-booker/table-booker.php", name: "Table Booker", installed: "2.3.1", title: "Table Booker < 2.3.2 - Unauthenticated Information Disclosure", severity: "high", fixed_in: "2.3.2", link: null }]
        : [],
    abandoned: [],
    checksums: null,
    notes: [],
    unanswered: 0,
  }));
  const did = (id: number, ago: number, what: string, site_id: number): Entry => ({ id, at: now - ago, actor: "human", site_id, site_name: sites.find((s) => s.id === site_id)!.name, what, outcome: "done", detail: "" });
  const activity = [did(-1, 2700, "Update Yoast SEO", -1), { ...did(-2, DAY, "Added https://fennelyoga.example", -3), site_id: null, site_name: "" }, did(-3, DAY + 900, "Update WooCommerce", -2)];
  const alert = (id: number, kind: string, site_id: number, severity: Alert["severity"], title: string, body: string, ago: number): Alert => ({ id, kind, site_id, site: sites.find((s) => s.id === site_id)!.name, severity, title, body, opened_at: now - ago, resolved_at: null, hidden: false, seen: true });
  const alerts = [
    alert(-1, "down", -4, "danger", "Harbour Dental is down", "The site didn't answer three times in a row.", 1500),
    alert(-2, "vulnerability", -3, "danger", "Table Booker 2.3.1 has a known vulnerability", "On Fennel Yoga. Fixed in 2.3.2.", 3600),
    alert(-3, "sign_in", -5, "warning", "Lindqvist Joinery needs you to sign in again", "Checks, updates and reports leave it out until then.", DAY),
  ];
  return { sites, clients, inventory, monitors, security, activity, alerts };
}

/** No update rules, and pictures as they are at first. */
export const NO_RULES: Pick<AppSettings, "pictures" | "update_wait" | "update_wait_fixes" | "update_window"> = {
  update_wait: 0,
  update_wait_fixes: false,
  pictures: true,
  update_window: { on: false, days: [1, 2, 3, 4, 5, 6, 7], from: "02:00", to: "05:00" },
};

const SETTINGS: AppSettings = {
  ...NO_RULES,
  update_wait: 7,
  report_name: "",
  report_footer: "",
  report_accent: "",
  white_label: false,
  search_console: false,
  agentedseo: false,
  auto_update: false,
  notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true },
};

/** Answers what the core would, for as long as this look around lasts. */
export function demoCore() {
  const d = demoSites();
  const answers: Record<string, unknown> = {
    core_status: { version, pid: 0, role: "operator", headless: false, home: "", agent_seen: 0 } satisfies CoreStatus,
    sites_list: d.sites,
    groups_list: [],
    inventory_list: d.inventory,
    monitors_list: d.monitors,
    security_list: d.security,
    activity_list: d.activity,
    clients_list: d.clients,
    app_settings_get: SETTINGS,
    rules_list: { rules: [], opens: {} } satisfies Rules,
    package_changes: { releases: [], note: "This plugin is made up, so nothing is written about it.", link: null } satisfies Changes,
    app_update_status: { current: version, checked_at: null, found: null, ready: false, progress: null },
    gsc_status: { on: false, client: false, connected: false },
    content_search: { hits: [], failed: [] },
    package_icons: {},
    site_icon: null,
    pictures_browser: { browser: { name: "Chrome", version: "143" }, bytes: 0 } satisfies Kept,
    package_icon: null,
    alerts_seen: null,
    autostart_get: false,
  };
  for (const none of ["jobs_list", "plans_waiting", "costs_list", "bundles_list", "reports_list", "runs_list", "schedules_list", "channels_list", "security_wordpress"]) answers[none] = [];
  return (cmd: string, args?: Record<string, unknown>): unknown => {
    if (cmd === "alerts_list") return args?.past ? [] : d.alerts;
    if (cmd in answers) return answers[cmd];
    throw DEMO_SAYS;
  };
}
