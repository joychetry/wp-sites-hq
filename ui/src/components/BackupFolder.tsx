// SPDX-License-Identifier: GPL-3.0-or-later
// The backup folder as a whole: moved, how much of it stays, and one of another computer opened with its key.
import "../styles/screens/backups.css";
import { useEffect, useRef, useState } from "react";
import { api, type BackupFirst, type BackupKeep, type Backups, type OpenedBackups } from "../api";
import { when } from "../backups";
import { NumberInput, Select } from "./controls";
import { Skeleton, toast } from "./feedback";
import { fileSize } from "./MediaPicker";
import { Sheet } from "./Sheet";
import { Button, Glyph, Status } from "./ui";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });
const backups = (n: number) => `${n.toLocaleString("en")} ${n === 1 ? "backup" : "backups"}`;

/** Asks before anything moves; the folder itself is picked in the system's own dialog. */
export function MoveBackups({ data, onClose }: { data: Backups; onClose: () => void }) {
  const [busy, setBusy] = useState(false);
  const used = Object.values(data.used).reduce((a, b) => a + b, 0);
  const go = async () => {
    setBusy(true);
    try {
      if (await api.backupChooseFolder()) {
        toast("Moving your backups. You can go on working.");
        return onClose();
      }
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };
  return (
    <Sheet
      dialog
      title="Move your backups"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Cancel</Button>
          <Button kind="primary" arrow disabled={busy} onClick={go}>
            Choose the new folder
          </Button>
        </>
      }
    >
      <div className="bk-first">
        <p>
          {fileSize(used)} are copied to the new folder and read back. Only when all of it is there, the old ones are deleted. Until then this folder stays the one: <span className="mono">{data.folder}</span>
        </p>
        <p className="dim-2">No backup starts while they move. You can stop it at any time, and nothing is lost if this computer goes off meanwhile.</p>
      </div>
    </Sheet>
  );
}

/** "Delete 3 older backups?" in place of the button that asked. */
export function AskToDelete({ n, what, onNo, onYes }: { n: number; what: string; onNo: () => void; onYes: () => void }) {
  return (
    <div className="bk-sure" role="alertdialog" aria-label={`Delete ${n} older backups`}>
      <p>
        <b>{backups(n)} will be deleted.</b> {what} The newest complete one and those you marked Keep always stay.
      </p>
      <div className="row">
        <Button small autoFocus onClick={onNo}>
          Change nothing
        </Button>
        <Button small kind="danger" onClick={onYes}>
          Save, and delete {n === 1 ? "it" : `these ${n}`}
        </Button>
      </div>
    </div>
  );
}

const FIELDS: [keyof BackupKeep, string, string, number, number][] = [
  ["days", "Every backup of the last", "days", 1, 90],
  ["weeks", "Then one a week for", "weeks", 0, 52],
  ["months", "Then one a month for", "months", 0, 60],
  ["updates", "Those from before an update for", "days", 1, 90],
];

