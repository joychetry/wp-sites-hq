// SPDX-License-Identifier: GPL-3.0-or-later
// Every change goes the same way (plan 5.7): choose what changes on which site,
// review it, then watch it run, site by site.
import { useEffect, useMemo, useRef, useState } from "react";
import { api, isQueued, oldPlugin, useBackups, useJob, type BackupFirst, type Backups, type Change, type JobItem, type Site, type SiteInventory } from "../api";
import { backedUpFirst, lastGood, noted } from "../backups";
import { FIRST } from "./BackupFolder";
import { Select } from "./controls";
import { toast } from "./feedback";
import { Button, Details, Glyph, type GlyphName } from "./ui";
import { LeaveAsk, Sheet } from "./Sheet";
import { SiteTile } from "./SiteTile";
import { ChangeTile } from "./PkgTile";
import { heldBy, inWindow, planTitle } from "../fleet";
import { startsAt } from "../format";
import { HeldPill } from "./Held";
import { JobPictures, PicturesLine } from "./Pictures";

/** One change as the plan shows it, before the core has it. Name, icon and note are for the pick list. */
export type PlanRow = {
  change: Change;
  site: string;
  label: string;
  from?: string | null;
  to?: string | null;
  name?: string;
  icon?: string | null;
  note?: string;
};

/** `onBack` reopens the form the rows came from (Install, a rollback's version list), from the Review step.
 *  `start: "run"`: the form before it was the review (a product change), so it runs at once and shows the result. */
export type SheetState =
  | { title: string; rows: PlanRow[]; start: "plan" | "confirm" | "run"; danger?: boolean; onBack?: () => void; backLabel?: string; intro?: string }
  | { title: string; jobId: number };

type Step = "plan" | "confirm" | "progress";
const STEPS: [Step, string][] = [
  ["plan", "Pick"],
  ["confirm", "Review"],
  ["progress", "Run"],
];

const STATE_ICON: Record<JobItem["state"], GlyphName> = { waiting: "clock", running: "loader", done: "check-circle", failed: "x-circle", rolled_back: "undo", skipped: "minus-circle" };
const STATE_WORD: Record<JobItem["state"], string> = { waiting: "Waiting", running: "Running", done: "Done", failed: "Failed", rolled_back: "Rolled back", skipped: "Not run" };
const STATE_TONE: Record<JobItem["state"], string> = { waiting: "", running: "", done: "ok", failed: "danger", rolled_back: "warning", skipped: "" };

/** Machine text from the site (a PHP error) that a person shouldn't have to read first. */
const RAW = /PHP (Fatal|Parse) error|Uncaught |Stack trace| on line \d+/;

/** The error itself, up to its line number, with the colon or bracket that brings it in. */
const PHP_ERROR = /(:| \()\s*(\[[^\]]*\] )?PHP (Fatal|Parse) error.*?( on line \d+|\.php:\d+)\)?(?=[.,; ]|$)/g;

/** The message without its raw machine text: what broke, what is installed and what to do stay in view. */
export function plainReason(i: Pick<JobItem, "state" | "message">): string {
  const plain = i.message.replace(PHP_ERROR, "").trim();
  if (!RAW.test(plain)) return /[.!?]$/.test(plain) ? plain : `${plain}.`;
  if (i.state !== "rolled_back") return "The change failed on the site with an error.";
  const v = /^Rolled back to (\S+)\.(\s|$)/.exec(i.message)?.[1];
  return v ? `Rolled back to ${v} because the update broke the site.` : "Rolled back because the update broke the site.";
}

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** "1 change done, 1 failed", and never a leading zero: "1 change was rolled back". */
export function outcome(done: number, failed: number, back: number, skipped = 0): string {
  const parts = [done > 0 && `${plural(done, "change")} done`, failed > 0 && `${failed} failed`, back > 0 && `${back} rolled back`, skipped > 0 && `${skipped} not run`].filter(Boolean) as string[];
  if (done === 0) {
    const were = (n: number) => `${plural(n, "change")} ${n === 1 ? "was" : "were"}`;
    parts[0] = failed > 0 ? `${plural(failed, "change")} failed` : back > 0 ? `${were(back)} rolled back` : `${were(skipped)} not run`;
  }
  return parts.join(", ");
}

