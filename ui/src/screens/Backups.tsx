// SPDX-License-Identifier: GPL-3.0-or-later
// Backups: every site's files and database on this computer, encrypted. Made, checked and deleted here;
// nothing outside this window can.
import "../styles/screens/backups.css";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, noTools, useBackups, useRestores, type Backup, type BackupLook, type BackupNote, type BackupPlan, type Backups as All, type Restore, type Site } from "../api";
import { between, bySite, clock, filesOf, finished, folderName, keepWords, lastGood, LEFT_BY_LISTS, listsOf, NEEDS_PLUGIN, noted, OFFLINE_BACKUPS, onDisk, openRestore, planWords, readWhole, restoreSaid, running, said, sameLists, WEEKDAYS, when, type SiteBackups } from "../backups";
import { AskToDelete, OpenBackupFolder } from "../components/BackupFolder";
import { LeaveOut, LeftNames, LeftRows, ZipHint } from "../components/LeaveOut";
import { Select } from "../components/controls";
import { Empty, Progress, Skeleton, toast } from "../components/feedback";
import { Page } from "../components/page";
import { RecoveryKey, RecoveryKeySheet } from "../components/RecoveryKey";
import { RestoreBackup } from "../components/Restore";
import { Sheet } from "../components/Sheet";
import { SiteTile } from "../components/SiteTile";
import { AddSiteButton, Button, Glyph, Status } from "../components/ui";
import { byName, dayTime, fileSize } from "../format";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });
const host = (url: string) => url.replace(/^https?:\/\//, "").replace(/\/$/, "");
const plural = (n: number, one: string, many = `${one}s`) => `${n.toLocaleString("en")} ${n === 1 ? one : many}`;
const DAY = 86400;

/** Why this site can't be backed up now, or null. */
const blocked = (s: Site | null) =>
  !s ? "Removed from WP Sites HQ." : s.mode === "basic" ? NEEDS_PLUGIN : s.sign_in_again || noTools(s) ? "Sign in to this site again, on Sites, to back it up." : null;

type Props = {
  sites: Site[];
  /** No group is picked in the bar, so removed sites are listed too. */
  everySite?: boolean;
  /** Opens with this site's backups. */
  open?: number;
  onAdd: () => void;
};

export function Backups({ sites, everySite = true, open, onAdd }: Props) {
  const { data, error, reload } = useBackups();
  const restores = useRestores().data;
  const [restoring, setRestoring] = useState<{ backup: Backup; site: Site | null } | null>(null);
  const [first, setFirst] = useState<{ site: Site | null } | null>(null);
  const [opened, setOpened] = useState<string | null>(open == null ? null : `s${open}`);
  const [key, setKey] = useState(false);
  const [other, setOther] = useState(false);

  if (!data) {
    return (
      <Page className="bk">
        <section className="card">
          {error ? (
            <Empty alert title="The backups didn't load" action={<Button onClick={reload}>Try again</Button>}>
              <p>{error}</p>
            </Empty>
          ) : (
            <Skeleton label="Reading the backups" />
          )}
        </section>
      </Page>
    );
  }
  const rows = bySite([...sites].sort(byName), data, everySite);
  const can = rows.filter((r) => !blocked(r.site)).map((r) => r.site!);
  const sheet = rows.find((r) => r.key === opened);
  const start = async (s: Site) => {
    // The first one says what it holds, where it goes and how to open it without this computer.
    if (!data.backups.some((b) => b.site_id === s.id)) return setFirst({ site: s });
    try {
      await api.backupStart(s.id);
    } catch (e) {
      fail(e);
    }
  };
  const chooseFolder = () => api.backupChooseFolder().then((ok) => ok && toast("Backups go to this folder now."), fail);

  return (
    <Page className="bk">
      {data.backups.length === 0 ? (
        <section className="card">
          <Empty
            picture="inbox"
            title={sites.length ? "No backups yet" : "No sites yet"}
            action={
              !sites.length ? (
                <AddSiteButton onClick={onAdd} />
              ) : (
                <Button kind="primary" disc="plus" disabled={!can.length} onClick={() => setFirst({ site: can.length === 1 ? can[0] : null })}>
                  Back up a site
                </Button>
              )
            }
          >
            <p>WP Sites HQ copies files and the database to this computer, encrypted. Nothing goes to us.</p>
            <p>
              Do you have backups from another computer?{" "}
              <button type="button" className="link" onClick={() => setOther(true)}>
                Open a backup folder
              </button>
            </p>
            {sites.length > 0 && !can.length && <p>{sites.every((s) => s.mode === "basic") ? NEEDS_PLUGIN : "Sign in to a site again, on Sites, to back it up."}</p>}
          </Empty>
        </section>
      ) : (
        <>
          <Callouts data={data} onKey={() => setKey(true)} onFolder={chooseFolder} onRetry={reload} />
          <Stats rows={rows} data={data} />
          <section className="card" aria-label="Every site's backups">
            <table className="t" aria-label="Backups" aria-describedby="backups-legend">
              <colgroup>
                <col className="c-fill" />
                <col className="c-text" />
                <col className="c-num" />
                <col className="c-wide" />
                <col className="c-act-lg" />
              </colgroup>
              <thead>
                <tr>
                  <th scope="col">Site</th>
                  <th scope="col">Last backup</th>
                  <th scope="col">Size</th>
                  <th scope="col">Status</th>
                  <th scope="col" className="act">
                    <span className="sr-only">Actions</span>
                  </th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => (
                  <Row key={r.key} row={r} restore={openRestore(restores, r.site?.id)} plan={data.plans.find((p) => p.site_id === r.site?.id)} ready={data.ready && !moves(data)} onStart={start} onOpen={() => setOpened(r.key)} />
                ))}
              </tbody>
            </table>
            <p className="card-foot legend-foot" id="backups-legend">
              <span>
                <b>Checked</b> means everything in the backup was read back from the disk. <b>Complete</b> means nothing is missing, and what was new in it was read back when it was made. <b>With a note</b> means something isn&rsquo;t in it, such as what your lists leave out. Size is the site&rsquo;s, before it is packed. Backups run while WP Sites HQ is open or in the tray. One that was missed is made once, when it is back.
              </span>
            </p>
          </section>
        </>
      )}
      {first && <FirstBackup site={first.site} sites={can} data={data} onChoose={chooseFolder} onClose={() => setFirst(null)} />}
      {sheet && !restoring && (
        <OneSite row={sheet} data={data} restore={openRestore(restores, sheet.site?.id)} onStart={start} onRestore={(backup) => setRestoring({ backup, site: sheet.site })} onClose={() => setOpened(null)} />
      )}
      {restoring && <RestoreBackup backup={restoring.backup} site={restoring.site} onClose={() => setRestoring(null)} />}
      {key && <RecoveryKeySheet saved={data.key_saved_at != null} onClose={() => setKey(false)} />}
      {other && <OpenBackupFolder onClose={() => setOther(false)} />}
    </Page>
  );
}

