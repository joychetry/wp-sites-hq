// SPDX-License-Identifier: GPL-3.0-or-later
// What the Backups page, a site's panel and Settings say about backups, in one place.
import type { Backup, BackupBusy, BackupFirst, BackupKeep, BackupPlan, Backups, Site, Tone } from "./api";
import { day, time, toDate } from "./format";

/** Said by the core while it waits (crates/core/src/backup/run.rs). */
export const OFFLINE_BACKUPS = "This computer is offline. Backups go on when it's back.";
export const RESTORE_LATER = "Restoring comes with the next update.";
export const NEEDS_PLUGIN = "Backups need the WP Sites HQ plugin on the site.";

/** One site's backups, newest first. A removed site has no `site`, only what its backups say of it. */
export type SiteBackups = { key: string; site: Site | null; name: string; url: string; all: Backup[]; busy: BackupBusy | null };

/** It has something to open, check and delete. */
export const finished = (b: Backup) => b.state === "complete" || b.state === "incomplete";
/** All of it was read back since it was made, and not only what was new in it. */
export const readWhole = (b: Backup) => b.checked_at != null && b.ended_at != null && b.checked_at >= b.ended_at;
/** The newest one that would bring the site back whole. */
export const lastGood = (all: Backup[]) => all.find((b) => b.state === "complete" && !b.damaged) ?? null;

/** Every site, then the removed ones that still have backups here. */
export function bySite(sites: Site[], b: Backups, removed: boolean): SiteBackups[] {
  const rows: SiteBackups[] = sites.map((s) => ({
    key: `s${s.id}`,
    site: s,
    name: s.name,
    url: s.url,
    all: b.backups.filter((x) => x.site_id === s.id),
    busy: b.busy.find((x) => x.site_id === s.id) ?? null,
  }));
  if (!removed) return rows;
  const gone = new Map<string, Backup[]>();
  for (const x of b.backups) if (x.site_id == null) gone.set(x.site_url, [...(gone.get(x.site_url) ?? []), x]);
  for (const [url, all] of gone) rows.push({ key: `r${url}`, site: null, name: all[0].site_name, url, all, busy: b.busy.find((x) => all.some((y) => y.id === x.id)) ?? null });
  return rows;
}

/** Bytes a site's backups take on this computer. */
export const onDisk = (all: Backup[], b: Backups) => [...new Set(all.map((x) => x.folder))].reduce((n, f) => n + (b.used[f] ?? 0), 0);

export const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
export const clock = (hour: number) => `${String(hour).padStart(2, "0")}:00`;
/** "Every day at 02:00", "Mondays at 02:00". */
export const planWords = (p: BackupPlan | undefined) => (!p || p.every === "off" ? "Off" : `${p.every === "day" ? "Every day" : `${WEEKDAYS[p.weekday - 1]}s`} at ${clock(p.hour)}`);

const n = (k: number, one: string) => `${k} ${one}${k === 1 ? "" : "s"}`;
export const keepWords = (k: BackupKeep) =>
  `All of the last ${n(k.days, "day")}${k.weeks ? `, then one a week for ${n(k.weeks, "week")}` : ""}${k.months ? `${k.weeks ? " and" : ", then"} one a month for ${n(k.months, "month")}` : ""}`;

/** The sites a job backs up before it updates them, as the core decides it (fleet.rs, back_up_first). */
export function backedUpFirst(sites: Site[], b: Backups | null, first: BackupFirst, now = Date.now() / 1000): Site[] {
  if (!b || first === "never") return [];
  return sites.filter((s) => {
    if (s.mode === "basic") return false;
    if (first === "always") return true;
    const mine = b.backups.filter((x) => x.site_id === s.id && finished(x));
    const fresh = mine.some((x) => x.state === "complete" && !x.damaged && !x.odd_clock && x.started_at >= now - 86400);
    return !fresh && (mine.length > 0 || b.plans.some((p) => p.site_id === s.id));
  });
}

/** "Tuesday 14:10" within a week, else "4 Jan 2027, 02:00"; "today at 14:10" today. */
export function when(unix: number, now = new Date()): string {
  const d = toDate(unix)!;
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86_400_000);
  if (days <= 0) return `today at ${time(d)}`;
  if (days === 1) return `yesterday at ${time(d)}`;
  return days < 7 ? `${new Intl.DateTimeFormat("en-GB", { weekday: "long" }).format(d)} at ${time(d)}` : `${day(d)}, ${time(d)}`;
}

export type Said = { tone: Tone | "info"; word: string; detail: string };

/** A finished, stopped or failed backup in a word, and one line more. */
export function said(b: Backup, all: Backup[]): Said {
  if (b.damaged) return { tone: "danger", word: "Not complete", detail: "Parts of it can't be read back from the disk." };
  if (b.state === "failed") {
    const good = lastGood(all);
    return { tone: "danger", word: "Failed", detail: [b.message, good && `The backup from ${when(good.started_at)} is still good.`].filter(Boolean).join(" ") };
  }
  if (b.state === "stopped" || b.state === "running") return { tone: "unknown", word: "Stopped", detail: "It goes on where it was." };
  if (b.state === "incomplete") {
    const bad = b.notes.find((n) => n.level === "bad");
    return { tone: "danger", word: "Not complete", detail: bad ? `${bad.title}: ${bad.names.slice(0, 2).join(", ")}${bad.names.length + bad.more > 2 ? ` and ${bad.names.length + bad.more - 2} more` : ""}.` : "" };
  }
  const miss = b.notes.filter((n) => n.level === "miss");
  // A check that couldn't be done leaves its reason here.
  if (b.message) return { tone: "warning", word: "Not checked", detail: b.message };
  if (miss.length) return { tone: "info", word: "Complete, with a note", detail: miss.map((n) => n.title).join(". ") + "." };
  if (b.checked_at == null || b.ended_at == null) return { tone: "info", word: "Complete", detail: "Not read back on this computer yet. Choose Check to do that." };
  if (readWhole(b)) return { tone: "ok", word: "Checked", detail: `All of it read back ${when(b.checked_at)}.` };
  return { tone: "ok", word: "Complete", detail: `Its new part was read back ${when(b.ended_at)}, the older parts ${when(b.checked_at)}.` };
}

/** What runs now: the word for the pill, a line more, and how far in percent when that is known. */
export function running(b: BackupBusy): { word: string; detail: string; pct: number | null } {
  const pct = b.total > 0 ? Math.min(99, Math.floor((b.done / b.total) * 100)) : null;
  const n = pct == null ? "" : ` ${pct}%`;
  if (b.stopping) return { word: "Stopping", detail: "", pct };
  if (b.message) return { word: "Waiting", detail: b.message, pct };
  switch (b.doing) {
    case "waiting":
    case "start":
      return { word: "Starting", detail: "", pct: null };
    case "list":
      return { word: "Running", detail: b.done ? `Listing the files: ${b.done.toLocaleString("en")} so far` : "Listing the files", pct: null };
    case "files":
      return { word: `Running${n}`, detail: "Copying files", pct };
    case "rows":
      return { word: `Running${n}`, detail: "Copying the database", pct };
    case "again":
      return { word: "Running", detail: "Copying files that changed meanwhile", pct: null };
    case "save":
      return { word: `Running${n}`, detail: "Reading it back from the disk", pct };
    case "check":
      return { word: `Checking${n}`, detail: "Reading it back from the disk", pct };
    case "move":
      return { word: `Moving${n}`, detail: "Copying the backups to the other folder and reading them back", pct };
  }
}
