// SPDX-License-Identifier: GPL-3.0-or-later
// What the Backups page, a site's panel and Settings say about backups, in one place.
import type { Backup, BackupBusy, BackupFirst, BackupKeep, BackupPlan, Backups, Gained, LeaveOut, LeftOut, Restore, Site, Tone } from "./api";
import { day, fileSize, time, toDate } from "./format";

/** Said by the core while it waits (crates/core/src/backup/run.rs). */
export const OFFLINE_BACKUPS = "This computer is offline. Backups go on when it's back.";
/** How the core's note begins about what the lists left out of a backup (crates/core/src/backup/notes.rs). */
export const LEFT_BY_LISTS = "Left out by your lists";
export const NEEDS_PLUGIN = "Backups need the WP Sites HQ plugin on the site.";

/** One site's backups, newest first. A removed site has no `site`, only what its backups say of it. */
export type SiteBackups = { key: string; site: Site | null; name: string; url: string; all: Backup[]; busy: BackupBusy | null };

/** It has something to open, check and delete. */
export const finished = (b: Backup) => b.state === "complete" || b.state === "incomplete";
/** All of it was read back since it was made, and not only what was new in it. */
export const readWhole = (b: Backup) => b.checked_at != null && b.ended_at != null && b.checked_at >= b.ended_at;
/** The newest one that would bring the site back whole. */
export const lastGood = (all: Backup[]) => all.find((b) => b.state === "complete" && !b.damaged) ?? null;

/** Whole, but something isn't in it: "Complete, with a note". */
export const noted = (b: Backup) => b.notes.some((x) => x.level === "miss");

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
export const onDisk = (all: Backup[], b: Pick<Backups, "used">) => [...new Set(all.map((x) => x.folder))].reduce((n, f) => n + (b.used[f] ?? 0), 0);

export const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
export const clock = (hour: number) => `${String(hour).padStart(2, "0")}:00`;
/** "Every day at 02:00", "Mondays at 02:00". */
export const planWords = (p: BackupPlan | undefined) => (!p || p.every === "off" ? "Off" : `${p.every === "day" ? "Every day" : `${WEEKDAYS[p.weekday - 1]}s`} at ${clock(p.hour)}`);

const n = (k: number, one: string, many = `${one}s`) => `${k.toLocaleString("en")} ${k === 1 ? one : many}`;
export const keepWords = (k: BackupKeep) =>
  `All of the last ${n(k.days, "day")}${k.weeks ? `, then one a week for ${n(k.weeks, "week")}` : ""}${k.months ? `${k.weeks ? " and" : ", then"} one a month for ${n(k.months, "month")}` : ""}`;

/** "312 files, 1.2 GB" */
export const filesOf = (files: number, bytes: number) => `${n(files, "file")}, ${fileSize(bytes)}`;

/** The lists that count for this site. */
export const listsOf = (b: Pick<Backups, "leave_out" | "leave_out_of">, site?: number): LeaveOut => (site == null ? undefined : b.leave_out_of[site]) ?? b.leave_out;
export const sameLists = (a: LeaveOut, b: LeaveOut) => JSON.stringify([a.types, a.folders]) === JSON.stringify([b.types, b.folders]);

/** A folder of the lists to read: its name as far as it can be shown, without line breaks or tricks with the writing direction. */
export function folderName(entry: string): string {
  let name = entry;
  if (entry.startsWith("b64:"))
    try {
      name = new TextDecoder().decode(Uint8Array.from(atob(entry.slice(4)), (c) => c.charCodeAt(0)));
    } catch {
      // Not what it says it is, so it is its own name.
    }
  return name.replace(/[\p{Cc}\u200e\u200f\u202a-\u202e\u2066-\u2069]/gu, " ");
}

/** Said beside a folder without which a backup isn't one of the whole site. */
export function notWhole(entry: string): string {
  const at = folderName(entry).toLowerCase();
  if (at === "wp-content/uploads") return "Pictures and other uploads are in here. A backup without them isn't a full copy of the site.";
  const of = at.match(/^wp-content\/(plugins|mu-plugins|themes)\/./)?.[1];
  return of ? `This belongs to a ${of === "themes" ? "theme" : "plugin"}. A backup without it isn't a full copy of the site.` : "";
}

/** Before a restore: which of the files the lists left out aren't there to stay. `late`: when that will be known. */
export function goneWords({ files, gone, gone_bytes }: LeftOut, late: string): string {
  if (gone == null) return `${files === 1 ? "If it is still on the site, it stays where it is. If not, it won't come back." : "Those that are still on the site stay where they are. The others won't come back."} ${late}`;
  if (files === 1) return gone ? "It isn't on the site any more, so it won't come back." : "It is still on the site and stays where it is.";
  if (!gone) return "All of them are still on the site and stay where they are.";
  if (gone === files) return "None of them is on the site any more, so none will come back.";
  return `${gone.toLocaleString("en")} of them (${fileSize(gone_bytes ?? 0)}) ${gone === 1 ? "isn't" : "aren't"} on the site any more and won't come back. The others stay where they are.`;
}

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