/** The folder itself is on its way to another place, and nothing else is done meanwhile. */
const moves = (d: All) => d.busy.some((b) => b.doing === "move");

function Callouts({ data, onKey, onFolder, onRetry }: { data: All; onKey: () => void; onFolder: () => void; onRetry: () => void }) {
  const offline = data.busy.some((b) => b.message === OFFLINE_BACKUPS);
  const move = data.busy.find((b) => b.doing === "move");
  const at = move && running(move);
  return (
    <>
      {move && at && (
        <section className="card bk-now" aria-label="Moving the backups">
          <div>
            <b role="status">{at.word.replace(/ \d+%$/, "")}</b>
            <span className="dim-2">{at.detail}. The old folder is used until all of it is there.</span>
            <Button small disabled={move.stopping} onClick={() => api.backupStop(move.id).catch(fail)}>
              Stop
            </Button>
          </div>
          <Progress label="Move" value={at.pct ?? 0} max={100} />
        </section>
      )}
      {!move && data.message && (
        <div className="callout danger" role="alert">
          <Glyph name="alert" />
          <span>
            <b>The backups weren&rsquo;t moved.</b> {data.message}
          </span>
        </div>
      )}
      {!data.ready && (
        <div className="callout danger bk-gone" role="alert">
          <Glyph name="folder" />
          <span>
            <b>The backup folder isn&rsquo;t there:</b> <span className="mono">{data.folder}</span>. Connect the disk or choose another folder. Nothing was deleted.
          </span>
          <span className="row">
            <Button small onClick={onRetry}>
              Look again
            </Button>
            <Button small onClick={onFolder}>
              Choose another folder
            </Button>
          </span>
        </div>
      )}
      {offline && (
        <div className="callout">
          <Glyph name="unplug" />
          <span role="status">
            <b>This computer is offline.</b> Backups go on when it&rsquo;s back.
          </span>
        </div>
      )}
      {data.has_key && data.key_saved_at == null && (
        <div className="callout warning with-act">
          <Glyph name="lock" />
          <span>
            <b>If this computer is lost, only the recovery key opens your backups.</b> You haven&rsquo;t saved it yet.
          </span>
          <Button small kind="primary" onClick={onKey}>
            Save the recovery key
          </Button>
        </div>
      )}
    </>
  );
}

