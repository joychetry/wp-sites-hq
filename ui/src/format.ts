// SPDX-License-Identifier: GPL-3.0-or-later
// Dates and times, drawn one way on every screen: "28 Oct 2026" and "09:30" (en-GB, like the rest of the
// app). Date fields show and read the same format (components/controls.tsx DateInput).

type When = number | string | Date;

const DAY = new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric" });
const TIME = new Intl.DateTimeFormat("en-GB", { hour: "2-digit", minute: "2-digit" });
const MONTH = new Intl.DateTimeFormat("en-GB", { month: "long", year: "numeric" });
const WEEKDAY = new Intl.DateTimeFormat("en-GB", { weekday: "long" });

/** Unix seconds, a Date, or a site's "2026-10-28", "2026-10-28 09:30:12", "2026-10-28T09:30" or
 * "2026-10". Site strings are read as they are written (the site's clock), never shifted. */
export function toDate(v: When | null | undefined): Date | null {
  if (v == null || v === "") return null;
  if (v instanceof Date) return Number.isNaN(v.getTime()) ? null : v;
  if (typeof v === "number") return new Date(v * 1000);
  const m = /^(\d{4})-(\d{2})(?:-(\d{2}))?(?:[ T](\d{2}):(\d{2})(?::(\d{2}))?)?/.exec(v);
  return m ? new Date(+m[1], +m[2] - 1, +(m[3] ?? 1), +(m[4] ?? 0), +(m[5] ?? 0), +(m[6] ?? 0)) : null;
}

/** "28 Oct 2026" (or the locale's order); "" when it is not a date. */
export const day = (v: When | null | undefined) => {
  const d = toDate(v);
  return d ? DAY.format(d) : "";
};

/** "09:30", on a 24-hour clock. */
export const time = (v: When | null | undefined) => {
  const d = toDate(v);
  return d ? TIME.format(d) : "";
};

/** When something starts: "tonight at 02:00", "today at 14:00", "tomorrow at 09:00", "Tuesday 02:00" or "4 Jan 2027, 02:00". */
export function startsAt(unix: number, now = new Date()): string {
  const d = new Date(unix * 1000);
  const days = Math.round((new Date(d).setHours(0, 0, 0, 0) - new Date(now).setHours(0, 0, 0, 0)) / 86_400_000);
  const at = TIME.format(d);
  const early = d.getHours() < 6;
  if (days <= 0) return `${early || d.getHours() >= 18 ? "tonight" : "today"} at ${at}`;
  // 02:00 is tonight for someone in the evening, and tomorrow night for someone up at 01:00.
  if (days === 1) return `${early && now.getHours() >= 6 ? "tonight" : "tomorrow"} at ${at}`;
  return days < 7 ? `${WEEKDAY.format(d)} ${at}` : `${DAY.format(d)}, ${at}`;
}

/** "October 2026". */
export const month = (v: When | null | undefined) => {
  const d = toDate(v);
  return d ? MONTH.format(d) : "";
};

/** "Today, 10:42", "Yesterday, 17:20", "Tomorrow, 02:00" or "26 Oct 2026, 11:15"; "" when it is not a date. */
export function dayTime(v: When | null | undefined, now = new Date()): string {
  const d = toDate(v);
  if (!d) return "";
  const days = Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(d).setHours(0, 0, 0, 0)) / 86_400_000);
  return `${days === 0 ? "Today" : days === 1 ? "Yesterday" : days === -1 ? "Tomorrow" : DAY.format(d)}, ${TIME.format(d)}`;
}

/** "28 Sept 2026 to 28 Oct 2026". */
export const range = (from: When, to: When) => `${day(from)} to ${day(to)}`;

/** "just now", "3 min ago", "2 hours ago", "yesterday", "4 days ago"; "never" for no time. */
/** A response time: "840 ms", and seconds from one second up ("4.2 s"). */
export const speed = (ms: number) => (ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`);

/** Site names in the order people number them: "Shop 2" before "Shop 10". */
export const byName = (a: { name: string }, b: { name: string }) => a.name.localeCompare(b.name, undefined, { numeric: true });

export function ago(unix: number | null, now = Date.now() / 1000): string {
  if (unix == null) return "never";
  const s = Math.max(0, now - unix);
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return Math.floor(s / 3600) === 1 ? "1 hour ago" : `${Math.floor(s / 3600)} hours ago`;
  const d = Math.floor(s / 86400);
  return d === 1 ? "yesterday" : `${d} days ago`;
}

// What a vulnerability feed title ("WooCommerce < 10.3.0 - Authenticated (Shop Manager+) Stored Cross-Site
// Scripting via ...") means, in plain words. The raw title stays behind "Show the details".
const HARM: [RegExp, string][] = [
  [/cross[- ]site request forgery|csrf/i, "Someone could trick a signed-in user into making changes."],
  [/cross[- ]site scripting|xss/i, "Someone could add harmful code that runs in visitors' or admins' browsers."],
  [/sql injection/i, "Someone could read or change the site's database."],
  [/remote code execution|code injection|\brce\b|object injection/i, "Someone could run their own code on the server."],
  [/privilege escalation/i, "A user could give themselves more rights than their role allows."],
  [/authentication bypass/i, "Someone could get in without signing in properly."],
  [/file (upload|deletion|read|download|inclusion)|path traversal|directory traversal/i, "Someone could read, add or remove files on the server."],
  [/missing authori[sz]ation|access control|insecure direct object/i, "Users could do what their role should not allow."],
  [/information (disclosure|exposure)|sensitive (data|information)/i, "Private information could be shown to people who should not see it."],
  [/open redirect/i, "Visitors could be sent on to another site."],
  [/denial of service|\bdos\b/i, "Someone could make the site stop answering."],
  [/server[- ]side request forgery|ssrf/i, "Someone could make the server send requests for them."],
];

/** The harm in one plain sentence, and who could do it. */
export function vulnSummary(title: string): string {
  const harm = HARM.find(([re]) => re.test(title))?.[1] ?? "A known security problem in this version.";
  const who = /unauthenticated/i.test(title) ? " No account is needed." : /\bauthenticated\b|[a-z]\+/i.test(title) ? " It needs a signed-in account." : "";
  return harm + who;
}

/** "WordPress 7.1.3 has 46 known vulnerabilities", as the alerts say it. */
export const vulnTitle = (v: { name: string; installed: string; count?: number }): string =>
  `${v.name} ${v.installed} has ${(v.count ?? 1) === 1 ? "a known vulnerability" : `${v.count} known vulnerabilities`}`;

/** A post status in words. */
export const STATUS_LABEL: Record<string, string> = {
  publish: "Published",
  draft: "Draft",
  pending: "Pending review",
  private: "Private",
  future: "Scheduled",
  trash: "In the trash",
};
/** Sizes as WordPress writes them (1 MB = 1024 KB), so "64 MB" here is the site's own "64 MB". */
export const fileSize = (n: number) => (n >= 2 ** 30 ? `${+(n / 2 ** 30).toFixed(1)} GB` : n >= 2 ** 20 ? `${+(n / 2 ** 20).toFixed(1)} MB` : n >= 1024 ? `${Math.round(n / 1024)} KB` : `${n} bytes`);
