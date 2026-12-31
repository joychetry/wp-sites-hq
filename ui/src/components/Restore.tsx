// SPDX-License-Identifier: GPL-3.0-or-later
// Putting a site back as a backup has it: choose, type the site's name, watch it, then keep it or undo it.
// The strip over every page is the reminder of one that isn't finished, also after a start.
import "../styles/screens/restore.css";
import { useEffect, useRef, useState } from "react";
import { api, useRestores, type Backup, type Gained, type Restore, type RestoreLook, type RestoreWhat, type Site, type Tone } from "../api";
import { gainedWords, KEPT_PAGES, LET_FINISH, restoreSaid, until, untouched, when } from "../backups";
import { askSignIn, Progress, Skeleton, toast } from "./feedback";
import { LeftNames, NotBack, OpenFolders } from "./LeaveOut";
import { Guide, WaitingSheet } from "./RestoreByHand";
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
  const [folders, setFolders] = useState<Restore | null>(null);
  const was = useRef(new Set<number>());
  const all = data ?? [];
  useEffect(() => {
    for (const r of all) {
      if (r.ended_at == null) was.current.add(r.id);
      else if (was.current.delete(r.id) && !(r.state === "failed" && watched.has(r.id))) sayEnd(r, () => setFolders(r));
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
      {folders && (
        <Sheet dialog title={`Restore ${folders.site_name}`} onClose={() => setFolders(null)} footer={<Button onClick={() => setFolders(null)}>Close</Button>}>
          <OpenFolders folders={folders.open_folders} />
        </Sheet>
      )}
    </>
  );
}

function sayEnd(r: Restore, what: () => void) {
  const s = restoreSaid(r);
  toast([s.title, s.detail].filter(Boolean).join(" "), { tone: s.tone as Tone, stay: s.tone !== "ok", action: r.state === "kept" && r.open_folders.length ? { label: "What to do", run: what } : undefined });
}

/** Restore one backup: what of it, then the site's name, then how it goes. */
export function RestoreBackup({ backup, site, onClose }: { backup: Backup; site: Site | null; onClose: () => void }) {
  const { data, reload } = useRestores();
  const [id, setId] = useState<number | null>(null);
  const [look, setLook] = useState<RestoreLook | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tried, setTried] = useState(0);
  const [chosen, setWhat] = useState<RestoreWhat>("everything");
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

  const what = look?.files_only ? "files" : chosen;
  const title = site?.name ?? backup.site_name;
  const byHand = !!look?.by_hand;
  const listed = backup.leave_out.types.length + backup.leave_out.folders.length > 0;
  const left = what === "database" || look?.older ? null : (look?.left_out ?? null);
  const late = byHand ? "How many that is, you see before anything is changed." : "How many that is, you see when the restore is done.";
  const right = name.trim() === title.trim();
  const go = async () => {
    setBusy(true);
    try {
      setId(await api.restoreStart(backup.id, what, what !== "database" && config, name, byHand));
      reload();
    } catch (e) {
      setBusy(false);
      fail(e);
    }
  };
  return (
    <Sheet
      dialog
      title={`Restore ${title}`}
      intro={`The backup is from ${when(backup.started_at)}.`}
      onClose={onClose}
      footer={
        asking ? (
          <>
            <Button back onClick={() => setAsking(false)}>Back</Button>
            {byHand ? (
              <Button kind="primary" arrow disabled={!right || busy} onClick={go}>
                {busy ? "Asking the site once more" : "Next"}
              </Button>
            ) : (
              <Button kind="danger" disabled={!right || busy} onClick={go}>
                {busy ? "Starting" : `Restore ${title}`}
              </Button>
            )}
          </>
        ) : (
          <>
            <Button onClick={onClose}>Cancel</Button>
            {look?.sign_in && site && (
              <Button kind="primary" onClick={() => (onClose(), askSignIn(site.id))}>
                Sign in again
              </Button>
            )}
            {!look?.older && (
              <Button kind={look?.sign_in ? undefined : "primary"} arrow disabled={!look} onClick={() => setAsking(true)}>
                {look?.sign_in ? "Restore with a file" : "Next"}
              </Button>
            )}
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
        <Skeleton label="Asking the site what is new since the backup. If the site is broken, this ends after 2 minutes at the most." rows={4} />
      ) : asking ? (
        <form
          className="rs"
          onSubmit={(e) => {
            e.preventDefault();
            // Enter never starts a restore: that takes a press of the red button.
            if (byHand && right && !busy) go();
          }}
        >
          <label className="field">
            <span className="field-label">
              Type <b className="rs-name">{title}</b> to go on
            </span>
            <input className="input" autoFocus value={name} autoComplete="off" spellCheck={false} onChange={(e) => setName(e.target.value)} />
          </label>
          {byHand ? (
            <p>Next you get a file to put on the site. Nothing is changed before you have seen what it finds there and agreed to it.</p>
          ) : (
            <Lost what={what} gained={look.gained} listed={listed} />
          )}
          <NotBack short left={left} backup={backup.id} late={late} />
          {!byHand && what !== "files" && <p>{LET_FINISH}</p>}
          {!byHand && <p className="dim-2">The site goes on running while the backup is sent. At the end visitors see a maintenance page for a short time. After that you have 24 hours to undo it. If something is wrong with the site then, it stays open for longer.</p>}
        </form>
      ) : (
        <div className="rs">
          {look.files_only && (
            <p className="callout warning">
              <Glyph name="alert" />
              <span>{look.files_only}</span>
            </p>
          )}
          {byHand ? (
            <NotAsked look={look} />
          ) : (
            <>
              <Lost what={what} gained={look.gained} since={when(backup.started_at)} listed={listed} />
              {what !== "files" && <People look={look} />}
            </>
          )}
          <NotBack left={left} backup={backup.id} late={late} />
          {look.network > 0 && (
            <p className="callout">
              <Glyph name="info" />
              <span>
                <b>This is a network of {look.network.toLocaleString("en")} sites.</b> All of them go back to the day of the backup.
              </span>
            </p>
          )}
          {!look.older && <fieldset className="rs-what">
            <legend>What to restore</legend>
            {(Object.keys(WHAT) as RestoreWhat[]).map((w) => (
              <label key={w}>
                <input type="radio" name="restore-what" checked={what === w} disabled={!!look.files_only && w !== "files"} onChange={() => setWhat(w)} />
                <span>
                  <b>{WHAT[w][0]}</b>
                  <small>
                    {WHAT[w][1]}
                    {w === "everything" && listed && " Only what its lists leave out stays."}
                  </small>
                </span>
              </label>
            ))}
          </fieldset>}
          {what !== "database" && !look.older && (
            <label className="rs-config">
              <input type="checkbox" checked={config} onChange={(e) => setConfig(e.target.checked)} />
              <span>
                Also replace wp-config.php
                <small>{byHand ? "It holds the site’s database login. One that is missing or doesn’t fit is replaced anyway." : "It holds the site’s database login. The one on the site works, so leave this off unless that file was damaged."}</small>
              </span>
            </label>
          )}
        </div>
      )}
    </Sheet>
  );
}