const MIN = 60;
const HOUR = 3600;
const DAY = 24 * HOUR;
const ROUND = [1, 2, 3, 5, 10, 15, 20, 30, 45].map((x) => x * MIN).concat([1, 2, 3, 4, 6, 8, 12, 18].map((x) => x * HOUR), [1, 2, 3, 5, 7, 10, 14].map((x) => x * DAY));
/** The nearest round time, and its number and unit. */
function round(s: number): [number, string] {
  const r = ROUND.reduce((a, b) => (Math.abs(Math.log(b / s)) < Math.abs(Math.log(a / s)) ? b : a));
  return r < HOUR ? [r / MIN, "minute"] : r < DAY ? [r / HOUR, "hour"] : [r / DAY, "day"];
}
/** A guess as wide as it is: "About 1 to 3 hours", "About 45 minutes to 2 hours", "Up to 5 minutes". */
export function between(least: number, most: number): string {
  const [b, unit] = round(Math.max(most, MIN));
  if (least < MIN) return `Up to ${n(b, unit)}`;
  const [a, small] = round(least);
  if (small !== unit) return `About ${n(a, small)} to ${n(b, unit)}`;
  return a === b ? `About ${n(b, unit)}` : `About ${a} to ${n(b, unit)}`;
}

/** "about 40 minutes left", in steps coarse enough not to jump. */
export function leftWords(s: number): string {
  if (s < MIN) return "less than a minute left";
  if (s < 4.5 * MIN) return "a few minutes left";
  if (s < 52 * MIN) return `about ${n(Math.max(5, Math.round(s / MIN / 5) * 5), "minute")} left`;
  if (s < 75 * MIN) return "about 1 hour left";
  if (s < 105 * MIN) return "about an hour and a half left";
  return `about ${n(Math.round(s / HOUR), "hour")} left`;
}

const BIG = 20 * 1024 ** 3;
/** What runs now: the word for the pill, a line more, and how far in percent when that is known. */
export function running(b: BackupBusy): { word: string; detail: string; pct: number | null } {
  const pct = b.total > 0 ? Math.min(99, Math.floor((b.done / b.total) * 100)) : null;
  const at = pct == null ? "" : ` ${pct}%`;
  if (b.stopping) return { word: "Stopping", detail: "", pct };
  if (b.message) return { word: "Waiting", detail: b.message, pct };
  const left = b.left == null ? "" : `, ${leftWords(b.left)}`;
  switch (b.doing) {
    case "waiting":
    case "start":
      return { word: "Starting", detail: "", pct: null };
    case "list":
      return { word: "Running", detail: b.done ? `Listing the files: ${b.done.toLocaleString("en")} so far` : "Listing the files", pct: null };
    case "files":
      return { word: `Running${at}`, detail: `Copying files${left || (b.total > BIG ? ". This is a big site." : "")}`, pct };
    case "rows":
      return { word: `Running${at}`, detail: `Copying the database${left}`, pct };
    case "again":
      return { word: "Running", detail: `Copying files that changed meanwhile${left}`, pct: null };
    case "save":
      // The percentage starts over here.
      return { word: `Reading back${at}`, detail: `The last part: reading it back from the disk${left}`, pct };
    case "check":
      return { word: `Checking${at}`, detail: "Reading it back from the disk", pct };
    case "move":
      return { word: `Moving${at}`, detail: "Copying the backups to the other folder and reading them back", pct };
  }
}

const BEFORE_SWITCH = ["begin", "look", "compare", "send", "load"];
/** The site is as it was. */
export const untouched = (r: Restore) => BEFORE_SWITCH.includes(r.step);
export const openRestore = (all: Restore[] | null, site: number | undefined) => all?.find((r) => r.site_id === site && r.ended_at == null);

/** "3 orders, 12 comments, 1 user and 2 changed posts, pages or media files", or "" for nothing. The changed ones come last: they have a comma of their own. */
export function gainedWords(g: Gained): string {
  const all = [
    g.orders && n(g.orders, "order"),
    g.comments && n(g.comments, "comment"),
    g.posts && n(g.posts, "new post or page", "new posts or pages"),
    g.media && n(g.media, "new media file"),
    g.users && n(g.users, "user"),
    g.changed && n(g.changed, "changed post, page or media file", "changed posts, pages or media files"),
  ].filter(Boolean) as string[];
  return all.length > 1 ? `${all.slice(0, -1).join(", ")} and ${all[all.length - 1]}` : (all[0] ?? "");
}

const NOT_CLEARED = "The site's object cache couldn't be cleared, so people who were removed may still get in, and old settings may come back. Clear the object cache in the site's caching plugin, or ask your host to.";
/** Before a restore of the database: the switch waits ten seconds for requests that are still running, not for longer ones. */
export const LET_FINISH = "Let imports and updates on the site finish first. One that is still running at the switch can write old settings into the restored site, such as which plugins are active.";
/** For every site that was just switched. Not a warning: nobody can know from here whether anything keeps its pages. */
export const KEPT_PAGES = "If your host or a CDN keeps copies of pages, visitors may see older ones for a while. You can clear those there.";