/** Indexes of rows, by site, in the order the sites first appear. */
function bySiteOf(rows: PlanRow[], keep: (i: number) => boolean = () => true): [string, number[]][] {
  const m = new Map<string, number[]>();
  rows.forEach((r, i) => keep(i) && m.set(r.site, [...(m.get(r.site) ?? []), i]));
  return [...m];
}

export function Versions({ from, to }: { from?: string | null; to?: string | null }) {
  if (!from && !to) return null;
  return (
    <span className="mono vers">
      {from ?? "not known"}
      {to && (
        <>
          {" "}
          <span aria-hidden="true">→</span>
          <span className="sr-only">to</span> {to}
        </>
      )}
    </span>
  );
}

const UPDATES = ["update_plugin", "update_theme", "update_core"];
const PUTS_BACK = [...UPDATES, "rollback_plugin", "rollback_theme"];

/** What is checked around these updates: "Each site's home page and 2 more pages are checked before and after." */
export function checksLine(sites: Site[]): string {
  const with_ = sites.filter((s) => s.check_pages.length > 0);
  if (with_.length === 0) return `Only ${sites.length === 1 ? "the home page is" : "home pages are"} checked. Add a shop or checkout page under Sites.`;
  const n = with_[0].check_pages.length;
  if (with_.length === sites.length && with_.every((s) => s.check_pages.length === n))
    return `${sites.length === 1 ? "The" : "Each site's"} home page and ${plural(n, "more page")} are checked before and after.`;
  return `Each site's home page is checked before and after, and the pages you added on ${with_.length} of ${sites.length} sites.`;
}

type First = { data: Backups | null; first: BackupFirst; setFirst: (f: BackupFirst) => void };

/** Puts new code on the site. */
const isUpdate = ({ change: { action: a } }: PlanRow) => UPDATES.includes(a.do) || (a.do === "install_zip" && !!a.overwrite);

/** Which sites are backed up before their updates, and the choice for this once. */
export function BackupLine({ on, data, first, setFirst }: First & { on: Site[] }) {
  const can = on.filter((s) => s.mode !== "basic");
  if (!data || can.length === 0) return null;
  const will = backedUpFirst(can, data, first);
  const none = can.filter((s) => !data.backups.some((b) => b.site_id === s.id) && !will.includes(s));
  const best = can.flatMap((s) => lastGood(data.backups.filter((b) => b.site_id === s.id)) ?? []);
  const note = best.some(noted) ? (best.length === 1 ? ", with a note" : ", some with a note") : "";
  return (
    <div className="jobbackup">
      <Glyph name="history" />
      <div>
        <p role="status">
          {will.length === 0
            ? first === "never"
              ? "No site is backed up first."
              : none.length === can.length
                ? `${can.length === 1 ? `${can[0].name} has` : "These sites have"} no backups, so none is made first.`
                : `${can.length === 1 ? `${can[0].name} has` : "The sites you back up have"} a complete backup of the last 24 hours${note}.`
            : `${will.length === 1 ? `${will[0].name} is` : `${will.length} sites are`} backed up first. If that fails, ${will.length === 1 ? "it isn't" : "that site isn't"} updated.`}
        </p>
        <label className="row">
          <span>Back up first</span>
          <Select aria-label="Back up first" className="sm" value={first} onChange={(e) => setFirst(e.target.value as BackupFirst)}>
            {FIRST.map(([v, words]) => (
              <option key={v} value={v}>
                {v === "never" ? "Not this time" : words}
              </option>
            ))}
          </Select>
        </label>
      </div>
    </div>
  );
}