/** Why a file is needed, and what stands against it. */
function NotAsked({ look }: { look: RestoreLook }) {
  const hours = Math.round(Math.abs(look.clock) / 3600);
  return (
    <>
      <div className="callout warning">
        <Glyph name="alert" />
        <div className="rs-who">
          <p>
            <b>WP Sites HQ can&rsquo;t ask the site.</b> {look.reason}
          </p>
          {look.older ? (
            <p>
              This backup was made by an older plugin, which didn&rsquo;t note what a restore of a site that is down has to know. If the site works again, it can be restored from here. If not, everything is in the backup and you can put it back yourself. <Guide />
            </p>
          ) : (
            <p>It can be restored all the same, with a file that you put on it.{!look.sign_in && " What is new since the backup is shown when the file is there."}</p>
          )}
        </div>
      </div>
      {look.clock !== 0 && !look.older && (
        <p className="callout warning">
          <Glyph name="alert" />
          <span>
            <b>
              The server&rsquo;s clock is {hours === 1 ? "about an hour" : `${hours} hours`} {look.clock > 0 ? "ahead" : "behind"}.
            </b>{" "}
            The file goes by that clock, so it ends {look.clock > 0 ? "earlier" : "later"} than WP Sites HQ says. Ask your host to set it.
          </span>
        </p>
      )}
    </>
  );
}

/** Who gets the rights of an administrator with the database. there: the site has users now to compare with. */
export function Admins({ names, there }: { names: string[] | null; there: boolean }) {
  if (!names) return <>This backup doesn&rsquo;t say who its administrators were. All of them come back.</>;
  if (!names.length) return <>No administrator comes back who isn&rsquo;t one now.</>;
  return (
    <>
      <b className="rs-long">{there ? "Administrators again after this" : "Administrators after this"}: {names.join(", ")}.</b>
      {there && " They were deleted or lost that role since the backup."}
    </>
  );
}

/** What goes with the database and is in no count. */
const UNCOUNTED = "Not counted, but lost too: changes to older orders, comments and users, and to settings, menus and design.";