function Stats({ rows, data }: { rows: SiteBackups[]; data: All }) {
  const mine = rows.filter((r) => r.site);
  const best = mine.flatMap((r) => lastGood(r.all) ?? []);
  const good = best.length;
  const notes = best.filter(noted).length;
  const since = Date.now() / 1000 - DAY;
  const lately = rows.flatMap((r) => r.all).filter((b) => (b.ended_at ?? 0) > since);
  const done = lately.filter((b) => b.state === "complete").length;
  const bad = lately.filter((b) => b.state === "failed" || b.state === "incomplete").length;
  const runs = data.busy.filter((b) => b.doing !== "move").length;
  const used = Object.values(data.used).reduce((a, b) => a + b, 0);
  return (
    <section className="stats bk-stats" aria-label="Your backups at a glance">
      <div className="stat">
        <h2 className="label">Sites backed up</h2>
        <p className="stat-n">
          <strong>{good}</strong> of {mine.length}
        </p>
        <p className="stat-note">
          {good === mine.length ? "Every site has a complete backup." : `${plural(mine.length - good, "site")} without a complete backup.`}
          {notes > 0 && ` ${notes === 1 ? "1 backup has" : `${notes} backups have`} a note.`}
        </p>
      </div>
      <div className="stat">
        <h2 className="label">Last 24 hours</h2>
        <p className="stat-n">
          <strong>{done}</strong> done{bad > 0 && `, ${bad} failed`}
        </p>
        <p className="stat-note">{runs ? `${runs} running now.` : "None running now."}</p>
      </div>
      <div className="stat">
        <h2 className="label">Space used</h2>
        <p className="stat-n">
          <strong>{data.ready ? fileSize(used) : "Not known"}</strong>
        </p>
        <p className="stat-note">{data.ready && data.free != null ? `${fileSize(data.free)} free in ${data.folder}` : data.folder}</p>
      </div>
    </section>
  );
}

/** What runs, or how the newest backup ended. The full line is in its tip. */
function State({ row, restore }: { row: SiteBackups; restore?: Restore }) {
  const newest = row.all[0];
  if (restore) {
    const r = restoreSaid(restore);
    return (
      <>
        <Status pill tone={r.tone === "info" ? "unknown" : r.tone}>
          {r.tone === "info" ? "Restoring" : restore.state === "ready" ? "Restored" : "Restore not finished"}
        </Status>
        <span className="sub cut" data-tip={r.detail}>
          {r.detail}
        </span>
      </>
    );
  }
  if (row.busy) {
    const r = running(row.busy);
    return (
      <>
        <Status pill tone="unknown">
          {r.word}
        </Status>
        <span className={row.busy.left == null ? "sub cut" : "sub"} data-tip={r.detail || undefined}>
          {r.detail}
        </span>
      </>
    );
  }
  if (!newest) {
    return (
      <Status pill tone="unknown">
        No backup yet
      </Status>
    );
  }
  const s = said(newest, row.all);
  return (
    <>
      <Status pill tone={s.tone}>
        {s.word}
      </Status>
      {s.detail && (
        <span className={s.tone === "danger" ? "sub reason danger" : "sub cut"} data-tip={s.detail}>
          {s.detail}
        </span>
      )}
    </>
  );
}

/** "Back up now", or what goes on from the last try. */
const startWord = (all: Backup[]) => (all[0]?.state === "failed" ? "Try again" : all[0]?.state === "stopped" ? "Continue" : "Back up now");

function Row({ row: r, restore, plan, ready, onStart, onOpen }: { row: SiteBackups; restore?: Restore; plan?: BackupPlan; ready: boolean; onStart: (s: Site) => void; onOpen: () => void }) {
  const why = blocked(r.site);
  const last = r.all.find(finished);
  const word = startWord(r.all);
  const check = r.busy?.doing === "check";
  return (
    <tr className={why && !r.all.length ? "bk-off" : undefined}>
      <td>
        <span className="site" data-tip={`${r.name}, ${host(r.url)}`}>
          {r.site && <SiteTile site={r.site} />}
          <span>
            <b>{r.name}</b>
            <small>{r.site ? host(r.url) : "Removed, its backups are still here"}</small>
          </span>
        </span>
      </td>
      <td>
        {last ? dayTime(last.started_at) : <span className="dim">None</span>}
        {r.site && !(why && !plan) && <span className="sub">{plan ? planWords(plan) : "No schedule"}</span>}
      </td>
      <td>{last ? fileSize(last.bytes) : <span className="dim">Not known</span>}</td>
      <td>{why && !r.all.length ? <span className="dim">{why}</span> : <State row={r} restore={restore} />}</td>
      <td className="act">
        <span className="row nowrap">
          {r.busy ? (
            <Button small disabled={r.busy.stopping} aria-label={`Stop ${check ? "checking" : "backing up"} ${r.name}`} onClick={() => api.backupStop(r.busy!.id).catch(fail)}>
              Stop
            </Button>
          ) : (
            !why && (
              <Button small disabled={!ready || !!restore} aria-label={`${word}: ${r.name}`} onClick={() => onStart(r.site!)}>
                {word}
              </Button>
            )
          )}
          {(r.all.length > 0 || (r.site && !why)) && (
            <Button small arrow aria-label={`Open the backups of ${r.name}`} onClick={onOpen}>
              Open
            </Button>
          )}
        </span>
      </td>
    </tr>
  );
}

