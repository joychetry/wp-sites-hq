// SPDX-License-Identifier: GPL-3.0-or-later
// The first steps for the mock core: ?fixture=ob-<state>. A new data folder, or one closed at a step (ob-at-<step>).
import type { CheckFix, CheckStep, Monitor, Onboarding, SecurityReport, Site, SiteInventory } from "../src/api";

const now = Math.floor(Date.now() / 1000);
const DAY = 86400;
type Row = [string, string, CheckStep["level"], string, Partial<CheckFix>?];

/** What the check stops at, by the state's name; the words are crates/core/src/check.rs's. */
export const FIRST_STOPS: Record<string, Row> = {
  off: [
    "switch",
    "Connection on",
    "problem",
    "The plugin is there, but its connection is off.",
    {
      title: "Switch the plugin's connection on",
      why: "The plugin is on the site, but it isn't taking connections from this app yet.",
      steps: ["In WordPress, open Settings, WP Sites HQ, turn on Allow WP Sites HQ to connect and save.", "Using Classic Monks? Open Classic Monks, AI, MCP Server, turn on Enable MCP Server and save."],
    },
  ],
  notfound: [
    "name",
    "Name",
    "problem",
    "No server has the name cornerbakry.example.",
    {
      title: "There is no site at this address",
      why: "Nothing on the internet answers to cornerbakry.example. Check the spelling and the ending, like .com or .co.uk. The domain may also have ended.",
      steps: ["Bought the name today? It can take a day to work everywhere."],
    },
  ],
  notwp: [
    "wordpress",
    "WordPress",
    "problem",
    "This doesn't look like a WordPress site.",
    {
      title: "This page isn't WordPress",
      why: "The address works, but nothing on it says WordPress. The app only looks after WordPress sites.",
      steps: ["Use the address where WordPress is installed. If WordPress is in a folder, add the folder: cornerbakery.example/blog"],
    },
  ],
  oldwp: [
    "version",
    "Version",
    "problem",
    "This site runs WordPress 6.9.1.",
    {
      title: "Update WordPress on the site first",
      why: "The site runs WordPress 6.9.1. The app needs 7.1 or newer, because older versions can't give it a safe sign-in.",
      steps: ["Make a backup of the site with your host or your backup plugin.", "On the site, open Dashboard, Updates and update WordPress."],
    },
  ],
  cert: [
    "secure",
    "Secure connection",
    "problem",
    "This site's certificate has expired.",
    {
      title: "The site's certificate has expired",
      why: "Without a valid certificate nobody can tell your site from a copy, so the app won't send a sign-in to it. Visitors see a warning too.",
      steps: ["Renew it in your hosting panel, then check again. Most hosts call it SSL and renew it for free."],
    },
  ],
  down: [
    "home",
    "Home page",
    "problem",
    "It answered 500.",
    {
      title: "The site has an error right now",
      why: "It answered with error 500, so visitors can't see it either. The site itself is broken, so fix that first. Your host's error log says why. If it started after an update, that update is the first place to look.",
    },
  ],
};

const STEP: Onboarding = { step: "welcome", url: "", site_id: null, news: false, hidden: false, seen: [], agent: false };
const URL_ = "https://cornerbakery.example";

export function firstOf(fixture: string): Onboarding {
  if (fixture === "news") return { ...STEP, step: "done", news: true, hidden: true, seen: ["Updates", "Reports", "AI"] };
  if (fixture === "ob-done" || fixture === "ob-skipped") return { ...STEP, step: "done" };
  const [, at] = /^ob-at-(\w+)/.exec(fixture) ?? [];
  if (at) return { ...STEP, step: at as Onboarding["step"], url: URL_, site_id: at === "site" ? null : 1 };
  if (fixture.startsWith("ob-")) return STEP;
  // Every other fixture is a person who is done with this.
  return { ...STEP, step: "done", hidden: true, seen: ["Updates", "Reports", "AI"] };
}

/** The site these steps add, and what its first check finds. */
export function firstSite(fixture: string, like: Site, name = "Corner Bakery") {
  const basic = fixture === "ob-basic";
  const good = fixture === "ob-good";
  const site: Site = {
    ...like,
    id: 1,
    name,
    url: URL_,
    mode: basic ? "basic" : "classic_monks",
    username: basic ? "rosa" : null,
    wp_version: good ? "7.1.3" : "7.1.2",
    icon: null,
    added_at: now,
    health_detail: "Answered in 0.8 s.",
  };
  const plugin = (id: string, title: string, version: string, update: string | null = null) => ({ id: `${id}/${id}.php`, name: title, version, active: true, auto_update: false, update: good || basic ? null : update });
  const rest = ["Akismet", "Classic Editor", "Duplicate Page", "Health Check", "Limit Login Attempts", "Redirection", "Regenerate Thumbnails", "Safe SVG", "User Switching"].map((t) => plugin(t.toLowerCase().replace(/ /g, "-"), t, "2.0.1"));
  const inventory: SiteInventory = {
    site_id: 1,
    fetched_at: now,
    inventory: {
      wordpress: site.wp_version!,
      wordpress_update: good || basic ? null : "7.1.3",
      plugins: [plugin("wp-sites-hq", "WP Sites HQ", "1.0.6"), plugin("table-booker", "Table Booker", "2.3.1", "2.3.2"), plugin("contact-form-7", "Contact Form 7", "6.2.1", "6.2.3"), plugin("wp-mail-smtp", "WP Mail SMTP", "4.8.0", "4.9.0"), plugin("wordpress-seo", "Yoast SEO", "28.1", "28.4"), ...rest],
      themes: [
        { id: "twentytwentyfive", name: "Twenty Twenty-Five", version: "1.4", active: true, auto_update: false, update: good || basic ? null : "1.5" },
        { id: "twentytwentyfour", name: "Twenty Twenty-Four", version: "1.3", active: false, auto_update: false, update: null },
        { id: "twentytwentythree", name: "Twenty Twenty-Three", version: "1.6", active: false, auto_update: false, update: null },
      ],
      translations: 0,
      updates_known: !basic,
      needs_credentials: false,
    },
  };
  const monitor: Partial<Monitor> = { public: true, ms: 840, checked_at: now, cert_expires: now + 77 * DAY, uptime_day: 100, uptime_month: 100, domain: "cornerbakery.example", domain_note: "" };
  const security: SecurityReport = {
    site_id: 1,
    checked_at: now,
    vulnerabilities: good ? [] : [{ kind: "plugin", id: "table-booker/table-booker.php", name: "Table Booker", installed: "2.3.1", title: "Table Booker < 2.3.2 - Unauthenticated Information Disclosure", severity: "high", fixed_in: "2.3.2", link: null }],
    abandoned: [],
    checksums: null,
    notes: [],
    unanswered: 0,
  };
  return { site, inventory, monitor, security: fixture === "ob-partial" ? null : security };
}

/** What the core makes of a picked file (crates/core/src/onboarding.rs), by the file's name. */
export function readList(text: string) {
  const line = (n: number, name: string, host: string, fit = "ready") => ({ line: n, name, url: host && `https://${host}`, tags: [], client: "", fit });
  if (!/https?:/.test(text)) return [];
  return [line(2, "Corner Bakery Shop", "shop.cornerbakery.example"), line(3, "Fennel Yoga", "fennelyoga.example"), line(4, "Harbour Dental", "harbourdental.example"), line(5, "Corner Bakery", "cornerbakery.example", "here"), line(6, "", "", "not_address"), line(7, "Lindqvist Joinery", "lindqvistjoinery.example")];
}