/** What is new or changed on the site since the backup, which a restore of the database takes away. */
export function Lost({ what, gained, since, listed }: { what: RestoreWhat; gained: Gained | null; since?: string; /** The backup was made with lists that leave something out. */ listed: boolean }) {
  if (what === "files") {
    return (
      <p className="callout">
        <Glyph name="info" />
        <span>Newer posts, orders and comments stay. Files that were added or changed since the backup will be gone{listed && ", but not those its lists leave out"}.</span>
      </p>
    );
  }
  const words = gained && gainedWords(gained);
  return (
    <p className={words === "" ? "callout" : "callout warning"}>
      <Glyph name={words === "" ? "info" : "alert"} />
      <span>
        {words === "" ? (
          <>The site has no new or changed posts, pages or media files, and no new orders, comments or users since {since ?? "the backup"}.</>
        ) : (
          <>
            <b>What is new or changed since the backup will be gone{words ? `: ${words}.` : "."}</b> {words == null && "The site couldn't count it. "}
            Undo brings it back within 24 hours. Once the restore is kept it is lost for good.
          </>
        )}{" "}
        {UNCOUNTED}
      </span>
    </p>
  );
}

/** Who can log in after a restore of the database. */
function People({ look: { gained, returning } }: { look: RestoreLook }) {
  const goes = gained?.users ?? 0;
  const risky = !returning || returning.length > 0 || !!gained?.admins.length;
  return (
    <div className={risky ? "callout warning" : "callout"}>
      <Glyph name={risky ? "alert" : "info"} />
      <div className="rs-who">
        {(!returning || returning.length > 0) && (
          <p>
            <Admins names={returning} there />
          </p>
        )}
        {goes > 0 && (
          <p>
            {goes === 1 ? "1 user who is there now goes" : `${goes.toLocaleString("en")} users who are there now go`}
            {gained!.admins.length > 0 && (
              <>
                , also {gained!.admins.length === 1 ? "the administrator" : "the administrators"} <b>{gained!.admins.join(", ")}</b>
              </>
            )}
            .
          </p>
        )}
        <p>Everybody has to log in to WordPress again, and login passwords are those of the backup.</p>
      </div>
    </div>
  );
}