/** Folders that stayed for what is in them, but lost a file that may have kept visitors out. Each name keeps its own writing direction. */
export function openWords(folders: string[]): string {
  if (!folders.length) return "";
  const names = folders.slice(0, 3).map((f) => `\u2068${folderName(f)}\u2069`);
  if (folders.length > 3) names.push(`${(folders.length - 3).toLocaleString("en")} more`);
  const last = names.pop();
  return `Files in ${names.length ? `${names.join(", ")} and ` : ""}${last} may be open to everybody now.`;
}

/** Where a restore is, for the strip, the list and its dialog. */
export function restoreSaid(r: Restore): { tone: Tone | "info"; title: string; detail: string; pct: number | null } {
  const b = r.busy;
  const name = r.site_name;
  // Files alone change nothing of what an object cache holds.
  const not = r.cache === "failed" && r.what !== "files" ? NOT_CLEARED : "";
  const gone = r.left_out?.gone;
  const lost = gone ? `${n(gone, "file")} (${fileSize(r.left_out!.gone_bytes ?? 0)}) didn't come back: the backup leaves ${gone === 1 ? "it" : "them"} out, and ${gone === 1 ? "it wasn't" : "they weren't"} on the site any more.` : "";
  // Its dialog names them and says what to do.
  const open = r.open_folders.length > 1 ? `Files in ${n(r.open_folders.length, "folder")} may be open to everybody now.` : openWords(r.open_folders);
  const words = (...all: string[]) => all.filter(Boolean).join(" ");
  const pct = b && b.total > 0 ? Math.min(99, Math.floor((b.done / b.total) * 100)) : null;
  if (b || r.state === "running") {
    const back = r.step === "undo" || (r.step === "discard" && r.switched_at != null);
    const title = back ? `Putting ${name} back as it was.` : r.step === "keep" ? `Keeping the restored ${name}.` : r.step === "discard" ? `Discarding the restore of ${name}.` : `Restoring ${name}.`;
    const detail = b?.message || (untouched(r) ? (r.hand ? "Nothing on the site is changed yet." : "Your site is still running normally.") : r.step === "switch" || r.step === "undo" ? "Visitors see a short maintenance page." : r.step === "check" ? "The site is back. Its home page is being checked." : "What isn't needed any more is deleted from the site.");
    return { tone: "info", title, detail, pct };
  }
  switch (r.state) {
    case "ready": {
      const end = r.well ? `You can undo it until ${until(r.until)}.` : "It stays open until you keep it or undo it. What was there before takes room on the site until then.";
      return { tone: r.message || not || open ? "warning" : "ok", title: `${name} is restored. Have a look at it.`, detail: words(r.message, not, open, lost, end), pct: null };
    }
    case "stopped": {
      const why = r.message ? `${r.message} ` : "";
      if (untouched(r)) return { tone: "warning", title: `The restore of ${name} stopped.`, detail: `${why}The site is as it was${r.hand ? "" : ", and visitors noticed nothing"}.`, pct: null };
      if (r.step === "switch") return { tone: "danger", title: `The restore of ${name} stopped halfway.`, detail: `${why}Visitors may see a maintenance page. Finish it, or put everything back.`, pct: null };
      if (r.step === "undo") return { tone: "danger", title: `Putting ${name} back stopped halfway.`, detail: `${why}Visitors may see a maintenance page. Continue, and it goes on where it was.`, pct: null };
      return { tone: "warning", title: `The restore of ${name} isn't finished.`, detail: why + (r.step === "check" ? "The site is restored, but it wasn't checked yet." : "The site itself is done. Continue, to delete what isn't needed any more."), pct: null };
    }
    case "waiting": {
      const [title, detail] = {
        "": [`The restore of ${name} waits for you.`, ""],
        upload: [`The restore of ${name} waits for its file.`, "Save it, put it into the site's folder and say so."],
        confirm: [`The restore of ${name} waits for you.`, "Look at what it found on the site, and say whether to go on. Nothing is changed yet."],
        login: [`The restore of ${name} needs the password of the database.`, "Type it again to go on."],
      }[r.waits];
      return { tone: "warning", title, detail: r.message || detail, pct: null };
    }
    case "kept":
      return { tone: r.message || not || open ? "warning" : "ok", title: `${name} stays as it was restored.`, detail: words(r.message, not, open, lost), pct: null };
    case "undone":
      return { tone: r.message || not ? "warning" : "ok", title: `${name} is back as it was before the restore.`, detail: words(r.message, not, KEPT_PAGES), pct: null };
    case "discarded":
      return { tone: r.message ? "warning" : "ok", title: `The restore of ${name} was discarded. The site is as it was.`, detail: r.message, pct: null };
    default:
      return { tone: "danger", title: `${name} wasn't restored.`, detail: r.message, pct: null };
  }
}

/** "14:10 today", "14:10 tomorrow". */
export function until(unix: number, now = new Date()): string {
  const d = toDate(unix)!;
  const same = new Date(now).setHours(0, 0, 0, 0) === new Date(d).setHours(0, 0, 0, 0);
  return `${time(d)} ${same ? "today" : "tomorrow"}`;
}
