// SPDX-License-Identifier: GPL-3.0-or-later
// Client reports made each month, in words: what a report waits for, and when the next one is made.
import type { ReportRun, ReportSchedule } from "./api";
import { day, month, startsAt } from "./format";

export const monthOf = (m: string) => month(`${m}-01`);
/** "October". */
export const monthWord = (m: string) => monthOf(m).split(" ")[0];
export const ordinal = (n: number) => `${n}${n % 100 >= 11 && n % 100 <= 13 ? "th" : (["th", "st", "nd", "rd"][n % 10] ?? "th")}`;
export const hourOf = (h: number) => `${String(h).padStart(2, "0")}:00`;

/** A person has to do something about it. */
export const needsYou = (r: ReportRun) => !r.goes && (r.state === "ready" || r.state === "failed" || r.state === "unsure");

/** One sentence for a report that isn't settled. */
export function runWords(r: ReportRun): string {
  switch (r.state) {
    case "making":
      return r.message || "Being made.";
    case "sending":
      return "Being sent.";
    case "unsure":
      return "Not sure it was sent.";
    case "failed":
      return r.report_id === null ? `Couldn't be made: ${r.message}` : `Couldn't send: ${r.message}`;
    default:
      if (r.goes) return r.message || "Goes out by itself.";
      return r.holes.length ? `Something is missing: ${r.holes[0]}` : "Ready";
  }
}

/** When a report that goes out by itself is tried again. */
export const againAt = (r: ReportRun) => (r.goes && r.state === "failed" && r.next_at ? `Next try ${startsAt(r.next_at)}.` : "");

/** "every month on the 1st, last sent 1 Dec 2026"; "" while it is off. */
export const scheduleWords = (s: ReportSchedule) => (s.on ? `every month on the ${ordinal(s.day)}, ${s.last_sent ? `last sent ${day(s.last_sent)}` : "none sent yet"}` : "");

/** The first word in braces that means nothing, as the core reads it. */
export function unknownWord(text: string): string | null {
  for (const [whole, name] of text.matchAll(/\{([^}]*)\}/g)) if (!["client", "month", "business"].includes(name)) return whole;
  return null;
}
export const filled = (text: string, s: Pick<ReportSchedule, "client" | "business">, m: string) =>
  text.replace(/\{(client|month|business)\}/g, (_, k: "client" | "month" | "business") => (k === "client" ? s.client : k === "month" ? monthOf(m) : s.business));
export const isAddress = (a: string) => /^[^\s@<>,;]+@[^\s@<>,;]+$/.test(a);
/** The core takes no more. */
export const MOST = 5;
