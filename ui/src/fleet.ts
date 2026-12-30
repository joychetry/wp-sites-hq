// SPDX-License-Identifier: GPL-3.0-or-later
// What the shell (App.tsx) needs from the screens, kept out of them so each screen loads as its own chunk.
import { api, blocked, checkingAgain, neverSignedIn, NO_TOOLS, noTools, siteStatus, type Action, type Change, type Held, type Monitor, type Site, type SiteInventory } from "./api";
import type { PlanRow } from "./components/JobSheet";
import { day } from "./format";

/**
 * Leaving the editor with unsaved changes asks first. The editor sets `ask` while it has changes;
 * App runs a page change through it.
 */
export const leaveGuard: { ask: ((go: () => void) => void) | null } = { ask: null };

export const OFFLINE = "This computer is offline. Checks are paused.";
/** Whether the check that just ended found this computer offline, so it settled nothing. */
export const nowOffline = () => api.monitors().then((ms) => ms.some((m) => m.offline)).catch(() => false);

/** Each site with its monitors, so status words agree on every page. */
export function withMonitors(sites: Site[], monitors: Monitor[]): Site[] {
  const byId = new Map(monitors.map((m) => [m.site_id, m]));
  return sites.map((s) => ({ ...s, monitor: byId.get(s.id) }));
}

const WORDS = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve"];
const word = (n: number) => WORDS[n] ?? String(n);
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

/** "Two sites are down. One needs a look." and the quieter rest. */
export function summary(sites: Site[], offline = false): { lead: string; rest: string } {
  const n = sites.length;
  if (n === 0) return { lead: "Welcome to WP Sites HQ.", rest: "Add your first site to get started." };
  if (offline) return { lead: "This computer is offline.", rest: "Checks are paused. Your sites show what was last known." };
  // A site counts as needing a look whenever attention() flags it, as the top bar's chip does.
  const tones = sites.map((s) => { const t = siteStatus(s).tone; return t !== "danger" && attention(s) ? "warning" : t; });
  const down = tones.filter((t) => t === "danger").length;
  const look = tones.filter((t) => t === "warning").length;
  const ok = tones.filter((t) => t === "ok").length;
  const again = sites.filter((s) => siteStatus(s).label === "Checking again").length;
  const never = n - down - look - ok - again;
  const unsettled = [
    again > 0 && `${cap(word(again))} ${again === 1 ? "is" : "are"} being checked again.`,
    never > 0 && `${cap(word(never))} not checked yet.`,
  ].filter(Boolean);
  if (down === 0 && look === 0) {
    if (ok === 0) return { lead: "Checking your sites.", rest: again ? "This can take a minute." : "This takes a few seconds." };
    const all = n === 1 ? "Your one site is" : n === 2 ? "Both sites are" : `All ${word(n)} sites are`;
    return { lead: `${ok === n ? all : `${cap(word(ok))} of ${word(n)} sites ${ok === 1 ? "is" : "are"}`} healthy.`, rest: unsettled.join(" ") };
  }
  const parts = [];
  if (down) parts.push(`${cap(word(down))} ${down === 1 ? "site is" : "sites are"} down.`);
  if (look) parts.push(`${cap(word(look))} ${look === 1 ? "needs" : "need"} a look.`);
  const fine = ok > 0 && `${unsettled.length ? cap(word(ok)) : `The other ${word(ok)}`} ${ok === 1 ? "is" : "are"} fine.`;
  return { lead: parts.join(" "), rest: [fine, ...unsettled].filter(Boolean).join(" ") };
}

export function attention(s: Site): string | null {
  if (s.health === "down") return s.health_detail || "Down at the last check.";
  if (neverSignedIn(s)) return "Sign in to see its updates and work on it here.";
  if (s.sign_in_again) return "WP Sites HQ can't reach this site until you sign in again.";
  if (s.health === "warning" && !checkingAgain(s.monitor)) return s.health_detail || "Needs a look.";
  if (noTools(s)) return NO_TOOLS;
  if (s.capabilities.degraded === true) return "The Classic Monks plugin on this site is an older version. Update it to use every feature.";
  return null;
}

const DAY = 86400;
/** Days left when an end is worth a look, and when it is urgent. The core's alerts use the same (alerts.rs). */
const SOON = { certificate: [14, 3], domain: [30, 7] } as const;

/**
 * How close an end is: a tone, "12 days left" for a cell and "ends in 12 days" for a sentence. The tone is
 * by when the date was last `seen`, so while nobody answers nothing gets worse on its own.
 */
export function expiry(at: number | null, seen: number | null, kind: keyof typeof SOON, now = Date.now() / 1000) {
  if (at == null) return null;
  const [soon, very] = SOON[kind];
  const read = Math.floor((at - (seen ?? now)) / DAY);
  const days = Math.floor((at - now) / DAY);
  const n = days === 1 ? "1 day" : `${days} days`;
  const tone = read <= very ? "danger" : read <= soon ? "warning" : "ok";
  const [text, ends] =
    read < 0 ? ["Expired", "has ended"] : days < 0 ? ["Was due to end", "was due to end"] : days === 0 ? ["Expires today", "ends today"] : [`${n} left`, `ends in ${n}`];
  return { tone: tone as "ok" | "warning" | "danger", text, ends, date: day(at) };
}

const CERT: Record<string, string> = { Expired: "Visitors see a security warning.", "Was due to end": "It couldn't be read since. Check it with the host." };