/** Under the review's list: what is checked, and what can't be put back. */
function Checks({ rows, sites, onShowOld, backup, shots }: { rows: PlanRow[]; sites: Site[]; onShowOld?: () => void; backup: First; shots: Parameters<typeof PicturesLine>[0] }) {
  const updates = rows.filter(isUpdate);
  const on = sites.filter((s) => updates.some((r) => r.change.site_id === s.id));
  if (on.length === 0) return null;
  const old = on.filter((s) => oldPlugin(s) && updates.some((r) => r.change.site_id === s.id && r.change.action.do !== "update_core"));
  return (
    <div className="jobchecks">
      <BackupLine on={on} {...backup} />
      <p>
        <Glyph name="shield" />
        <span>{checksLine(on)}</span>
      </p>
      <PicturesLine {...shots} />
      {rows.some((r) => r.change.action.do === "update_core") && (
        <p>
          <Glyph name="info" />
          <span>WordPress can't be put back by this app. Have a backup before you update it.</span>
        </p>
      )}
      {old.length > 0 && (
        <p className="warning">
          <Glyph name="alert" />
          <span>
            {old.length === 1 ? `${old[0].name} runs` : `${old.length} sites run`} an older plugin version, so an update that breaks a page there may not be put back. Update the plugin on {old.length === 1 ? "it" : "them"} first.{" "}
            {onShowOld && (
              <button type="button" className="link" onClick={onShowOld}>
                Show {old.length === 1 ? "this site" : "these sites"}
              </button>
            )}
          </span>
        </p>
      )}
    </div>
  );
}

type Props = {
  state: SheetState;
  /** Which of these updates a rule holds now: they are shown apart and never sent. */
  inventory?: Map<number, SiteInventory>;
  /** For what the review says is checked on each site. */
  sites?: Site[];
  /** Opens Sites on the ones that run an older plugin. */
  onShowOld?: () => void;
  onClose: () => void;
  /** Back from Review to the form the rows came from; the sheet closes first. Wins over `state.onBack`. */
  onBack?: () => void;
  /** The back button's words after the arrow, e.g. "Back to the form". */
  backLabel?: string;
};