/** What isn't in a backup, the worst first. `names`: under what the lists left out, a way to the files. */
function Notes({ notes, names }: { notes: BackupNote[]; names?: ReactNode }) {
  if (!notes.length) return <p className="dim-2">Nothing was left out.</p>;
  const tone = { bad: "danger", miss: "warning", info: "info" } as const;
  return (
    <ul className="bk-notes">
      {notes.map((n) => (
        <li key={n.title + n.why}>
          <Status tone={tone[n.level]}>
            <b>{n.title}</b>
          </Status>
          <p>{n.why}</p>
          {n.title.startsWith(LEFT_BY_LISTS) ? (
            <>
              <ul className="mono names">
                {n.names.map((x) => (
                  <li key={x}>
                    <bdi>{x}</bdi>
                  </li>
                ))}
                {n.more > 0 && <li>and {n.more.toLocaleString("en")} more</li>}
              </ul>
              {names}
            </>
          ) : n.names.length > 0 && (
            <p className="mono names">
              {n.names.slice(0, 8).join(", ")}
              {n.names.length + n.more > Math.min(8, n.names.length) && ` and ${(n.names.length + n.more - Math.min(8, n.names.length)).toLocaleString("en")} more`}
            </p>
          )}
        </li>
      ))}
    </ul>
  );
}

const WHY = { you: "You started it", schedule: "On its schedule", update: "Before an update" };

type OneSiteProps = { row: SiteBackups; data: All; restore?: Restore; onStart: (s: Site) => void; onRestore: (b: Backup) => void; onClose: () => void };

function OneSite({ row: r, data, restore, onStart, onRestore, onClose }: OneSiteProps) {
  const why = blocked(r.site);
  const list = useRef<HTMLUListElement>(null);
  // The row that was deleted takes its button with it: focus goes to the one in its place.
  const left = useRef<number | null>(null);
  useEffect(() => {
    if (left.current == null) return;
    const items = list.current?.children ?? [];
    items[Math.min(left.current, items.length - 1)]?.querySelector<HTMLElement>("button")?.focus();
    left.current = null;
  }, [r.all.length]);
  const now = r.busy && running(r.busy);
  // Said once: from here on the core doesn't name it any more, and it stays until this is closed.
  const [zips, setZips] = useState<{ files: number; bytes: number } | null>(null);
  const hint = r.site ? data.zip_hints[r.site.id] : undefined;
  useEffect(() => {
    if (!hint?.files) return;
    setZips(hint);
    api.zipsSaid(r.site!.id).catch(() => {});
  }, [hint?.files]);
  const begun = r.all.some((b) => ["running", "stopped", "failed"].includes(b.state) && !sameLists(b.leave_out, listsOf(data, r.site?.id)));
  return (
    <Sheet
      title={r.name}
      intro={r.all.length ? `${plural(r.all.length, "backup")}, ${fileSize(onDisk(r.all, data))} on this computer` : "No backups yet"}
      icon={r.site ? <SiteTile site={r.site} /> : undefined}
      onClose={onClose}
      footer={
        <>
          <span className="sum">{why ?? (moves(data) ? "The backups are being moved." : data.ready ? "" : "The backup folder isn't there.")}</span>
          {!why && (
            <Button kind="primary" disabled={!data.ready || !!r.busy || !!restore || moves(data)} onClick={() => onStart(r.site!)}>
              {startWord(r.all)}
            </Button>
          )}
        </>
      }
    >
      <div className="bk-one">
        {r.site && zips && <ZipHint {...zips} later site={r.site} data={data} />}
        {r.site && <Schedule key={r.site.id} site={r.site} data={data} why={why} />}
        {r.site && !why && (
          <section className="bk-plan" aria-label="Leave out">
            <h3>Leave out</h3>
            <LeaveOut site={r.site} data={data} />
            {begun && <p className="dim-2">The backup that isn&rsquo;t finished goes on with the lists it began with. To begin again with these, delete it first.</p>}
          </section>
        )}
        {now && (
          <section className="bk-now" aria-label="Running now">
            <div>
              <b role="status">{now.word.replace(/ \d+%$/, "")}</b>
              <span className="dim-2">{now.detail}</span>
              <Button small disabled={r.busy!.stopping} onClick={() => api.backupStop(r.busy!.id).catch(fail)}>
                Stop
              </Button>
            </div>
            <Progress label={r.busy!.doing === "check" ? "Check" : "Backup"} value={now.pct ?? 0} max={100} />
            {r.busy!.doing !== "check" && <p className="dim-2">You can close this, or stop it: what is here stays, and the next one goes on with it.</p>}
          </section>
        )}
        {restore && (
          <p className="callout">
            <Glyph name="info" />
            <span>
              <b>{restoreSaid(restore).title}</b> Backups of this site wait until the restore is finished.
            </span>
          </p>
        )}
        <ul ref={list} className="bk-list" aria-label={`Backups of ${r.name}`}>
          {r.all
            .filter((b) => b.id !== r.busy?.id || r.busy.doing === "check")
            .map((b, i) => (
              <One key={b.id} b={b} all={r.all} busy={!!r.busy || !!restore} onRestore={() => onRestore(b)} ready={data.ready && !moves(data)} onLeave={() => (left.current = i)} />
            ))}
        </ul>
      </div>
    </Sheet>
  );
}

