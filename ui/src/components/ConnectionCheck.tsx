// SPDX-License-Identifier: GPL-3.0-or-later
// The connection check (crates/core/src/check.rs): each step a connection needs, and the way past the one that
// fails. The core has the words; this shows them. Opened from Add a site, a site's panel, Settings and the palette.
import "../styles/screens/check.css";
import { useEffect, useRef, useState } from "react";
import { api, type Check, type CheckAct, type CheckAsk, type CheckStep } from "../api";
import { useConnectPlugin } from "./blocked";
import { askOpenSite, askSignIn, toast } from "./feedback";
import { Sheet } from "./Sheet";
import { Button, Glyph, Status } from "./ui";

/** What a fix changes in Add a site. */
export type CheckUse = { url?: string; folder?: true; mode?: "basic" | "classic_monks" };

type Props = {
  /** What to check at once; null asks for an address first. */
  start: CheckAsk | null;
  /** Opened from Add a site, which is still there under it. */
  adding?: boolean;
  onUse: (use: CheckUse, asked: CheckAsk) => void;
  onClose: () => void;
};

const TONE = { ok: "ok", note: "info", problem: "danger", skipped: "unknown" } as const;
const WORD = { ok: "Works", note: "Note", problem: "Problem", skipped: "Not checked" };
const OFFLINE = "Not checked: this computer is offline.";
const fail = (e: unknown) => toast(String(e), { tone: "danger" });

const copy = (text: string, done: string) => navigator.clipboard.writeText(text).then(() => toast(done), () => fail("Couldn't copy it. Select the text and copy it yourself."));

function ConnectPlugin({ siteId, label }: { siteId: number; label: string }) {
  const { connect, waiting } = useConnectPlugin(siteId);
  return (
    waiting ?? (
      <Button small arrow onClick={connect}>
        {label}
      </Button>
    )
  );
}

function Line({ step: s, running, open, siteId, onToggle, onAct }: { step: CheckStep; running: boolean; open: boolean; siteId: number | null; onToggle: () => void; onAct: (a: CheckAct) => void }) {
  const status = s.level ? <Status tone={TONE[s.level]}>{WORD[s.level]}</Status> : <Status tone="unknown">{running ? "Checking…" : "Waiting"}</Status>;
  const detail = s.detail === "Not checked." ? "" : s.detail;
  const words = (
    <>
      {status}
      <span className="ck-words">
        <b>{s.title}</b>
        {detail && <span data-tip={open ? undefined : detail}>{detail}</span>}
      </span>
    </>
  );
  if (!s.fix) return <li className="ck-line">{words}</li>;
  const body = `ck-${s.id}`;
  return (
    <li className={open ? "ck-line open" : "ck-line"}>
      <button type="button" id={`${body}-head`} aria-expanded={open} aria-controls={open ? body : undefined} onClick={onToggle}>
        {words}
        <Glyph name="chevron-down" />
      </button>
      {open && (
        <div className="ck-fix" id={body} role="group" aria-label={`What to do: ${s.title}`}>
          <h4>What to do</h4>
          <p>
            <b>{s.fix.title}.</b> {s.fix.why}
          </p>
          {s.fix.steps.length > 0 && (
            <ol>
              {s.fix.steps.map((t) => (
                <li key={t}>{t}</li>
              ))}
            </ol>
          )}
          {s.fix.message && <blockquote>{s.fix.message}</blockquote>}
          {(s.fix.acts.length > 0 || s.fix.message) && (
            <div className="row">
              {s.fix.message && (
                <Button small onClick={() => copy(s.fix!.message!, "Message copied. Send it to your host.")}>
                  Copy the message
                </Button>
              )}
              {s.fix.acts.map((a) =>
                a.do === "connect_plugin" && siteId ? (
                  <ConnectPlugin key={a.do} siteId={siteId} label={a.label} />
                ) : (
                  <Button key={a.do} small arrow={a.do !== "download_plugin"} disc={a.do === "download_plugin" ? "download" : undefined} onClick={() => onAct(a)}>
                    {a.label}
                  </Button>
                ),
              )}
            </div>
          )}
        </div>
      )}
    </li>
  );
}