/** Updates a rule holds: named, with the reason, and out of the way of what runs. */
function OnHold({ rows }: { rows: (PlanRow & { held: NonNullable<ReturnType<typeof heldBy>> })[] }) {
  if (rows.length === 0) return null;
  return (
    <section className="jobheld" aria-label="On hold">
      <h3 className="named">On hold, so not changed</h3>
      <ul>
        {rows.map((r, i) => (
          <li key={i}>
            <span className="named">
              <ChangeTile action={r.change.action} name={r.name} size="xs" />
              <span>
                {r.label} on {r.site}
                {r.held.note && <small>{r.held.note}</small>}
              </span>
            </span>
            <HeldPill held={r.held} />
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The stepper: numbered rings joined by hairlines; done ones carry a tick. A change with nothing to pick has no Pick step. */
function Steps({ step, pick, over }: { step: Step; pick: boolean; over?: boolean }) {
  const list = pick ? STEPS : STEPS.slice(1);
  const at = over ? list.length : list.findIndex(([s]) => s === step);
  return (
    <ol className="jobsteps" aria-label="Steps">
      {list.map(([s, label], n) => (
        <li key={s} className={n < at ? "done" : undefined} aria-current={s === step && !over ? "step" : undefined}>
          <i aria-hidden="true">{n < at ? <Glyph name="check" /> : n + 1}</i>
          <span>{label}</span>
          {n < at && <span className="sr-only">, done</span>}
        </li>
      ))}
    </ol>
  );
}

export function JobSheet({ state, inventory, sites = [], onShowOld, onClose, onBack: backProp, backLabel: labelProp }: Props) {
  const fromPlan = "rows" in state;
  const onBack = backProp ?? (fromPlan ? state.onBack : undefined);
  const backLabel = labelProp ?? (fromPlan ? state.backLabel : undefined) ?? "Back";
  const asked = fromPlan ? state.rows : [];
  // Read live: a rule added while this is open takes its update out.
  const held = asked.flatMap((r) => { const h = heldBy(r.change, inventory); return h ? [{ ...r, held: h }] : []; });
  const isHeld = (i: number) => !!heldBy(asked[i].change, inventory);
  const rows = asked;
  // When each site's update window opens; a site that can start now isn't in it.
  const [opens, setOpens] = useState<Record<string, number>>({});
  const timed = asked.some((r) => inWindow(r.change.action));
  useEffect(() => {
    if (timed) api.rules().then((r) => setOpens(r?.opens ?? {}), () => {});
  }, [timed]);
  const [step, setStep] = useState<Step>(fromPlan ? (state.start === "run" ? "confirm" : state.start) : "progress");
  const [picked, setPicked] = useState<Set<number>>(() => new Set(rows.map((_, i) => i)));
  const [jobId, setJobId] = useState<number | null>(fromPlan ? null : state.jobId);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [leaving, setLeaving] = useState(false);
  const { data: backups } = useBackups();
  const [first, setFirst] = useState<BackupFirst | null>(null);
  // Null: as Settings says.
  const [shots, setShots] = useState<boolean | null>(null);
  const chosen = rows.filter((_, i) => picked.has(i) && !isHeld(i));
  const bySite = useMemo(() => bySiteOf(rows, (i) => !isHeld(i)), [rows, inventory]);
  // One change of a site that has to wait makes the site's others wait, so their order stays.
  const later = new Map(chosen.flatMap((r) => (inWindow(r.change.action) && opens[r.change.site_id] ? [[r.change.site_id, opens[r.change.site_id]] as const] : [])));
  const queued = chosen.filter((r) => later.has(r.change.site_id)).length;
  const times = new Set(later.values());
  const siteCount = new Set(chosen.map((r) => r.change.site_id)).size;
  const danger = fromPlan && state.danger;
  // A title made from these rows (Updates) follows the ticks; any other title stays as given.
  const named = rows.filter((_, i) => !isHeld(i)) as (PlanRow & { name: string })[];
  const title = chosen.length && state.title === planTitle(named) ? planTitle(chosen as typeof named) : state.title;

  const toggle = (ids: number[], on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      ids.forEach((i) => (on ? next.add(i) : next.delete(i)));
      return next;
    });

  const start = async (changes: Change[], title: string, backup?: BackupFirst, pictures?: boolean) => {
    setBusy(true);
    setError(null);
    try {
      const job = await api.startJob(title, changes, backup, pictures);
      setJobId(job.id);
      setStep("progress");
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };

  // Pick is a step here only when this sheet has a Pick list, or a form before it to go back to.
  // A job that arrives ready-made (an AI plan, a one-site change run at once) had nothing picked: no Pick step.
  const pick = fromPlan && (state.start === "plan" || !!onBack);
  const runNow = fromPlan && state.start === "run";
  // Once, when the sheet opens (the ref keeps a second effect run in development from starting a second job).
  const ran = useRef(false);
  useEffect(() => {
    if (!runNow || ran.current) return;
    ran.current = true;
    start(rows.map((r) => r.change), state.title).catch(() => {});
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  // Until the job exists there is nothing to show; a failure to start falls back to the review with its error.
  if (runNow && jobId == null && !error) return null;

  if (step === "progress" && jobId != null) {
    // A new job (a retry) mounts a new sheet, so focus moves into it and Esc still works.
    return <Progress key={jobId} jobId={jobId} title={state.title} pick={pick} sites={sites} inventory={inventory} onClose={onClose} onRetry={start} />;
  }

  const back = fromPlan && state.start === "plan" ? "Back" : backLabel;
  const updates = chosen.length > 0 && chosen.every((r) => /^update_(plugin|theme|core|translations)$/.test(r.change.action.do));
  const confirmLabel = queued
    ? queued < chosen.length
      ? `${updates ? "Update" : "Run"} ${chosen.length - queued} now, queue ${queued}`
      : `Queue ${queued}${times.size === 1 ? ` for ${startsAt([...times][0])}` : " for their update windows"}`
    : chosen.length === 1
      ? chosen[0].label
      : updates
        ? `Update ${chosen.length} now`
        : `Make these ${chosen.length} changes`;
  const nothing = chosen.length === 0 && held.length > 0 && held.length === asked.length;
  return (
    <>
    <Sheet
      fit
      title={title}
      steps={<Steps step={step} pick={pick} />}
      intro={
        nothing
          ? `Nothing to run. ${held.length === 1 ? "The change is" : `All ${held.length} changes are`} on hold.`
          : step === "plan"
          ? "Clear anything that should stay as it is. Nothing changes until you confirm."
          : fromPlan && state.intro
            ? state.intro
            : queued
            ? "Outside your update window. Queued changes start by themselves when it opens, if this computer is on and WP Sites HQ is running."
            : chosen.length === 1
            ? "This runs on the site as soon as you confirm."
            : siteCount === 1
              ? `${plural(chosen.length, "change")} on ${chosen[0].site}. They run one after another.`
              : `${plural(chosen.length, "change")} on ${plural(siteCount, "site")}. Each site's changes run one after another. Sites run side by side.`
      }
      // The form is still open under this: Esc goes back to it with everything typed.
      onClose={backProp ? () => (onClose(), backProp()) : onClose}
      footer={
        <>
          {step === "confirm" && fromPlan && (state.start === "plan" || onBack) && (
            <Button
              back
              onClick={() => {
                if (state.start === "plan") return setStep("plan");
                onClose();
                onBack!();
              }}
            >
              {back}
            </Button>
          )}
          <span className="grow" role="status">
            {step === "plan" && `${chosen.length} selected`}
          </span>
          {/* The form under this holds what was typed, and closing throws it away. */}
          <Button onClick={backProp ? () => setLeaving(true) : onClose}>Close without changes</Button>
          {step === "plan" ? (
            <Button kind="primary" arrow disabled={chosen.length === 0} onClick={() => setStep("confirm")}>
              {chosen.length === 0 ? "Review the changes" : chosen.length === 1 ? "Review the change" : `Review ${chosen.length} changes`}
            </Button>
          ) : (
            <Button
              kind={danger ? "danger" : "primary"}
              arrow={!danger}
              disabled={busy || chosen.length === 0}
              onClick={() => start(chosen.map((r) => r.change), title, first ?? undefined, shots ?? undefined)}
            >
              {busy ? "Starting" : nothing ? "Nothing to run" : confirmLabel}
            </Button>
          )}
        </>
      }
    >
      {error && (
        <p className="callout danger" role="alert">
          <Glyph name="alert" />
          <span>{error}</span>
        </p>
      )}
      {step === "plan" ? (
        <>
        <div className="jobpick">
          {bySite.map(([site, ids]) => {
            const all = ids.every((i) => picked.has(i));
            const first = rows[ids[0]];
            return (
              <section key={site} aria-label={site}>
                {/* The whole line toggles, like a label; the box is the keyboard's way in. */}
                <div className="jobpick-site" onClick={() => toggle(ids, !all)}>
                  <button
                    type="button"
                    className="box"
                    role="checkbox"
                    aria-checked={all ? true : ids.some((i) => picked.has(i)) ? "mixed" : false}
                    aria-label={`Every change on ${site}`}
                  />
                  <SiteTile site={{ id: first.change.site_id, name: site, icon: first.icon }} size="sm" />
                  <b>Every change on {site}</b>
                  <small>{ids.length}</small>
                </div>
                <ul>
                  {ids.map((i) => {
                    const r = rows[i];
                    return (
                      <li key={i} onClick={() => toggle([i], !picked.has(i))}>
                        <button type="button" className="box" role="checkbox" aria-checked={picked.has(i)} aria-label={`${r.label} on ${site}`} />
                        <ChangeTile action={r.change.action} name={r.name} size="xs" />
                        <span>{r.name ?? r.label}</span>
                        <small>
                          <Versions from={r.from && r.to ? r.from : null} to={r.from ? r.to : null} />
                          {r.from && r.to && r.note && " · "}
                          {r.note}
                        </small>
                      </li>
                    );
                  })}
                </ul>
              </section>
            );
          })}
        </div>
        <OnHold rows={held} />
        </>
      ) : (
        <div className="jobreview">
          {bySiteOf(rows, (i) => picked.has(i) && !isHeld(i)).map(([site, ids]) => (
            <section key={site} aria-label={`On ${site}`}>
              {/* A site's name keeps its own case, so no uppercase label here. */}
              <h3 className="named">
                <SiteTile site={{ id: rows[ids[0]].change.site_id, name: site, icon: rows[ids[0]].icon }} size="sm" />
                On {site}
                {later.has(rows[ids[0]].change.site_id) && <small className="jobnote">Starts {startsAt(later.get(rows[ids[0]].change.site_id)!)}</small>}
              </h3>
              <ul>
                {ids.map((i) => (
                  <li key={i}>
                    <span className="named">
                      <ChangeTile action={rows[i].change.action} name={rows[i].name} size="xs" />
                      <span>
                        {rows[i].label}
                        {rows[i].note && <small className="jobnote">{rows[i].note}</small>}
                      </span>
                    </span>
                    <Versions from={rows[i].from} to={rows[i].to} />
                  </li>
                ))}
              </ul>
            </section>
          ))}
          <OnHold rows={held} />
          <Checks rows={chosen} sites={sites} onShowOld={onShowOld} backup={{ data: backups, first: first ?? backups?.first ?? "day", setFirst }} shots={{ on: shots, set: setShots }} />
        </div>
      )}
    </Sheet>
    {leaving && <LeaveAsk onStay={() => setLeaving(false)} onLeave={onClose} />}
    </>
  );
}

type ProgressProps = {
  jobId: number;
  title: string;
  pick: boolean;
  sites: Site[];
  inventory?: Map<number, SiteInventory>;
  onClose: () => void;
  onRetry: (changes: Change[], title: string, backup?: BackupFirst) => void;
};

function Progress({ jobId, title, pick, sites, inventory, onClose, onRetry }: ProgressProps) {
  const job = useJob(jobId);
  const items = job?.items ?? [];
  const finished = items.filter((i) => i.state !== "waiting" && i.state !== "running").length;
  const failed = items.filter((i) => i.state === "failed");
  // Not offered again: trying would break the site again.
  const back = items.filter((i) => i.state === "rolled_back").length;
  const skipped = items.filter((i) => i.state === "skipped").length;
  const notDone = [failed.length && `${failed.length} failed`, back && `${back} rolled back`, skipped && `${skipped} not run`].filter(Boolean).join(", ");
  const over = job?.finished_at != null;
  const queued = items.filter(isQueued);
  const at = queued.length ? startsAt(Math.min(...queued.map((i) => i.queued_for!))) : "";
  // Nothing runs until the window opens.
  const idle = queued.length > 0 && !items.some((i) => i.state === "running" || (i.state === "waiting" && !isQueued(i)));
  const [asking, setAsking] = useState(false);
  const [without, setWithout] = useState(false);
  const [busy, setBusy] = useState(false);
  const act = async (what: () => Promise<unknown>) => {
    setBusy(true);
    await what().catch((e) => toast(String(e), { tone: "danger" }));
    setBusy(false);
    setAsking(false);
  };
  const where = new Set(queued.map((i) => i.site_id)).size;
  // An update that is installed but broke a page can't be tried again; its row has the way out.
  const again = failed.filter((i) => i.site_id != null && !i.landed);
  const retry = over && again.length > 0;
  // Their backup failed, so they never ran. A person may do without one.
  const bare = over ? items.filter((i) => i.no_backup && i.site_id != null) : [];
  const summary = !job
    ? "Starting"
    : over
      ? notDone
        ? `Finished. ${outcome(items.length - failed.length - back - skipped, failed.length, back, skipped)}.`
        : items.length === 1
          ? "Finished. The change is done."
          : `Finished. All ${items.length} changes done.`
      : idle
        ? `Queued for ${at}. ${finished ? `${finished} of ${items.length} finished${notDone ? `, ${notDone}` : ""}. ` : ""}It starts by itself if this computer is on and WP Sites HQ is running.`
        : `${finished} of ${items.length} finished${notDone ? `, ${notDone}` : ""}. You can close this panel; it keeps running.`;
  const count = (s: JobItem["state"]) => items.filter((i) => i.state === s).length;
  // The meter's parts, in order; running and waiting both sit on the empty track.
  const parts = (
    [
      ["done", count("done"), "done"],
      ["failed", failed.length, "failed"],
      ["rolled_back", back, "rolled back"],
      ["skipped", skipped, "not run"],
      ["waiting", count("running"), "running"],
      ["waiting", count("waiting") - queued.length, "waiting"],
      ["queued", queued.length, "queued"],
    ] as const
  ).filter(([, n]) => n > 0);
  return (
    <Sheet
      fit
      title={over ? title : `${title}: ${idle ? "queued" : "running"}`}
      intro={<span role="status">{summary}</span>}
      steps={<Steps step="progress" pick={pick} over={over} />}
      onClose={onClose}
      footer={
        <>
          <span className="grow" />
          <Button kind={over && !retry && !bare.length ? "primary" : undefined} onClick={onClose}>
            {over ? "Close" : "Hide this panel"}
          </Button>
          {queued.length > 0 && !over && (
            <>
              <Button disabled={busy} onClick={() => act(() => api.cancelJob(jobId))}>
                {queued.length === items.length ? "Cancel" : `Cancel the ${queued.length} queued`}
              </Button>
              <Button kind="primary" disabled={busy} onClick={() => setAsking(true)}>
                Run now
              </Button>
            </>
          )}
          {bare.length > 0 && (
            <>
              <Button onClick={() => setWithout(true)}>Run without a backup</Button>
              <Button kind={retry ? undefined : "primary"} arrow onClick={() => onRetry(bare.map((i) => ({ site_id: i.site_id!, action: i.action })), `Try again: ${title}`)}>
                Back up and try again
              </Button>
            </>
          )}
          {retry && (
            <Button arrow
              kind="primary"
              onClick={() =>
                onRetry(
                  again.map((i) => ({ site_id: i.site_id!, action: i.action })),
                  `Try again: ${title}`,
                )
              }
            >
              {again.length < failed.length
                ? `Try ${again.length} of the ${failed.length} failed changes again`
                : failed.length === 1
                  ? "Try the failed change again"
                  : `Try the ${failed.length} failed changes again`}
              <Glyph name="refresh" />
            </Button>
          )}
        </>
      }
    >
      <div className="jobmeter-head" aria-hidden="true">
        <b>
          {finished} of {items.length} finished
        </b>
      </div>
      <div
        className="jobmeter"
        role="progressbar"
        aria-label="Changes finished"
        aria-valuemin={0}
        aria-valuemax={items.length || 1}
        aria-valuenow={finished}
        aria-valuetext={`${finished} of ${items.length} finished${parts.length ? `: ${parts.map(([, n, w]) => `${n} ${w}`).join(", ")}` : ""}`}
      >
        {parts.map(([cls, n, w]) => (
          <i key={w} className={cls} style={{ flexGrow: n }} />
        ))}
      </div>
      {/* The key in words, so colour is never the only way to read the meter. The bar's valuetext says the same. */}
      <p className="jobmeter-key" aria-hidden="true">
        {parts.map(([cls, n, w]) => (
          <span key={w}>
            <i className={cls} />
            {n} {w}
          </span>
        ))}
      </p>
      <ul className="jobprog">
        {items.map((i) => {
          const raw = (i.state === "failed" || i.state === "rolled_back") && RAW.test(i.message);
          const say =
            i.state === "done"
              ? [i.to_version && `now ${i.to_version}`, i.message !== "Done." && i.message]
              : i.state === "failed" || i.state === "rolled_back" || i.state === "skipped"
                ? [raw ? plainReason(i) : i.message]
                : [(i.state === "running" || i.state === "waiting") && i.message, i.held && `Won't run: ${i.held.reason}`, i.from_version && i.to_version && `${i.from_version} → ${i.to_version}`];
          return (
            <li key={i.id} className={i.state}>
              <Glyph name={STATE_ICON[i.state]} />
              <span className="named">
                <ChangeTile action={i.action} size="sm" />
                <span>
                  <b>{i.label}</b>
                  <small>
                    {[i.site_name, ...say].filter(Boolean).map((t, k) => (
                      <span key={k}>{t}</span>
                    ))}
                  </small>
                  {raw && (
                    <Details>
                      <p className="jobraw">{i.message}</p>
                    </Details>
                  )}
                  {i.state === "failed" && i.site_id != null && PUTS_BACK.includes(i.action.do) && (
                    <span className="jobacts">
                      {i.blamed && over && (
                        <Button
                          small
                          onClick={() =>
                            onRetry([{ site_id: i.site_id!, action: { do: "deactivate_plugin", plugin: i.blamed!.plugin } }], `Turn off ${i.blamed!.name} on ${i.site_name}`)
                          }
                        >
                          Turn off {i.blamed.name}
                          <Glyph name="power" />
                        </Button>
                      )}
                      <Button small onClick={() => api.open(i.site_id!).catch((e) => toast(String(e), { tone: "danger" }))}>
                        Open the site
                        <Glyph name="external" />
                      </Button>
                    </span>
                  )}
                </span>
              </span>
              <span className={`meta ${STATE_TONE[i.state]}`}>{isQueued(i) ? `Queued for ${startsAt(i.queued_for!)}` : STATE_WORD[i.state]}</span>
            </li>
          );
        })}
      </ul>
      {job && <JobPictures job={job} sites={sites} inventory={inventory} onRun={onRetry} />}
      {without && (
        <Sheet
          dialog
          title="Run without a backup?"
          onClose={() => setWithout(false)}
          footer={
            <>
              <Button onClick={() => setWithout(false)}>Don&rsquo;t run it</Button>
              <Button kind="danger" onClick={() => onRetry(bare.map((i) => ({ site_id: i.site_id!, action: i.action })), title, "never")}>
                Run without a backup
              </Button>
            </>
          }
        >
          <p>
            {plural(bare.length, "change")} on {plural(new Set(bare.map((i) => i.site_id)).size, "site")} will run with no fresh backup. A plugin or theme that breaks the site is put back; WordPress itself and changes to the database are not.
          </p>
        </Sheet>
      )}
      {asking && queued.length > 0 && (
        <Sheet
          dialog
          title="Run now?"
          onClose={() => setAsking(false)}
          footer={
            <>
              <Button onClick={() => setAsking(false)}>Keep it queued</Button>
              <Button kind="primary" arrow disabled={busy} onClick={() => act(() => api.runJobNow(jobId))}>
                Run now
              </Button>
            </>
          }
        >
          <p>
            Run on {plural(where, "site")} now, outside your update window?
          </p>
        </Sheet>
      )}
    </Sheet>
  );
}
