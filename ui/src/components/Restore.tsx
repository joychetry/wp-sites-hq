// SPDX-License-Identifier: GPL-3.0-or-later
// Putting a site back as a backup has it: choose, type the site's name, watch it, then keep it or undo it.
// The strip over every page is the reminder of one that isn't finished, also after a start.
import "../styles/screens/restore.css";
import { useEffect, useRef, useState } from "react";
import { api, useRestores, type Backup, type Gained, type Restore, type RestoreLook, type RestoreWhat, type Site } from "../api";
import { gainedWords, restoreSaid, until, untouched, when } from "../backups";
import { Progress, Skeleton, toast } from "./feedback";
import { Sheet } from "./Sheet";
import { Button, Glyph } from "./ui";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });

const WHAT: Record<RestoreWhat, [string, string]> = {
  everything: ["Everything", "Files and the database. Files that aren't in the backup go too, also ones somebody else put there."],
  files: ["Only the files", "WordPress, plugins, themes and uploads. Posts, orders and comments stay as they are now."],
  database: ["Only the database", "Posts, pages, orders, comments, users and settings. Files stay as they are now."],
};

/** Whose dialog is open: it shows why one failed, so no message does. */
const watched = new Set<number>();

/** Every restore that isn't finished, over every page. What ended while nobody watched is said once. */
export function RestoreStrip() {
  const { data } = useRestores();
  const [opened, setOpened] = useState<number | null>(null);
  const was = useRef(new Set<number>());
  const all = data ?? [];
  useEffect(() => {
    for (const r of all) {
      if (r.ended_at == null) was.current.add(r.id);
      else if (was.current.delete(r.id) && !(r.state === "failed" && watched.has(r.id))) sayEnd(r);
    }
  }, [data]);
  const open = all.filter((r) => r.ended_at == null);
  const shown = all.find((r) => r.id === opened);
  return (
    <>
      {open.map((r) => {
        const s = restoreSaid(r);
        return (
          <section key={r.id} className={`rs-strip ${s.tone}`} aria-label={`Restore of ${r.site_name}`}>
            <Glyph name={s.tone === "ok" ? "check" : s.tone === "info" ? "refresh" : "alert"} />
            <p>
              <b role="status">{s.title}</b> <span>{s.detail}</span>
            </p>
            {s.pct != null && <span className="rs-pct">{s.pct}%</span>}
            <Button small arrow aria-label={`Open the restore of ${r.site_name}`} onClick={() => setOpened(r.id)}>
              Open
            </Button>
          </section>
        );
      })}
      {shown && <RestoreSheet restore={shown} onClose={() => setOpened(null)} />}
    </>
  );
}

function sayEnd(r: Restore) {
  const s = restoreSaid(r);
  const bad = r.state === "failed";
  toast([s.title, s.detail].filter(Boolean).join(" "), { tone: bad ? "danger" : r.message ? "warning" : "ok", stay: bad || !!r.message });
}

