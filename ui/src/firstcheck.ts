// SPDX-License-Identifier: GPL-3.0-or-later
// A site's first check, for the first steps: running its three parts once, and saying what they found.
import { useEffect, useRef, useState } from "react";
import { api, type Monitor, type SecurityReport, type Site, type SiteInventory, type Tone } from "./api";
import { attention, endings, securityFixes, updatesOf } from "./fleet";
import { day, vulnSummary, vulnTitle } from "./format";
import type { Open } from "./start";

export type Read = { monitor?: Monitor; inventory?: SiteInventory; report?: SecurityReport };
export const PARTS = ["home", "updates", "security"] as const;
export type Part = (typeof PARTS)[number];
type State = "wait" | "now" | "done";

const WAIT: Record<Part, State> = { home: "wait", updates: "wait", security: "wait" };
const RUN: Record<Part, (id: number) => Promise<unknown>> = { home: (id) => api.checkMonitors(id), updates: (id) => api.refreshInventory(id), security: (id) => api.scanSecurity(id) };
const of = <T extends { site_id: number }>(all: T[], id: number) => all.find((x) => x.site_id === id);

const kept = async (id: number): Promise<Read> => {
  const [monitors, inventory, reports] = await Promise.all([api.monitors(), api.inventory(), api.security()].map((p) => p.catch(() => [])));
  return { monitor: of(monitors as Monitor[], id), inventory: of(inventory as SiteInventory[], id), report: of(reports as SecurityReport[], id) };
};
/** How often what the app's own rounds read since is picked up, while something is still missing. */
const LATER = 15_000;

/**
 * Checks a new site part by part. What was read before, as when the app was closed in the middle, is not read again.
 * It goes on while the person moves between the steps; a part that fails is tried again by the app's own rounds.
 */
export function useFirstCheck(site: Site | undefined, on: boolean) {
  const [state, setState] = useState(WAIT);
  const [read, setRead] = useState<Read>({});
  const begun = useRef<number | null>(null);
  const id = site?.id;
  useEffect(() => {
    if (!on || id === undefined || begun.current === id) return;
    begun.current = id;
    setState(WAIT);
    setRead({});
    const mine = () => begun.current === id;
    const look = async () => {
      const got = await kept(id);
      if (mine()) setRead(got);
      return got;
    };
    (async () => {
      const had = await look();
      const known: Record<Part, boolean> = { home: had.monitor?.up != null, updates: !!had.inventory, security: !!had.report };
      for (const p of PARTS) {
        if (!mine()) return;
        if (!known[p]) {
          setState((s) => ({ ...s, [p]: "now" }));
          await RUN[p](id).catch(() => {});
          await look();
        }
        if (mine()) setState((s) => ({ ...s, [p]: "done" }));
      }
    })();
  }, [id, on]);
  const over = PARTS.every((p) => state[p] === "done");
  const missing = over && (read.monitor?.up == null || !read.inventory || !read.report);
  useEffect(() => {
    if (!missing || id === undefined) return;
    const timer = setInterval(() => kept(id).then((r) => begun.current === id && setRead(r)), LATER);
    return () => clearInterval(timer);
  }, [missing, id]);
  return { state, read, over };
}

const n = (k: number, one: string, many = `${one}s`) => `${k} ${k === 1 ? one : many}`;
const list = (words: string[]) => (words.length < 2 ? words.join("") : `${words.slice(0, -1).join(", ")} and ${words[words.length - 1]}`);
const seconds = (ms: number) => `${(ms / 1000).toFixed(ms < 995 ? 2 : 1)} seconds`;
const AGAIN = "Tries again by itself";

export type Log = { tone: "done" | "warn" | "na"; rows: [string, string][] };

/** What one part of the check says once it is over. */
export function logOf(part: Part, site: Site, { monitor: m, inventory: i, report: r }: Read): Log {
  if (part === "home") {
    if (!m || m.up === null) return { tone: "warn", rows: [[m?.offline ? "This computer is offline" : "The home page didn't answer yet", AGAIN]] };
    const rows: [string, string][] = m.up ? [["Answered in", seconds(m.ms)]] : [["It didn't answer", "Down"]];
    if (m.cert_expires) rows.push(["Certificate good until", day(m.cert_expires)]);
    return { tone: m.up ? "done" : "warn", rows };
  }
  if (part === "updates") {
    if (site.mode === "basic") return { tone: "na", rows: [["Basic mode can't see updates", "Left out"]] };
    if (!i?.inventory.updates_known) return { tone: "warn", rows: [["The site didn't say what it runs", AGAIN]] };
    const { wordpress, wordpress_update, plugins, themes } = i.inventory;
    const waits = (all: { update: string | null }[]) => {
      const k = all.filter((x) => x.update).length;
      return k ? `${k} ${k === 1 ? "has" : "have"} an update` : "All up to date";
    };
    return {
      tone: "done",
      rows: [
        [`WordPress ${wordpress}`, wordpress_update ? `${wordpress_update} is out` : "Up to date"],
        [`${n(plugins.length, "plugin")} read`, waits(plugins)],
        [`${n(themes.length, "theme")} read`, waits(themes)],
      ],
    };
  }
  if (!r) return { tone: "warn", rows: [["The list of known problems didn't answer", AGAIN]] };
  const all = i ? 1 + i.inventory.plugins.length + i.inventory.themes.length : 0;
  const found = securityFixes([r]);
  const rows: [string, string][] = [[all ? `${n(Math.max(all - (r.unanswered ?? 0), 0), "version")} compared with known problems` : "Versions compared with known problems", found ? n(found, "problem") : "None"]];
  if (r.unanswered) rows.push([`No answer yet for ${r.unanswered}`, AGAIN]);
  return { tone: r.unanswered ? "warn" : "done", rows };
}