export function KeepBackups({ data }: { data: Backups }) {
  const [want, setWant] = useState<Record<keyof BackupKeep, string> | null>(null);
  const [ask, setAsk] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  const now = want ?? (Object.fromEntries(FIELDS.map(([k]) => [k, String(data.keep[k])])) as Record<keyof BackupKeep, string>);
  const keep = Object.fromEntries(FIELDS.map(([k]) => [k, Number(now[k])])) as BackupKeep;
  const bad = FIELDS.some(([k, , , lo, hi]) => now[k] === "" || !Number.isInteger(keep[k]) || keep[k] < lo || keep[k] > hi);
  const same = FIELDS.every(([k]) => keep[k] === data.keep[k]);
  const save = async (agreed: number | null) => {
    setBusy(true);
    try {
      const n = agreed ?? (await api.backupsToGo({ keep }));
      if (agreed == null && n > 0 && FIELDS.some(([k]) => keep[k] < data.keep[k])) setAsk(n);
      else {
        await api.backupsKeep(keep, n);
        setAsk(null);
        setWant(null);
        toast("Saved how many backups are kept.");
      }
    } catch (e) {
      // More would go than was said: ask again with the new number.
      setAsk(null);
      fail(e);
    }
    setBusy(false);
  };
  return (
    <div className="field">
      <span>How many are kept, for sites on a schedule</span>
      <div className="bk-keep">
        {FIELDS.map(([k, before, after, lo, hi]) => (
          <div key={k}>
            <span>{before}</span>
            <NumberInput className="sm" aria-label={`${before} ${after}`} min={lo} max={hi} value={now[k]} disabled={busy || ask != null} onChange={(e) => setWant({ ...now, [k]: e.target.value })} />
            <span>{after}</span>
          </div>
        ))}
      </div>
      <small>Older ones are deleted right after a new complete backup, never before. The newest complete one always stays, and so do those you mark Keep. On a site without a schedule only those from before an update go.</small>
      {ask != null ? (
        <AskToDelete n={ask} what="Each site's go after its next complete backup." onNo={() => setAsk(null)} onYes={() => save(ask)} />
      ) : (
        <div className="row">
          <Button small disabled={same || bad || busy} onClick={() => save(null)}>
            Save the numbers
          </Button>
        </div>
      )}
    </div>
  );
}

export const FIRST: [BackupFirst, string][] = [
  ["day", "When there is none of the last 24 hours"],
  ["always", "Always"],
  ["never", "Never"],
];

export function BeforeUpdates({ data }: { data: Backups }) {
  const [busy, setBusy] = useState(false);
  const change = async (first: BackupFirst) => {
    setBusy(true);
    await api.backupsBeforeUpdate(first).catch(fail);
    setBusy(false);
  };
  return (
    <label className="field">
      <span>Back up a site before it is updated</span>
      <Select aria-label="Back up a site before it is updated" value={data.first} disabled={busy} onChange={(e) => change(e.target.value as BackupFirst)}>
        {FIRST.map(([v, words]) => (
          <option key={v} value={v}>
            {words}
          </option>
        ))}
      </Select>
      <small>
        {data.first === "always"
          ? "Also sites that were never backed up. The first backup of a big site can take hours."
          : data.first === "day"
            ? "Sites you have backups of. One you never backed up is updated without."
            : "You can still choose it for each update."}{" "}
        If the backup fails, the update doesn&rsquo;t run.
      </small>
    </label>
  );
}