/** Restore one backup: what of it, then the site's name, then how it goes. */
export function RestoreBackup({ backup, site, onClose }: { backup: Backup; site: Site; onClose: () => void }) {
  const { data, reload } = useRestores();
  const [id, setId] = useState<number | null>(null);
  const [look, setLook] = useState<RestoreLook | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tried, setTried] = useState(0);
  const [what, setWhat] = useState<RestoreWhat>("everything");
  const [config, setConfig] = useState(false);
  const [asking, setAsking] = useState(false);
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let on = true;
    setLook(null);
    setError(null);
    api.restoreLook(backup.id).then(
      (l) => on && setLook(l),
      (e) => on && setError(String(e)),
    );
    return () => {
      on = false;
    };
  }, [backup.id, tried]);

  const row = data?.find((r) => r.id === id);
  if (row) return <RestoreSheet restore={row} onClose={onClose} />;

  const right = name.trim() === site.name.trim();
  const go = async () => {
    setBusy(true);
    try {
      setId(await api.restoreStart(backup.id, what, what !== "database" && config, name));
      reload();
    } catch (e) {
      setBusy(false);
      fail(e);
    }
  };
  const gained = look?.gained && gainedWords(look.gained);
  return (
    <Sheet
      dialog
      title={`Restore ${site.name}`}
      intro={`The backup is from ${when(backup.started_at)}.`}
      onClose={onClose}
      footer={
        asking ? (
          <>
            <Button back onClick={() => setAsking(false)}>Back</Button>
            <Button kind="danger" disabled={!right || busy} onClick={go}>
              {busy ? "Starting…" : `Restore ${site.name}`}
            </Button>
          </>
        ) : (
          <>
            <Button onClick={onClose}>Cancel</Button>
            <Button kind="primary" arrow disabled={!look} onClick={() => setAsking(true)}>
              Next
            </Button>
          </>
        )
      }
    >
      {error ? (
        <div className="callout danger with-act" role="alert">
          <Glyph name="alert" />
          <span>{error}</span>
          <Button small onClick={() => setTried(tried + 1)}>
            Try again
          </Button>
        </div>
      ) : !look ? (
        <Skeleton label="Asking the site what is new since the backup…" rows={4} />
      ) : asking ? (
        <form
          className="rs"
          onSubmit={(e) => {
            e.preventDefault();
            if (right && !busy) go();
          }}
        >
          <label className="field">
            <span className="field-label">
              Type <b className="rs-name">{site.name}</b> to go on
            </span>
            <input className="input" autoFocus value={name} autoComplete="off" spellCheck={false} onChange={(e) => setName(e.target.value)} />
          </label>
          <Lost what={what} gained={look.gained} />
          <p className="dim-2">The site goes on running while the backup is sent. At the end visitors see a maintenance page for a short time. After that you have 24 hours to undo it.</p>
        </form>
      ) : (
        <div className="rs">
          <Lost what={what} gained={look.gained} since={when(backup.started_at)} />
          <fieldset className="rs-what">
            <legend>What to restore</legend>
            {(Object.keys(WHAT) as RestoreWhat[]).map((w) => (
              <label key={w}>
                <input type="radio" name="restore-what" checked={what === w} onChange={() => setWhat(w)} />
                <span>
                  <b>{WHAT[w][0]}</b>
                  <small>{WHAT[w][1]}</small>
                </span>
              </label>
            ))}
          </fieldset>
          {what !== "database" && (
            <label className="rs-config">
              <input type="checkbox" checked={config} onChange={(e) => setConfig(e.target.checked)} />
              <span>
                Also replace wp-config.php
                <small>It holds the site&rsquo;s database login. The one on the site works, so leave this off unless that file was damaged.</small>
              </span>
            </label>
          )}
          {gained === "" && what !== "files" && <p className="dim-2">Changes to posts and settings that were there already aren&rsquo;t counted.</p>}
        </div>
      )}
    </Sheet>
  );
}

/** What the site got since the backup, which a restore of the database takes away. */
function Lost({ what, gained, since }: { what: RestoreWhat; gained: Gained | null; since?: string }) {
  if (what === "files") {
    return (
      <p className="callout">
        <Glyph name="info" />
        <span>Newer posts, orders and comments stay. Files that were added or changed since the backup will be gone.</span>
      </p>
    );
  }
  const words = gained && gainedWords(gained);
  return (
    <p className={words === "" ? "callout" : "callout warning"}>
      <Glyph name={words === "" ? "info" : "alert"} />
      <span>
        {words === "" ? (
          <>The site has no new posts, orders, comments or users{since ? ` since ${since}` : " since the backup"}.</>
        ) : (
          <>
            <b>Newer posts, orders and comments will be gone{words ? `: ${words} since then.` : "."}</b> {words == null && "The site couldn't count them. "}
            Undo brings them back within 24 hours. With <b>Keep it</b> they are lost for good.
          </>
        )}
      </span>
    </p>
  );
}

const STEPS = [
  ["look", "Look at the site"],
  ["compare", "Compare the files"],
  ["send", "Send what is different"],
  ["load", "Load the database beside the old one"],
  ["switch", "Switch"],
  ["check", "Check the home page"],
] as const;