/** When this site is backed up by itself. Saved with a button: turning it on also deletes what is too old. */
function Schedule({ site, data, why }: { site: Site; data: All; why: string | null }) {
  const now = data.plans.find((p) => p.site_id === site.id);
  const was: BackupPlan = now ?? { every: "off", hour: 2, weekday: 1 };
  const [want, setWant] = useState<BackupPlan | null>(null);
  const [ask, setAsk] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const plan = want ?? was;
  const same = plan.every === was.every && (plan.every === "off" || (plan.hour === was.hour && (plan.every === "day" || plan.weekday === was.weekday)));
  if (why && !now) return null;
  const save = async (agreed: number | null) => {
    setBusy(true);
    try {
      const n = agreed ?? (now || plan.every === "off" ? 0 : await api.backupsToGo({ id: site.id }));
      if (agreed == null && n > 0) setAsk(n);
      else {
        await api.backupPlan(site.id, { every: plan.every, hour: plan.hour, weekday: plan.weekday }, n);
        setAsk(null);
        setWant(null);
        toast(plan.every === "off" ? `${site.name} is backed up only when you start it.` : `${site.name}: ${planWords(plan).toLowerCase()}.`);
      }
    } catch (e) {
      setAsk(null);
      fail(e);
    }
    setBusy(false);
  };
  const off = busy || ask != null;
  return (
    <section className="bk-plan" aria-label="Schedule">
      <div className="row">
        <label className="field-label">
          Back up by itself
          <Select aria-label="Back up by itself" value={plan.every} disabled={off} onChange={(e) => setWant({ ...plan, every: e.target.value as BackupPlan["every"] })}>
            <option value="off">Off</option>
            <option value="day">Every day</option>
            <option value="week">Every week</option>
          </Select>
        </label>
        {plan.every === "week" && (
          <label className="field-label">
            On
            <Select aria-label="On" value={String(plan.weekday)} disabled={off} onChange={(e) => setWant({ ...plan, weekday: Number(e.target.value) })}>
              {WEEKDAYS.map((d, i) => (
                <option key={d} value={String(i + 1)}>
                  {d}
                </option>
              ))}
            </Select>
          </label>
        )}
        {plan.every !== "off" && (
          <label className="field-label">
            At
            <Select aria-label="At" value={String(plan.hour)} disabled={off} onChange={(e) => setWant({ ...plan, hour: Number(e.target.value) })}>
              {Array.from({ length: 24 }, (_, h) => (
                <option key={h} value={String(h)}>
                  {clock(h)}
                </option>
              ))}
            </Select>
          </label>
        )}
        <Button small disabled={same || off} onClick={() => save(null)}>
          Save the schedule
        </Button>
      </div>
      {ask != null && <AskToDelete n={ask} what="With a schedule, older ones go after the next complete backup." onNo={() => setAsk(null)} onYes={() => save(ask)} />}
      <p className="dim-2">
        {now?.next ? `Next: ${dayTime(now.next)}. ` : ""}
        {plan.every === "off" ? "Backups you start yourself stay until you delete them." : `Kept: ${keepWords(data.keep)[0].toLowerCase()}${keepWords(data.keep).slice(1)}. You can change that in Settings.`}
      </p>
    </section>
  );
}