/** Where a finding's button goes: a page of the app, or one on the site. */
export type Go = { label: string; open?: Open; link?: string };
export type Finding = { tone: Tone; count?: number; title: string; text: string; go?: Go };

/** What the first check found: the most important thing leads, the rest are lines. */
export function findings(site: Site, { monitor: m, inventory: i, report: r }: Read): { lead: Finding; rows: Finding[] } {
  const basic = site.mode === "basic";
  const page = (label: string, section: Open["section"]): Go => ({ label, open: { section, site: site.id } });
  const urgent: Finding[] = [];
  const good: Finding[] = [];
  const unknown: Finding[] = [];

  if (m?.up === false) urgent.push({ tone: "danger", title: "The site is down", text: `${m.error || "The home page didn't answer."} Visitors can't see it either.`, go: page("Open Monitoring", "Monitoring") });

  const waiting = updatesOf(site, i);
  const vulns = r?.vulnerabilities ?? [];
  if (vulns.length === 1) {
    const v = vulns[0];
    const fix = v.kind === "wordpress" ? (v.todo ?? "") : v.fixed_in ? `Version ${v.fixed_in} fixes it.` : "No fix yet.";
    const here = basic && v.kind !== "wordpress";
    const what = v.kind === "wordpress" ? "" : `${vulnSummary(v.title)} `;
    urgent.push({
      tone: "danger",
      title: vulnTitle(v),
      text: `${what}${fix}${here && v.fixed_in ? " In Basic mode you update it on the site itself." : ""}`,
      go: here ? { label: v.kind === "theme" ? "Open the site's themes" : "Open the site's plugins", link: `/wp-admin/${v.kind === "theme" ? "themes" : "plugins"}.php` } : page("Open Security", "Security"),
    });
  } else if (vulns.length) {
    const names = [...new Set(vulns.map((v) => v.name))];
    const said = names.length > 3 ? [...names.slice(0, 2), `${names.length - 2} more`] : names;
    urgent.push({ tone: "danger", title: `${vulns.length} security problems`, text: `In ${list(said)}. Security shows each one and its fix.`, go: page("Open Security", "Security") });
  }

  if (m) for (const e of endings([site], [m])) urgent.push({ tone: e.tone, title: e.title, text: e.body, go: page("Open Monitoring", "Monitoring") });

  const needs = site.health === "down" ? null : attention(site);
  if (needs) urgent.push({ tone: "warning", title: "The connection needs a look", text: needs, go: page("Open in Sites", "Sites") });

  if (basic) unknown.push({ tone: "unknown", title: "Updates are not known", text: "Basic mode can't see them. The free plugin can.", go: page("Get the plugin", "Sites") });
  else if (!i?.inventory.updates_known) unknown.push({ tone: "unknown", title: "Updates are not known yet", text: "The site didn't say what it runs. The app tries again by itself." });
  else if (waiting.length) {
    const k = (kind: string) => waiting.filter((w) => w.kind === kind).length;
    const what = [k("WordPress") && "WordPress", k("Plugin") && n(k("Plugin"), "plugin"), k("Theme") && n(k("Theme"), "theme"), k("Translations") && "translations"].filter((w) => w !== 0);
    const fixed = vulns.length === 1 && !!vulns[0].fixed_in && waiting.some((w) => w.name === vulns[0].name);
    const text = list(what as string[]);
    urgent.push({
      tone: "warning",
      count: waiting.length,
      title: waiting.length === 1 ? "update waiting" : "updates waiting",
      text: `${text.charAt(0).toUpperCase()}${text.slice(1)}. ${fixed && waiting.length > 1 ? "The fix above is one of them." : "You review each change before it runs."}`,
      go: page("Open Updates", "Updates"),
    });
  } else good.push({ tone: "ok", title: "Everything is up to date", text: `WordPress ${i.inventory.wordpress}, ${n(i.inventory.plugins.length, "plugin")} and ${n(i.inventory.themes.length, "theme")}.` });

  if (!r) unknown.push({ tone: "unknown", title: "Security is not known yet", text: "The list of known problems didn't answer. The app tries again by itself." });
  else if (r.unanswered) unknown.push({ tone: "unknown", title: "Security is partly known", text: `There was no answer for ${n(r.unanswered, "thing", "things")} the site runs. The app tries again by itself.` });
  else if (!vulns.length) good.push({ tone: "ok", title: "No known security problems", text: i ? `${n(1 + i.inventory.plugins.length + i.inventory.themes.length, "version")} compared with public lists.` : "Compared with public lists." });

  if (m?.up) good.push({ tone: "ok", title: m.ms < 1500 ? "The site is up and quick" : "The site is up", text: `The home page answered in ${seconds(m.ms)}.` });
  else if (m?.up !== false) unknown.push({ tone: "unknown", title: "Not known yet if the site is up", text: "The home page didn't answer yet. The app tries again by itself." });
  if (m?.cert_expires && !urgent.some((u) => u.title.startsWith("The certificate"))) good.push({ tone: "ok", title: "The certificate is good", text: `Until ${day(m.cert_expires)}. The app tells you before it runs out.` });

  const [first, ...others] = urgent;
  if (first)
    return {
      // A count reads as part of the title when it leads: "6 updates waiting".
      lead: first.count ? { ...first, count: undefined, title: `${first.count} ${first.title}` } : first,
      rows: [...others, ...unknown, ...good],
    };
  const lead: Finding =
    unknown.length && !basic
      ? { tone: "unknown", title: "Nothing wrong so far", text: "Not everything answered yet. You hear from the app when something needs you." }
      : { tone: "ok", title: `${site.name} is in good shape`, text: "The app checked these just now and keeps checking. You hear from it when one of them changes." };
  return { lead, rows: [...unknown, ...good] };
}