export function ConnectionCheck({ start, adding, onUse, onClose }: Props) {
  const [ask, setAsk] = useState<CheckAsk | null>(start);
  const [typed, setTyped] = useState("");
  const [id, setId] = useState<number | null>(null);
  // By id: the first steps can arrive before the answer that says which check they belong to.
  const [checks, setChecks] = useState<Record<number, Check>>({});
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [report, setReport] = useState<string | null>(null);
  const [shown, setShown] = useState(false);
  const running = useRef<number | null>(null);
  const alive = useRef(true);
  const c = id === null ? null : checks[id];
  const busy = !!ask && !error && (!c || c.state === "running");
  running.current = busy ? id : null;

  const run = async (a: CheckAsk) => {
    setAsk(a);
    setId(null);
    setError(null);
    setOpen(null);
    setReport(null);
    setShown(false);
    try {
      const got = await api.checkStart(a);
      if (alive.current) setId(got);
      else api.checkStop(got).catch(() => {});
    } catch (e) {
      setError(String(e));
    }
  };

  useEffect(() => {
    alive.current = true;
    // Listen first, so no step is missed.
    const off = api.onCheckStep((step) => setChecks((all) => ({ ...all, [step.id]: step })));
    off.then(() => {
      if (alive.current && start) run(start);
    });
    return () => {
      alive.current = false;
      if (running.current !== null) api.checkStop(running.current).catch(() => {});
      off.then((f) => f());
    };
  }, []);

  // Over: the first problem opens by itself, and focus is on it.
  const over = c && c.state !== "running" ? c.id : null;
  const firstProblem = c?.steps.find((s) => s.level === "problem");
  useEffect(() => {
    if (over === null || !firstProblem) return;
    setOpen(firstProblem.id);
    requestAnimationFrame(() => {
      const head = document.getElementById(`ck-${firstProblem.id}-head`);
      head?.focus({ preventScroll: true });
      head?.closest("li")?.scrollIntoView?.({ block: "nearest" });
    });
  }, [over]);

  const act = (a: CheckAct) => {
    if (a.do === "download_plugin") {
      api.downloadPlugin(c?.site_id ?? undefined).then((zip) => toast(`Saved ${zip.path.split(/[\\/]/).pop()} in Downloads.`), fail);
      return;
    }
    onClose();
    if (c?.site_id && a.do === "sign_in") askSignIn(c.site_id);
    else if (c?.site_id && a.do === "folder") askOpenSite(c.site_id);
    else
      onUse(
        a.do === "use_address" ? { url: a.value ?? "" } : a.do === "folder" ? { folder: true } : { mode: a.do === "basic" ? "basic" : "classic_monks" },
        ask ?? {},
      );
  };

  const getReport = () => (report !== null ? Promise.resolve(report) : api.checkReport(c!.id).then((t) => (setReport(t), t)));
  const good = c?.state === "done" && !firstProblem;
  const tone = !c || c.state === "running" || c.state === "stopped" ? "unknown" : firstProblem ? "danger" : c.steps.some((s) => s.level === "note") ? "info" : "ok";
  const groups = (["computer", "site"] as const)
    .map((g) => [g, c?.steps.filter((s) => s.group === g) ?? []] as const)
    .filter(([, steps]) => steps.length > 0);

  return (
    <Sheet
      title="Connection check"
      intro="Tries each step a connection needs and stops where it fails. Nothing on the site is changed."
      onClose={onClose}
      footer={
        ask && (
          <>
            {over !== null && (
              <span className="push">
                <Button onClick={() => getReport().then((t) => copy(t, c!.host ? "Report copied. It has the site's address and no passwords." : "Report copied. It has no passwords."), fail)}>
                  Copy the report
                </Button>
                <Button aria-expanded={shown} aria-controls={shown ? "ck-report" : undefined} onClick={() => getReport().then(() => setShown(!shown), fail)}>
                  {shown ? "Hide the report" : "See what's in it"}
                </Button>
              </span>
            )}
            {busy ? (
              <Button disabled={id === null} onClick={() => id !== null && api.checkStop(id).catch(fail)}>
                Stop
              </Button>
            ) : adding && good ? (
              <Button kind="primary" back onClick={onClose}>
                Back to adding the site
              </Button>
            ) : (
              <Button kind={firstProblem?.fix?.acts.length || good ? undefined : "primary"} onClick={() => run(ask)}>
                Check again
                <Glyph name="refresh" />
              </Button>
            )}
          </>
        )
      }
    >
      <div className="check">
        {!start && (
          <form
            className="ck-ask"
            onSubmit={(e) => {
              e.preventDefault();
              if (typed.trim() && !busy) run({ url: typed.trim() });
            }}
          >
            <label className="field">
              <span>Site address</span>
              <input className="input" value={typed} onChange={(e) => setTyped(e.target.value)} placeholder="https://example.com" autoComplete="url" spellCheck={false} />
            </label>
            <Button type="submit" kind={ask ? undefined : "primary"} disabled={!typed.trim() || busy}>
              Check
            </Button>
          </form>
        )}
        {/* Always there, so it is announced and the lines under it keep their place. */}
        <p className={`ck-said ${tone}`} role="status">
          {error ? null : c ? <Status tone={tone}>{c.said}</Status> : ask ? <Status tone="unknown">Checking…</Status> : null}
        </p>
        {error && (
          <p className="alert danger" role="alert">
            {error}
          </p>
        )}
        {shown && report !== null && (
          <section className="ck-report" id="ck-report" aria-label="The report">
            <p>This is all that gets copied.{c!.host && " It has the site’s address, so send it only to people who may know it."}</p>
            <pre tabIndex={0} role="region" aria-label="Report text">
              {report}
            </pre>
          </section>
        )}
        {groups.length > 0 && (
          // A stop of its own, so the keyboard can scroll it when no line has a button.
          <div className="check" tabIndex={0} role="group" aria-label="Steps">
            {groups.map(([g, steps]) => (
              <section key={g} aria-label={g === "computer" ? "This computer" : (c!.host ?? "The site")}>
                <h3>{g === "computer" ? "This computer" : c!.host}</h3>
                {steps.every((s) => s.detail === OFFLINE) ? (
                  <p className="ck-off">{OFFLINE}</p>
                ) : (
                  <ul>
                    {steps.map((s) => (
                      <Line
                        key={s.id}
                        step={s}
                        running={c!.now !== null && c!.steps[c!.now] === s}
                        open={open === s.id}
                        siteId={c!.site_id}
                        onToggle={() => setOpen(open === s.id ? null : s.id)}
                        onAct={act}
                      />
                    ))}
                  </ul>
                )}
              </section>
            ))}
          </div>
        )}
      </div>
    </Sheet>
  );
}