function One({ b, all, busy, ready, onRestore, onLeave }: { b: Backup; all: Backup[]; busy: boolean; ready: boolean; onRestore: () => void; onLeave: () => void }) {
  const [inside, setInside] = useState(false);
  const [sure, setSure] = useState(false);
  const [going, setGoing] = useState(false);
  const s = said(b, all);
  const at = dayTime(b.started_at);
  const remove = async () => {
    setGoing(true);
    onLeave();
    try {
      await api.backupDelete(b.id);
      toast(`Deleted the backup from ${when(b.started_at)}.`);
    } catch (e) {
      fail(e);
      setGoing(false);
      setSure(false);
    }
  };
  return (
    <li>
      <div className="bk-top">
        <b>{at}</b>
        <span className="row nowrap">
          {b.keep && (
            <Status pill tone="info">
              Kept
            </Status>
          )}
          <Status pill tone={s.tone}>
            {s.word}
          </Status>
        </span>
      </div>
      <p className="dim-2">
        {WHY[b.why]}
        {finished(b) && `. ${fileSize(b.bytes)}, ${b.new_bytes >= b.bytes ? "all of it new here" : b.new_bytes ? `of which ${fileSize(b.new_bytes)} was new here` : "nothing new"}.`}
      </p>
      {s.detail && <p className={s.tone === "danger" ? "bk-why danger" : "bk-why"}>{s.detail}</p>}
      {sure ? (
        <div className="bk-sure" role="alertdialog" aria-label={`Delete the backup from ${at}`}>
          <p>
            {finished(b) ? "This backup is deleted for good. " : "What it has so far is deleted. "}
            {all.length > 1 && "Your other backups of this site stay whole. "}
            {b === lastGood(all) && "It is the newest complete one. "}
            {b.keep && "You marked it Keep."}
          </p>
          <div className="row">
            <Button small autoFocus onClick={() => setSure(false)}>
              Keep it
            </Button>
            <Button small kind="danger" disabled={going} onClick={remove}>
              {going ? "Deleting" : "Delete this backup"}
            </Button>
          </div>
        </div>
      ) : (
        <div className="row">
          {b.state === "complete" && !b.damaged && (
            <Button small disabled={busy || !ready} aria-label={`Restore the backup from ${at}`} onClick={onRestore}>
              Restore
            </Button>
          )}
          {finished(b) && (
            <>
              <Button small aria-expanded={inside} aria-label={`What’s in it: the backup from ${at}`} onClick={() => setInside(!inside)}>
                What&rsquo;s in it
                <Glyph name="chevron-down" />
              </Button>
              <Button small disabled={busy || !ready} aria-label={`Check the backup from ${at}`} onClick={() => api.backupCheck(b.id).catch(fail)}>
                Check
              </Button>
              <Button small disabled={!ready} aria-pressed={b.keep} aria-label={`Keep the backup from ${at}`} data-tip={b.keep ? "It stays until you delete it. Press to let it go with the older ones." : "It is never deleted by itself."} onClick={() => api.backupKeep(b.id, !b.keep).catch(fail)}>
                Keep
                {b.keep && <Glyph name="check" />}
              </Button>
            </>
          )}
          <Button small className="ghost danger-text" disabled={busy || !ready} aria-label={`Delete the backup from ${at}`} onClick={() => setSure(true)}>
            Delete
            <Glyph name="trash" />
          </Button>
        </div>
      )}
      {inside && (
        <div className="bk-in">
          <dl className="dl">
            <div>
              <dt>Files</dt>
              <dd>{b.files.toLocaleString("en")}</dd>
            </div>
            <div>
              <dt>Database</dt>
              <dd>
                {plural(b.tables, "table")}, {plural(b.rows, "row")}
              </dd>
            </div>
            <div>
              <dt>Took</dt>
              <dd>{b.ended_at ? took(b.ended_at - b.started_at) : "Not known"}</dd>
            </div>
            <div>
              <dt>Read back</dt>
              <dd>{!b.checked_at || !b.ended_at ? "Not on this computer yet" : readWhole(b) ? `All of it ${when(b.checked_at)}` : `New part ${when(b.ended_at)}, older parts ${when(b.checked_at)}`}</dd>
            </div>
          </dl>
          <h3>Not in it</h3>
          <Notes notes={b.notes} names={<LeftNames id={b.id} />} />
        </div>
      )}
    </li>
  );
}

/** "less than a minute", "12 minutes", "about 5 hours". */
export const took = (s: number) => (s < 60 ? "less than a minute" : s < 5400 ? plural(Math.round(s / 60), "minute") : `about ${plural(Math.round(s / 3600), "hour")}`);

type Step = "what" | "where" | "key";
const STEP: Record<Step, string> = { what: "What to copy", where: "Where", key: "Recovery key" };