/** Another computer's folder. Nothing in it changes until this computer takes over. */
export function OpenBackupFolder({ onClose }: { onClose: () => void }) {
  const [seen, setSeen] = useState<OpenedBackups | null>(null);
  const [key, setKey] = useState("");
  const [error, setError] = useState("");
  const [first, setFirst] = useState("");
  const [busy, setBusy] = useState(false);
  const pick = () => {
    setFirst("");
    api.openBackupFolder().then(
      (o) => (o ? setSeen(o) : onClose()),
      (e) => setFirst(String(e)),
    );
  };
  // Once: the system's dialog must not come twice when React runs this again in development.
  const asked = useRef(false);
  useEffect(() => {
    if (asked.current) return;
    asked.current = true;
    pick();
  });
  const unlock = async () => {
    setBusy(true);
    setError("");
    try {
      setSeen(await api.openBackupFolder(key));
      setKey("");
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const take = async () => {
    setBusy(true);
    try {
      await api.takeOverBackups();
      toast("This computer uses the folder now, with its backups and its recovery key.");
      return onClose();
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const open = seen?.sites.filter((s) => s.opens) ?? [];
  const shut = seen?.sites.filter((s) => !s.opens) ?? [];
  const all = open.reduce((n, s) => n + s.backups.length, 0);
  return (
    <Sheet
      title="Open a backup folder"
      intro={seen ? <span className="mono bk-path">{seen.folder}</span> : "Choose the folder in the window that opens."}
      onClose={onClose}
      footer={
        <>
          <span className="sum">{seen && !seen.mine && open.length > 0 ? "Nothing in the folder was changed." : ""}</span>
          <Button onClick={onClose}>Close</Button>
          {first ? (
            <Button kind="primary" onClick={pick}>
              Choose another folder
            </Button>
          ) : (
            seen &&
            open.length > 0 &&
            !seen.mine && (
              <Button kind="primary" arrow disabled={busy} onClick={take}>
                {busy ? "Taking over" : "Use this folder here"}
              </Button>
            )
          )}
        </>
      }
    >
      <div className="bk-first">
        {first ? (
          <p className="callout danger" role="alert">
            <Glyph name="alert" />
            <span>{first}</span>
          </p>
        ) : !seen ? (
          <Skeleton label="Reading the folder" />
        ) : (
          <>
            {seen.mine ? (
              <p className="callout">
                <Glyph name="info" />
                <span>This is the folder WP Sites HQ uses on this computer. Its backups are under Backups.</span>
              </p>
            ) : open.length > 0 ? (
              <>
                <p>
                  The key opens <b>{backups(all)}</b> of {open.length === 1 ? "1 site" : `${open.length} sites`}. You are only looking: WP Sites HQ changes nothing in this folder until you use it here.
                </p>
                <p className="dim-2">
                  With <b>Use this folder here</b> this computer takes over: new backups go there, old ones are deleted as set in Settings, and its recovery key becomes the one of this computer. A site that isn&rsquo;t in WP Sites HQ yet can be added later; its backups are listed either way.
                </p>
              </>
            ) : null}
            {open.length > 0 && (
              <ul className="bk-found" aria-label="Sites the key opens">
                {open.map((s, i) => (
                  <li key={i}>
                    <span>
                      <b>{s.name || s.url || "A site without a name"}</b>
                      <small>
                        {s.backups.length ? `${backups(s.backups.length)}, the newest from ${when(s.backups[0].started_at)}, ${fileSize(s.backups[0].bytes)}` : "No finished backup"}
                      </small>
                    </span>
                    <Status pill tone="ok">
                      Opens
                    </Status>
                  </li>
                ))}
              </ul>
            )}
            {seen.unreadable > 0 && (
              <p className="callout warning">
                <Glyph name="alert" />
                <span>{backups(seen.unreadable)} can&rsquo;t be read. The disk may be failing, or a newer WP Sites HQ made them.</span>
              </p>
            )}
            {shut.length > 0 && (
              <>
                <h3>{open.length ? "Made with another key" : "Sites in this folder"}</h3>
                <ul className="bk-found" aria-label={open.length ? "Sites made with another key" : "Sites in this folder"}>
                  {shut.map((s, i) => (
                    <li key={i}>
                      <span>
                        <b>{s.name || s.url || "A site without a name"}</b>
                        <small>{s.url}</small>
                      </span>
                      <Status pill tone="unknown">
                        Needs its key
                      </Status>
                    </li>
                  ))}
                </ul>
                <form
                  className="bk-unlock"
                  onSubmit={(e) => {
                    e.preventDefault();
                    if (key.trim() && !busy) unlock();
                  }}
                >
                  <label className="field-label">
                    Recovery key
                    <input
                      className="input mono"
                      value={key}
                      spellCheck={false}
                      autoComplete="off"
                      autoCapitalize="characters"
                      aria-invalid={!!error || undefined}
                      aria-describedby={error ? "bk-key-err" : undefined}
                      onChange={(e) => (setKey(e.target.value), setError(""))}
                    />
                  </label>
                  <Button type="submit" disabled={!key.trim() || busy}>{busy ? "Opening" : "Open with this key"}</Button>
                  <p className="dim-2">The 13 groups of letters and numbers you saved when the first backup was made. It stays on this computer.</p>
                </form>
              </>
            )}
            {error && (
              <p className="err" id="bk-key-err" role="alert">
                {error}
              </p>
            )}
          </>
        )}
      </div>
    </Sheet>
  );
}