/** Every certificate and domain close to its end, in the alerts' own words. */
export function endings(sites: Site[], monitors: Monitor[]) {
  const by = new Map(monitors.map((m) => [m.site_id, m]));
  return sites.flatMap((site) => {
    const m = by.get(site.id);
    if (!m) return [];
    const cert = expiry(m.cert_expires, m.cert_seen, "certificate");
    const domain = expiry(m.domain_expires, m.domain_seen, "domain");
    return [
      ...(cert && m.cert_seen != null && cert.tone !== "ok"
        ? [{ site, kind: "certificate" as const, tone: cert.tone, title: `The certificate ${cert.ends}`, body: CERT[cert.text] ?? "Free certificates usually renew by themselves before this. Check it with the host." }]
        : []),
      ...(domain && m.domain_seen != null && domain.tone !== "ok" ? [{ site, kind: "domain" as const, tone: domain.tone, title: `${m.domain} ${domain.ends}`, body: domain.text === "Was due to end" ? "Its registry hasn't answered since. Check it where the domain was bought." : "Renew it where the domain was bought." }] : []),
    ];
  });
}

/** How many rows the Overview's Needs attention list holds: each site that needs a look, each certificate and
 * domain about to end, then one row each for known vulnerabilities, AI plans and waiting updates. The sidebar shows the same number. */
export const toFix = (sites: number, ends: number, vulns: number, plans: number, updates: number, reports = 0) => sites + ends + +(vulns > 0) + +(plans > 0) + +(updates > 0) + +(reports > 0);

/** Security fixes needed: each plugin, theme or WordPress of a site is one, however many vulnerabilities it has. */
export const securityFixes = (reports: { site_id: number; vulnerabilities: { kind: string; id: string }[] }[]) =>
  new Set(reports.flatMap((r) => r.vulnerabilities.map((v) => `${r.site_id} ${v.kind} ${v.id}`))).size;

export type Kind = "WordPress" | "Plugin" | "Theme" | "Translations";
export type Row = PlanRow & { key: string; kind: Kind; name: string; active?: boolean; held?: Held | null; auto?: boolean };

/** Every update a site has waiting that no update rule holds, as plan rows. Every count comes from these. */
export const updatesOf = (s: Site, inv: SiteInventory | undefined) => offered(s, inv).filter((r) => !r.held);
/** The updates of a site that wait or are ignored. */
export const heldOf = (s: Site, inv: SiteInventory | undefined) => offered(s, inv).filter((r) => r.held);

/** Why this change would not run now, by the update rules. */
export function heldBy(change: Change, inventory: Map<number, SiteInventory> | undefined): Held | null {
  const i = inventory?.get(change.site_id)?.inventory;
  const a = change.action;
  if (!i) return null;
  if (a.do === "update_core") return i.wordpress_held ?? null;
  if (a.do === "update_plugin") return i.plugins.find((p) => p.id === a.plugin)?.held ?? null;
  if (a.do === "update_theme") return i.themes.find((t) => t.id === a.theme)?.held ?? null;
  return null;
}

/** Whether it waits for the site's update window: everything that puts another version on it (fleet.rs, in_window). */
export const inWindow = (a: Action) => /^(update_(plugin|theme|core|translations)|rollback_(plugin|theme))$/.test(a.do) || (a.do === "install_zip" && a.overwrite);

function offered(s: Site, inv: SiteInventory | undefined): Row[] {
  if (!inv || blocked(s, inv) || !inv.inventory.updates_known) return [];
  const i = inv.inventory;
  const row = (key: string, kind: Kind, name: string, action: Action, from: string | null, to: string | null, held?: Held | null, active?: boolean, auto?: boolean): Row => ({
    key: `${s.id}:${key}`,
    kind,
    name,
    site: s.name,
    icon: s.icon,
    label: kind === "Translations" ? "Update translations" : `Update ${name}${kind === "Theme" ? " theme" : ""}`,
    from,
    to,
    active,
    held,
    auto,
    change: { site_id: s.id, action },
  });
  return [
    ...(i.wordpress_update ? [row("core", "WordPress", "WordPress", { do: "update_core" }, i.wordpress, i.wordpress_update, i.wordpress_held)] : []),
    ...i.plugins
      .filter((p) => p.update)
      .map((p) => row(`p:${p.id}`, "Plugin", p.name, { do: "update_plugin", plugin: p.id }, p.version, p.update, p.held, p.active, p.auto_update === true)),
    ...i.themes
      .filter((t) => t.update)
      .map((t) => row(`t:${t.id}`, "Theme", t.name, { do: "update_theme", theme: t.id }, t.version, t.update, t.held, t.active, t.auto_update === true)),
    ...(i.translations > 0
      ? [row("tr", "Translations", "Translations", { do: "update_translations" }, null, null)]
      : []),
  ];
}

/** The plan's title for these updates, e.g. "Update WooCommerce on MC A" or "5 updates on 2 sites". */
export function planTitle(list: (PlanRow & { name: string })[]): string {
  const sites = new Set(list.map((r) => r.change.site_id)).size;
  return `${list.length === 1 ? list[0].label : `${list.length} updates`} on ${sites === 1 ? list[0].site : `${sites} sites`}`;
}


/** No site here tells its updates now: nothing may be called up to date then. */
export const noneRead = (sites: Site[], inventory: Map<number, SiteInventory>) =>
  sites.length > 0 && sites.every((s) => blocked(s, inventory.get(s.id)) || !inventory.get(s.id)!.inventory.updates_known);