/** A site's first backup: what it holds, where it goes (the first of all), and the key to it (until it is saved). */
function FirstBackup({ site: given, sites, data, onChoose, onClose }: { site: Site | null; sites: Site[]; data: All; onChoose: () => void; onClose: () => void }) {
  const [site, setSite] = useState(given);
  // As it was when this opened: starting one must not take a step away.
  const [steps] = useState<Step[]>(() => ["what", ...(data.backups.length === 0 ? ["where" as const] : []), ...(data.key_saved_at == null ? ["key" as const] : [])]);
  const [step, setStep] = useState<Step>("what");
  const [look, setLook] = useState<BackupLook | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [tried, setTried] = useState(0);
  const [stopped, setStopped] = useState(false);
  const what = useRef<HTMLDivElement>(null);
  // Only what a person saw counts as said.
  const zips = useRef(false);
  const turn = useRef(0);
  const stop = useRef<HTMLButtonElement>(null);
  const id = site?.id;
  useEffect(() => {
    if (id == null || stopped) return;
    let on = true;
    turn.current++;
    zips.current = false;
    setLook(null);
    setError(null);
    const over = (then: () => void) => {
      if (!on) return;
      // The button goes away, and what was found is where it was.
      if (stop.current && stop.current === document.activeElement) what.current?.focus();
      then();
    };
    api.backupLook(id).then(
      (l) => over(() => setLook(l)),
      (e) => over(() => setError(String(e))),
    );
    return () => {
      on = false;
      // The site isn't asked for somebody who left.
      void api.backupLookStop(id).catch(() => {});
    };
  }, [id, tried, stopped]);
  // The same look with the lists as they are now. One that is too old is made again.
  const again = async () => {
    const n = ++turn.current;
    const l = await api.backupLookAgain(id!).catch(() => null);
    if (n !== turn.current) return;
    if (l) setLook(l);
    else setTried((t) => t + 1);
  };
  const next = steps[steps.indexOf(step) + 1];
  const starts = step === "where" || (step === "what" && next !== "where");
  const now = data.busy.find((b) => b.site_id === id);
  const go = async () => {
    if (!starts) return setStep(next);
    setBusy(true);
    try {
      await api.backupStart(id!);
      if (zips.current) api.zipsSaid(id!).catch(() => {});
      if (next) setStep(next);
      else {
        toast(`Backing up ${site!.name}. You can go on working.`);
        onClose();
      }
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };
  const done = async () => {
    try {
      await api.recoveryKeySaved();
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  const newest = data.backups.find((b) => b.site_id === id);
  const state = now ? running(now) : newest ? said(newest, [newest]) : null;
  const at = steps.indexOf(step);
  return (
    <Sheet
      dialog
      title={site ? `Back up ${site.name}` : "Back up a site"}
      onClose={onClose}
      steps={
        steps.length > 1 && (
          <ol className="jobsteps" aria-label="Steps">
            {steps.map((s, n) => (
              <li key={s} className={n < at ? "done" : undefined} aria-current={s === step ? "step" : undefined}>
                <i aria-hidden="true">{n < at ? <Glyph name="check" /> : n + 1}</i>
                <span>{STEP[s]}</span>
                {n < at && <span className="sr-only">, done</span>}
              </li>
            ))}
          </ol>
        )
      }
      footer={
        step === "key" ? (
          <>
            <Button onClick={onClose}>Not now</Button>
            <Button kind="primary" disabled={!saved} onClick={done}>
              Done
            </Button>
          </>
        ) : (
          <>
            <Button onClick={step === "where" ? () => setStep("what") : onClose}>{step === "where" ? "Back" : "Cancel"}</Button>
            <Button kind="primary" arrow={!starts} disabled={!site || error != null || busy || (starts && !data.ready)} onClick={go}>
              {starts ? (busy ? "Starting" : look?.big ? "Back it up anyway" : "Start the backup") : "Next"}
            </Button>
          </>
        )
      }
    >
      {step === "what" && (
        <div className="bk-first" ref={what} tabIndex={-1}>
          {!given && (
            <label className="field-label">
              Site
              <Select aria-label="Site" value={site ? String(site.id) : ""} onChange={(e) => (setStopped(false), setSite(sites.find((s) => String(s.id) === e.target.value) ?? null))}>
                <option value="">Choose a site</option>
                {sites.map((s) => (
                  <option key={s.id} value={String(s.id)}>
                    {s.name}
                  </option>
                ))}
              </Select>
            </label>
          )}
          {error ? (
            <div className="callout danger with-act" role="alert">
              <Glyph name="alert" />
              <span>{error}</span>
              <Button small onClick={() => setTried(tried + 1)}>
                Try again
              </Button>
            </div>
          ) : look ? (
            <What key={id} look={look} site={site!} data={data} onChange={again} onZips={() => (zips.current = true)} />
          ) : (
            site && (
              <>
                <div className="bk-look">
                  <span>{stopped ? "You stopped the look at this site." : data.looks[site.id] ? `Listing the files: ${data.looks[site.id].toLocaleString("en")} so far` : "Asking the site what it has"}</span>
                  <Button small ref={stop} onClick={() => setStopped(!stopped)}>
                    {stopped ? "Look again" : "Stop looking"}
                  </Button>
                </div>
                {!stopped && <Skeleton label={`Looking at ${site.name}`} rows={4} />}
                <p className="dim-2">{stopped ? "The backup can start anyway. It counts by itself, and stops when there isn’t enough room." : "This says how big the site is and how long the first backup takes. If you know that, go on without waiting."}</p>
              </>
            )
          )}
        </div>
      )}
      {step === "where" && (
        <div className="bk-first">
          <p>Backups of all your sites go to one folder. A disk you can take away, or a folder that is synced elsewhere, also helps when this computer breaks.</p>
          <div className="bk-folder">
            <Glyph name="folder" />
            <span>
              <b className="mono">{data.folder}</b>
              <small>{data.free == null ? "Free space not known" : `${fileSize(data.free)} free`}</small>
            </span>
            <Button small onClick={onChoose}>
              Choose another folder
            </Button>
          </div>
          {look && data.free != null && data.free < look.bytes && (
            <p className="callout warning">
              <Glyph name="alert" />
              <span>There may not be enough room: this site has {fileSize(look.bytes)}. Packed it takes less, but the backup only starts when all of it would fit.</span>
            </p>
          )}
          <p className="dim-2">Everything in it is encrypted. Only the names of your sites, the sizes and the dates can be seen.</p>
        </div>
      )}
      {step === "key" && (
        <div className="bk-first">
          <div className="bk-now">
            <div>
              <b role="status">{state ? state.word.replace(/ \d+%$/, "") : "Starting"}</b>
              <span className="dim-2">{state?.detail || "The backup goes on while you do this."}</span>
            </div>
            <Progress label="Backup" value={now ? (running(now).pct ?? 0) : newest && finished(newest) ? 100 : 0} max={100} />
          </div>
          <RecoveryKey saved={saved} onSaved={setSaved} />
        </div>
      )}
    </Sheet>
  );
}

/** So many of the largest folders are offered at first. */
const FEW = 5;

type WhatProps = { look: BackupLook; site: Site; data: All; onChange: () => void; onZips: () => void };

function What({ look, site, data, onChange, onZips }: WhatProps) {
  const [lists, setLists] = useState(false);
  const [all, setAll] = useState(false);
  // It stays while the switch in it is used, wherever that stands.
  const [zips] = useState(look.zips > 0 && !look.goes_on && look.leave_out.types.includes(".zip") && data.zip_hints[site.id]?.files !== 0);
  useEffect(() => {
    if (zips) onZips();
  }, [zips]);
  const big = useRef<HTMLUListElement>(null);
  const busy = useRef(false);
  // The folder that was left out takes its button with it: focus goes to the one in its place.
  const gone = useRef<number | null>(null);
  useEffect(() => {
    if (gone.current == null) return;
    const rows = big.current?.querySelectorAll<HTMLElement>("button") ?? [];
    rows[Math.min(gone.current, rows.length - 1)]?.focus();
    gone.current = null;
  }, [look]);
  const leave = async (entry: string, at: number) => {
    if (busy.current) return;
    busy.current = true;
    try {
      await api.leaveOutOf(site.id, { ...look.leave_out, folders: [...look.leave_out.folders, entry] });
      gone.current = at;
      onChange();
    } catch (e) {
      fail(e);
    }
    busy.current = false;
  };
  const { left } = look;
  return (
    <>
      <dl className="dl">
        <div>
          <dt>Files</dt>
          <dd>{look.files.toLocaleString("en")}</dd>
        </div>
        <div>
          <dt>Database</dt>
          <dd>{plural(look.tables, "table")}</dd>
        </div>
        <div>
          <dt>Size</dt>
          <dd>{fileSize(look.bytes)}</dd>
        </div>
        <div>
          <dt>Time for the first one</dt>
          <dd>{between(look.least, look.most)}</dd>
        </div>
      </dl>
      {look.big && (
        <p className="callout warning">
          <Glyph name="alert" />
          <span>
            <b>This is a big site.</b> The first backup reads all of it. The next ones only copy what changed.
          </span>
        </p>
      )}
      {look.slow && (
        <p className="callout">
          <Glyph name="clock" />
          <span>
            <b>This site answers slowly.</b> You can go on working, and stop at any time: the backup goes on where it was.
          </span>
        </p>
      )}
      {zips && look.zips > 0 && <ZipHint files={look.zips} bytes={look.zip_bytes} site={site} data={data} onChange={onChange} />}
      <h3>Not in the backup</h3>
      <div className="lo-left">
        <p role="status">
          <b>{left.files ? `Left out by your lists: ${filesOf(left.files, left.bytes)}` : "Your lists leave nothing out of this site."}</b>
        </p>
        {left.by.length > 0 && <LeftRows by={left.by} />}
        {look.goes_on ? (
          <p className="dim-2">A backup of this site isn&rsquo;t finished. This one goes on with it, and with the lists it began with.</p>
        ) : (
          <div>
            <Button small aria-expanded={lists} onClick={() => setLists(!lists)}>
              Change the lists
              <Glyph name="chevron-down" />
            </Button>
          </div>
        )}
        {lists && !look.goes_on && (
          <section className="bk-plan" aria-label="Leave out">
            <LeaveOut site={site} data={data} onChange={onChange} />
          </section>
        )}
      </div>
      {look.left_out.length > 0 && <Notes notes={look.left_out} />}
      {!look.goes_on && look.biggest.length > 0 && (
        <>
          <h3>The biggest folders in it</h3>
          <p className="dim-2">Each with everything inside, so one can be part of another. What you leave out here stays out of the backups of this site only.</p>
          <ul className="lo-by" ref={big} aria-label="The biggest folders in the backup">
            {look.biggest.slice(0, all ? undefined : FEW).map((b, i) => (
              <li key={b.entry}>
                <span>
                  <bdi className="mono">{b.name}</bdi>
                  <small>{filesOf(b.files, b.bytes)}</small>
                </span>
                <Button small aria-label={`Leave out ${folderName(b.entry)}`} onClick={() => leave(b.entry, i)}>
                  Leave out
                </Button>
              </li>
            ))}
          </ul>
          {look.biggest.length > FEW && (
            <div>
              <Button small aria-expanded={all} onClick={() => setAll(!all)}>
                {all ? "Show fewer" : `Show ${look.biggest.length - FEW} more`}
              </Button>
            </div>
          )}
        </>
      )}
    </>
  );
}