/** What an undo loses and leaves, as far as it is known by now. Nobody has to wait for that. */
function UndoAsk({ restore: r, checking, sent, onBack, onUndo }: { restore: Restore; checking: boolean; sent: boolean; onBack: () => void; onUndo: () => void }) {
  const [gained, setGained] = useState<Gained | null | "asking">("asking");
  const [changed, setChanged] = useState<string[] | null | "asking">("asking");
  useEffect(() => {
    // While the core uses the restore file itself, a look would only be in its way.
    if (checking || sent) return;
    let on = true;
    (async () => {
      const look = await api.restoreUndoLook(r.id).catch(() => null);
      if (!on) return;
      setGained(look?.gained ?? null);
      const files = look?.since ? await api.restoreUndoFiles(r.id, look.since).catch(() => null) : null;
      if (on) setChanged(files);
    })();
    return () => {
      on = false;
      api.restoreUndoLookStop(r.id).catch(() => {});
    };
  }, [r.id, checking, sent]);
  const files = r.what === "files";
  const words = gained && gained !== "asking" ? gainedWords(gained) : "";
  const more = changed && changed !== "asking" ? changed.length - 8 : 0;
  return (
    <div className="rs-sure" role="alertdialog" aria-label="Undo the restore">
      <p>
        What the restore replaced goes back to how it was right before, also what was broken then.
        {r.what !== "database" && " What was added since to a folder that the restore brought back goes with that folder."}
        {!files && ` Everybody has to log in to WordPress again. ${UNCOUNTED}`}
      </p>
      {!files && (
        <p role="status" className="rs-late">
          {checking ? (
            "The site is still being checked. You can undo without waiting: what is new since the restore is lost then."
          ) : gained === "asking" ? (
            "Still counting what is new since the restore. You can undo without waiting: what is new is lost then."
          ) : gained == null ? (
            <b>The site couldn&rsquo;t count what is new since the restore. New posts, orders and comments will be gone.</b>
          ) : words ? (
            <b>New or changed since the restore, and gone for good: {words}.</b>
          ) : (
            "The site counted nothing new or changed since the restore."
          )}
        </p>
      )}
      <p role="status" className="rs-late">
        {changed === "asking" ? (
          (files || (!checking && gained !== "asking")) && "Still looking for files that changed since the restore. Undo leaves those as they are."
        ) : !changed ? (
          "The site couldn’t say which other files changed since the restore. Undo leaves those as they are."
        ) : !changed.length ? (
          "No other files changed since the restore."
        ) : (
          <>
            <b>
              Changed since the restore, and left as it is now: {changed.slice(0, 8).join(", ")}
              {more > 0 && ` and ${more} more`}.
            </b>{" "}
            A plugin that was updated since may not fit the older database.
          </>
        )}
      </p>
      <div className="row">
        <Button small back autoFocus onClick={onBack}>
          Back
        </Button>
        <Button small kind="danger" disabled={sent} onClick={onUndo}>
          Undo the restore
        </Button>
      </div>
    </div>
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
  // Until the core says it runs, a button isn't pressed twice.
  const [sent, setSent] = useState(false);
  useEffect(() => {
    setSent(false);
    // The question whether to undo stays when the check of the home page is done.
    setAsk((a) => (a === "undo" && r.step === "check" ? a : null));
  }, [r.state, r.step, !!r.busy]);
  // The folders that may be open have a place of their own below, with what to do.
  const said = restoreSaid({ ...r, open_folders: [] });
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
  const checking = runs && r.step === "check";
  const undoing = ask === "undo" && (ready || checking);
  const press = (f: (id: number) => Promise<void>) => {
    setSent(true);
    f(r.id).catch((e) => {
      setSent(false);
      fail(e);
    });
  };
  const intro = `The backup from ${when(r.backup_at)}. ${WHAT[r.what][0]}.`;
  if (r.state === "waiting" && !runs) return <WaitingSheet restore={r} intro={intro} onClose={onClose} />;
  const at = STEPS.findIndex(([s]) => s === (r.step === "begin" ? "look" : r.step));
  const files = r.what === "files";

  const footer = over ? (
    <Button onClick={onClose}>Close</Button>
  ) : undoing ? null : runs ? (
    <>
      <span className="sum">You can close this. It goes on while WP Sites HQ is open.</span>
      {untouched(r) && (
        <Button disabled={sent || r.busy?.stopping} onClick={() => press(api.restoreStop)}>
          {r.busy?.stopping ? "Stopping" : "Stop"}
        </Button>
      )}
      {checking && (
        <Button className="ghost danger-text" onClick={() => setAsk("undo")}>
          Undo the restore
        </Button>
      )}
    </>
  ) : ready ? (
    !ask && (
      <>
        <Button className="ghost danger-text" onClick={() => setAsk("undo")}>
          Undo the restore
        </Button>
        <Button onClick={() => setAsk("keep")}>Keep it</Button>
        {!r.well && (
          <Button disabled={sent} onClick={() => press(api.restoreContinue)}>
            Check again
          </Button>
        )}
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
    <Sheet dialog title={`Restore ${r.site_name}`} intro={intro} onClose={onClose} footer={footer || undefined}>
      <div className="rs">
        {!(runs && !r.busy?.message) && (!undoing || r.message) && (
          <div className={`callout ${said.tone === "info" ? "" : said.tone}`} role={said.tone === "danger" ? "alert" : "status"}>
            <Glyph name={said.tone === "ok" ? "check" : said.tone === "info" ? "info" : "alert"} />
            <span>
              {!runs && <b>{said.title}</b>} {said.detail}
            </span>
          </div>
        )}
        {runs && !undoing && (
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
        {ready && !ask && r.open_folders.length > 0 && <OpenFolders folders={r.open_folders} />}
        {ready && !ask && r.hand && r.signed_out && (
          <div className="callout with-act">
            <Glyph name="lock" />
            <span>
              <b>WP Sites HQ has to sign in to this site again.</b> You can keep or undo the restore without that.
            </span>
            <Button small onClick={() => (onClose(), askSignIn(r.site_id))}>
              Sign in again
            </Button>
          </div>
        )}
        {ready && !ask && !!r.left_out?.gone && r.backup_id != null && <LeftNames id={r.backup_id} gone />}
        {ready && !ask && <p className="dim-2">{KEPT_PAGES}</p>}
        {ready && !ask && (
          <p className="dim-2">
            <b>Keep it</b> deletes what was there before the restore. After that it can&rsquo;t be undone{files ? "" : ", and what was new or changed since the backup is lost for good"}. {r.well ? `If you do nothing, it is kept at ${until(r.until)}.` : "It isn't kept by itself, because something may be wrong."} Updates of this site wait until then.
          </p>
        )}
        {undoing && <UndoAsk restore={r} checking={checking} sent={sent} onBack={() => setAsk(null)} onUndo={() => press(api.restoreUndo)} />}
        {ready && ask === "keep" && (
          <div className="rs-sure" role="alertdialog" aria-label="Keep the restore">
            <p>What was on the site before the restore is deleted from it now. {files ? "This" : "What was new or changed since the backup is lost with it. This"} can&rsquo;t be undone.</p>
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