/** A restore that began: how far it is, and every way on from there. */
export function RestoreSheet({ restore: r, onClose }: { restore: Restore; onClose: () => void }) {
  const [ask, setAsk] = useState<"undo" | "keep" | null>(null);
  const [gained, setGained] = useState<Gained | null | "asking">("asking");
  // Until the core says it runs, a button isn't pressed twice.
  const [sent, setSent] = useState(false);
  useEffect(() => {
    setSent(false);
    setAsk(null);
  }, [r.state, r.step, !!r.busy]);
  const said = restoreSaid(r);
  const over = r.ended_at != null;
  const good = over && r.state !== "failed";
  useEffect(() => {
    if (good) onClose();
  }, [good]);
  useEffect(() => {
    watched.add(r.id);
    return () => void watched.delete(r.id);
  }, [r.id]);
  const runs = !!r.busy || r.state === "running";
  const ready = r.state === "ready";
  const press = (f: (id: number) => Promise<void>) => {
    setSent(true);
    f(r.id).catch((e) => {
      setSent(false);
      fail(e);
    });
  };
  const askUndo = () => {
    setAsk("undo");
    setGained("asking");
    api.restoreGained(r.id).then(setGained, () => setGained(null));
  };
  const at = STEPS.findIndex(([s]) => s === (r.step === "begin" ? "look" : r.step));
  const files = r.what === "files";

  const footer = over ? (
    <Button onClick={onClose}>Close</Button>
  ) : runs ? (
    <>
      <span className="sum">You can close this. It goes on while WP Sites HQ is open.</span>
      {untouched(r) && (
        <Button disabled={sent || r.busy?.stopping} onClick={() => press(api.restoreStop)}>
          {r.busy?.stopping ? "Stopping…" : "Stop"}
        </Button>
      )}
    </>
  ) : ready ? (
    !ask && (
      <>
        <Button className="ghost danger-text" onClick={askUndo}>
          Undo the restore
        </Button>
        <Button onClick={() => setAsk("keep")}>Keep it</Button>
        <Button kind="primary" arrow onClick={() => api.open(r.site_id).catch(fail)}>
          Open the site
        </Button>
      </>
    )
  ) : (
    <>
      {untouched(r) && (
        <Button disabled={sent} onClick={() => press(api.restoreDiscard)}>
          Discard
        </Button>
      )}
      {(r.step === "switch" || r.step === "check") && (
        <Button disabled={sent} onClick={() => press(api.restoreUndo)}>
          Put everything back
        </Button>
      )}
      <Button kind="primary" disabled={sent} onClick={() => press(api.restoreContinue)}>
        Continue
      </Button>
    </>
  );

  return (
    <Sheet dialog title={`Restore ${r.site_name}`} intro={`The backup from ${when(r.backup_at)}. ${WHAT[r.what][0]}.`} onClose={onClose} footer={footer || undefined}>
      <div className="rs">
        {!(runs && !r.busy?.message) && (
          <div className={`callout ${said.tone === "info" ? "" : said.tone}`} role={said.tone === "danger" ? "alert" : "status"}>
            <Glyph name={said.tone === "ok" ? "check" : said.tone === "info" ? "info" : "alert"} />
            <span>
              {!runs && <b>{said.title}</b>} {said.detail}
              {ready && r.message && <> You can undo it until {until(r.until)}.</>}
            </span>
          </div>
        )}
        {runs && (
          <>
            <p role="status">
              <b>{at < 0 ? said.title : r.busy?.message ? "Waiting." : said.detail}</b> {at < 0 && !r.busy?.message && said.detail}
            </p>
            {at >= 0 && (
              <ol className="rs-steps" aria-label="Steps">
                {STEPS.filter(([s]) => !(files && s === "load") && !(r.what === "database" && s === "compare")).map(([s, word]) => {
                  const n = STEPS.findIndex(([x]) => x === s);
                  return (
                    <li key={s} className={n < at ? "done" : undefined} aria-current={n === at ? "step" : undefined}>
                      <i aria-hidden="true">{n < at && <Glyph name="check" />}</i>
                      <span>{s === "send" && r.what === "database" ? "Send the list of tables" : word}</span>
                      {n < at && <span className="sr-only">, done</span>}
                      {n === at && said.pct != null && <span className="rs-pct">{said.pct}%</span>}
                    </li>
                  );
                })}
              </ol>
            )}
            {said.pct != null && <Progress label={said.title} value={said.pct} max={100} />}
          </>
        )}
        {ready && !ask && (
          <p className="dim-2">
            <b>Keep it</b> deletes what was there before the restore. After that it can&rsquo;t be undone{files ? "" : ", and what was new since the backup is lost for good"}. If you do nothing, it is kept at {until(r.until)}.
          </p>
        )}
        {ready && ask === "undo" && (
          <div className="rs-sure" role="alertdialog" aria-label="Undo the restore">
            <p>
              Everything goes back to how it was right before the restore, also what was broken then.{" "}
              {files ? null : gained === "asking" ? (
                "Counting what is new since the restore…"
              ) : gained == null ? (
                <b>The site couldn&rsquo;t count what is new since the restore. New posts, orders and comments will be gone.</b>
              ) : gainedWords(gained) ? (
                <b>New since the restore, and gone for good: {gainedWords(gained)}.</b>
              ) : (
                "Nothing new was added since the restore."
              )}
            </p>
            <div className="row">
              <Button small back autoFocus onClick={() => setAsk(null)}>
                Back
              </Button>
              <Button small kind="danger" disabled={sent || (!files && gained === "asking")} onClick={() => press(api.restoreUndo)}>
                Undo the restore
              </Button>
            </div>
          </div>
        )}
        {ready && ask === "keep" && (
          <div className="rs-sure" role="alertdialog" aria-label="Keep the restore">
            <p>What was on the site before the restore is deleted from it now. {files ? "This" : "Posts, orders and comments from after the backup are lost with it. This"} can&rsquo;t be undone.</p>
            <div className="row">
              <Button small back autoFocus onClick={() => setAsk(null)}>
                Back
              </Button>
              <Button small kind="danger" disabled={sent} onClick={() => press(api.restoreKeep)}>
                Keep the restored site
              </Button>
            </div>
          </div>
        )}
      </div>
    </Sheet>
  );
}
