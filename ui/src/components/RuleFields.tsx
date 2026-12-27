// SPDX-License-Identifier: GPL-3.0-or-later
// How long updates wait and when they may run: the same fields in Settings and for one site.
import { useId, useState } from "react";
import "../styles/screens/rules.css";
import type { UpdateWindow } from "../api";
import { NumberInput, TimeField } from "./controls";

export const DAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

/** `wait` is as typed. */
export type RuleDraft = { wait: string; window: UpdateWindow };
export const draftOf = (wait: number, window: UpdateWindow): RuleDraft => ({ wait: String(wait), window });
const MAX_WAIT = 30;

/** Why these can't be saved yet, or null. `bad`: a time box holds something that isn't a time. */
export function draftProblem(d: RuleDraft, bad = false): string | null {
  if (bad) return "Write the time as 02:00.";
  if (!/^\d+$/.test(d.wait.trim()) || Number(d.wait) > MAX_WAIT) return `The wait is 0 to ${MAX_WAIT} days.`;
  if (d.window.on && !d.window.days.length) return "Pick at least one day.";
  if (d.window.on && d.window.from === d.window.to) return "The window has to end at another time than it starts.";
  return null;
}

const daysWords = (days: number[]) => {
  const d = [...days].sort((a, b) => a - b);
  if (d.length === 7) return "every day";
  if (d.length > 2 && d.at(-1)! - d[0] === d.length - 1) return `${DAYS[d[0] - 1]} to ${DAYS[d.at(-1)! - 1]}`;
  const names = d.map((n) => DAYS[n - 1]);
  return names.length > 1 ? `${names.slice(0, -1).join(", ")} and ${names.at(-1)}` : (names[0] ?? "never");
};

/** "New versions wait 7 days. Updates run only Monday to Friday, 02:00 to 05:00." */
export const rulesWords = (wait: number, w: UpdateWindow) =>
  `${wait ? `New versions wait ${wait === 1 ? "1 day" : `${wait} days`}.` : "New versions don't wait."} ${w.on ? `Updates run only ${daysWords(w.days)}, ${w.from} to ${w.to}.` : "Updates run at any time."}`;

type Props = { value: RuleDraft; onChange: (d: RuleDraft) => void; onBad: (bad: boolean) => void; fixes?: { on: boolean; set: (on: boolean) => void } };

export function RuleFields({ value: { wait, window: w }, onChange, onBad, fixes }: Props) {
  const id = useId();
  const [bad, setBad] = useState({ from: false, to: false });
  const set = (over: Partial<UpdateWindow>) => onChange({ wait, window: { ...w, ...over } });
  const told = (which: "from" | "to") => (is: boolean) => {
    const next = { ...bad, [which]: is };
    setBad(next);
    onBad(next.from || next.to);
  };
  const time = (which: "from" | "to", label: string) => (
    <TimeField label={label} value={w[which]} disabled={!w.on} onBad={told(which)} onChange={(t) => set({ [which]: t })} />
  );
  return (
    <div className="rulef">
      <div className="field">
        <label htmlFor={`${id}-w`}>Wait before updating</label>
        <div className="row">
          <NumberInput id={`${id}-w`} min={0} max={MAX_WAIT} aria-describedby={`${id}-wd`} value={wait} onChange={(e) => onChange({ wait: e.target.value, window: w })} />
          <span>days</span>
        </div>
        <small id={`${id}-wd`}>Counted from the day WP Sites HQ first saw a new version. 0 means don&rsquo;t wait.</small>
      </div>
      {fixes && (
        <label className="row check">
          <input type="checkbox" checked={fixes.on} onChange={(e) => fixes.set(e.target.checked)} />
          <span>Don&rsquo;t wait when it fixes a known vulnerability</span>
        </label>
      )}
      <div className="rulef-w" role="group" aria-label="Update window">
        <label className="row check">
          <input type="checkbox" checked={w.on} onChange={(e) => set({ on: e.target.checked })} />
          <span>Only update between</span>
        </label>
        <div className="row rulef-t">
          {time("from", "From")}
          <span>and</span>
          {time("to", "To")}
        </div>
        <div className="rulef-d" role="group" aria-label="Days">
          {DAYS.map((d, i) => (
            <label key={d} className="row check">
              <input
                type="checkbox"
                aria-label={d}
                disabled={!w.on}
                checked={w.days.includes(i + 1)}
                onChange={(e) => set({ days: e.target.checked ? [...w.days, i + 1].sort() : w.days.filter((x) => x !== i + 1) })}
              />
              <span aria-hidden="true">{d.slice(0, 3)}</span>
            </label>
          ))}
        </div>
        <small>
          Times are this computer&rsquo;s: {Intl.DateTimeFormat().resolvedOptions().timeZone}. It must be on, with WP Sites HQ running.
        </small>
      </div>
    </div>
  );
}
