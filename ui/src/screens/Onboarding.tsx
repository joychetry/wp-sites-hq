// SPDX-License-Identifier: GPL-3.0-or-later
// The first steps, in a full window without the sidebar: Welcome, your site, its first check, what was found, keeping
// watch, and the name on reports. Where the person is, is in the core, so closing the window loses nothing.
import "../styles/screens/onboarding.css";
import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, useAutostart, useMonitors, useSites, type AppSettings, type ReportBranding, type Site, type Step } from "../api";
import { ColorInput } from "../components/controls";
import { Toaster, Tooltips, toast } from "../components/feedback";
import { added, ImportSites } from "../components/ImportSites";
import { LogoField } from "../components/LogoField";
import { Rail, Themes, type Counts } from "../components/Rail";
import { SiteTile } from "../components/SiteTile";
import { AddSiteButton, Button, Glyph, Icon, Lockup, Status, type GlyphName } from "../components/ui";
import { demoSites } from "../demo";
import { findings, logOf, PARTS, useFirstCheck, type Go, type Part, type Read } from "../firstcheck";
import { attention, endings, securityFixes, summary, toFix, updatesOf, withMonitors } from "../fleet";
import { useStart } from "../start";
import { useTheme, type ThemeChoice } from "../theme";
import { FirstSite } from "./FirstSite";
import { Overview } from "./Overview";
import { picture } from "./Reports";

const fail = (e: unknown) => void toast(String(e), { tone: "danger" });

const STEPS: [Step, string][] = [
  ["site", "Your site"],
  ["read", "First check"],
  ["found", "What we found"],
  ["watch", "Keep watch"],
  ["brand", "Your reports"],
];

type Theme = { choice: ThemeChoice; setChoice: (t: ThemeChoice) => void };
type FrameProps = Theme & { step: Step; strip?: ReactNode; back: () => void; note?: string; skip: ReactNode; next?: ReactNode; children: ReactNode };

function Frame({ step, strip, back, note, skip, next, children, ...theme }: FrameProps) {
  const at = STEPS.findIndex(([s]) => s === step);
  return (
    <div className="ob">
      <div>
        <header className="ob-top">
          <Lockup />
          <ol className="jobsteps" aria-label="Setup steps">
            {STEPS.map(([id, label], i) => (
              <li key={id} className={i < at ? "done" : undefined} aria-current={i === at ? "step" : undefined}>
                <i aria-hidden="true">{i < at ? <Glyph name="check" /> : i + 1}</i>
                <span>{label}</span>
                {i < at && <span className="sr-only">, done</span>}
              </li>
            ))}
          </ol>
          <Themes {...theme} />
        </header>
        {strip}
      </div>
      <main className="ob-main" id="content" tabIndex={-1}>
        {children}
      </main>
      <footer className="ob-foot">
        <Button back onClick={back}>
          Back
        </Button>
        <span className="grow">{note}</span>
        {skip}
        {next}
      </footer>
    </div>
  );
}

/* ---- Welcome ---- */

const CHOICES: [ThemeChoice, string, GlyphName][] = [
  ["system", "Like my computer", "monitor"],
  ["light", "Light", "sun"],
  ["dark", "Dark", "moon"],
];
const NOTHING = () => {};

/** The app itself with the demo sites, in the theme that is picked. It is a picture: nothing in it can be used or read out. */
function Preview(theme: Theme) {
  const [d] = useState(demoSites);
  const sites = withMonitors(d.sites, d.monitors);
  const inventory = new Map(d.inventory.map((i) => [i.site_id, i]));
  const waiting = sites.flatMap((s) => updatesOf(s, inventory.get(s.id)));
  const needs = sites.filter(attention).length;
  const fixes = securityFixes(d.security);
  const { lead, rest } = summary(sites);
  const counts: Counts = {
    Overview: { n: toFix(needs, endings(sites, d.monitors).length, fixes, 0, waiting.length), say: "", alert: true },
    Sites: { n: needs, say: "", alert: true },
    Updates: { n: waiting.length, say: "" },
    Monitoring: { n: sites.filter((s) => s.health === "down").length, say: "", alert: true },
    Security: { n: fixes, say: "", alert: true },
  };
  return (
    <div className="mini" inert>
      <div className="app">
        <Rail section="Overview" onGo={NOTHING} counts={counts} {...theme} />
        <div className="main">
          <div className="top">
            <span className="input scope sm">
              All sites ({sites.length})
              <Glyph name="chevron-down" />
            </span>
            <p className="fresh">
              <span className="pill">
                <span className="pulse" />
                Checked just now
              </span>
              <span className="pill warning">
                {needs} sites need attention
                <Glyph name="alert" />
              </span>
            </p>
          </div>
          <div className="body">
            <div className="phead">
              <div>
                <h1>Overview</h1>
                <p>
                  {lead} {rest}
                </p>
              </div>
              <AddSiteButton onClick={NOTHING} />
            </div>
            <Overview sites={sites} waiting={waiting} reports={d.security} monitors={d.monitors} feed={d.activity} onOpen={NOTHING} onCheck={async () => {}} onSignInAgain={NOTHING} onAdd={NOTHING} onGo={NOTHING} />
          </div>
        </div>
      </div>
    </div>
  );
}

function Welcome({ choice, setChoice }: Theme) {
  const { save, openDemo } = useStart();
  return (
    <div className="wel">
      <main className="wel-l" id="content" tabIndex={-1}>
        <Lockup />
        <h1 id="ob-h" tabIndex={-1}>
          Every WordPress site you run, in one app
        </h1>
        <p className="ob-lead">See which sites are down, out of date or unsafe, and fix them from one place.</p>
        <div className="wel-acts">
          <Button kind="primary" arrow onClick={() => save({ step: "site" })}>
            Add your first site
          </Button>
          <Button onClick={openDemo}>Look around with demo sites</Button>
        </div>
        <div className="wel-foot">
          <div className="segmented" role="group" aria-label="Theme">
            {CHOICES.map(([t, label, icon]) => (
              <button key={t} type="button" aria-pressed={choice === t} onClick={() => setChoice(t)}>
                {label}
                <Glyph name={icon} />
              </button>
            ))}
          </div>
          <p>
            <Glyph name="lock" />
            <span>No account needed. Your sign-ins are encrypted and stay on this computer.</span>
          </p>
        </div>
      </main>
      <div className="wel-r" aria-hidden="true">
        <Preview choice={choice} setChoice={setChoice} />
      </div>
    </div>
  );
}

/* ---- First check ---- */

const DOING: Record<Part, [string, string]> = {
  home: ["Home page", "Opening it as a visitor would"],
  updates: ["Updates", "Asking the site which versions it runs"],
  security: ["Security", "Comparing each version with public lists of known problems"],
};
const DOT = { warn: "warning", na: "unknown" } as const;

function FirstCheck({ site, state, read, over }: { site?: Site } & ReturnType<typeof useFirstCheck>) {
  return (
    <div className="rd">
      <div>
        {site && <SiteTile site={site} size="lg" />}
        <h1 id="ob-h" tabIndex={-1}>
          {!site ? "Reading your site" : over ? `${site.name} is read` : `Reading ${site.name}`}
        </h1>
        {site && <p className="host">{site.url.replace(/^https?:\/\//, "")}</p>}
        <p className="ob-lead">While it is open, the app checks the home page every 5 minutes and looks for known security problems once a day.</p>
      </div>
      <ol className="log">
        {PARTS.map((p) => {
          const [title, doing] = DOING[p];
          const s = site ? state[p] : "wait";
          const log = s === "done" ? logOf(p, site!, read) : null;
          return (
            <li key={p} className={log?.tone ?? s} aria-busy={s === "now" || undefined}>
              <span className="dot" aria-hidden="true">
                {log ? log.tone === "done" ? <Glyph name="check" /> : <Icon tone={DOT[log.tone]} /> : s === "now" && <Glyph name="loader" />}
              </span>
              <div>
                <h2>{title}</h2>
                {log ? (
                  <ul>
                    {log.rows.map(([what, answer]) => (
                      <li key={what}>
                        {what} <b>{answer}</b>
                      </li>
                    ))}
                  </ul>
                ) : (
                  s === "now" && (
                    <ul>
                      <li>{doing}</li>
                    </ul>
                  )
                )}
              </div>
            </li>
          );
        })}
      </ol>
      <p className="sr-only" role="status">
        {over ? "The first check is done." : PARTS.filter((p) => state[p] === "done").map((p) => `${DOING[p][0]} read.`).join(" ")}
      </p>
    </div>
  );
}

/* ---- What we found ---- */

function Found({ site, read, onGo, onImport }: { site: Site; read: Read; onGo: (g: Go) => void; onImport: () => void }) {
  const { lead, rows } = findings(site, read);
  return (
    <div className="fd">
      <div className="fd-lead">
        <span className={`n ${lead.tone}`}>
          <Icon tone={lead.tone} />
        </span>
        <div>
          <h1 id="ob-h" tabIndex={-1}>
            {lead.title}
          </h1>
          <p className="ob-lead">{lead.text}</p>
        </div>
        {lead.go && (
          <Button kind="primary" arrow onClick={() => onGo(lead.go!)}>
            {lead.go.label}
          </Button>
        )}
      </div>
      <ul className="fd-rows">
        {rows.map((r) => (
          <li key={r.title}>
            <span className={`n ${r.count ? "" : r.tone}`}>{r.count ?? <Icon tone={r.tone} />}</span>
            <span>
              <b>{r.title}</b>
              <small>{r.text}</small>
            </span>
            {r.go && (
              <Button small arrow onClick={() => onGo(r.go!)}>
                {r.go.label}
              </Button>
            )}
          </li>
        ))}
      </ul>
      <p className="fd-more">
        <span>Look after more sites?</span>
        <button type="button" className="link" onClick={onImport}>
          Import them from a file
        </button>
      </p>
    </div>
  );
}

/* ---- Keep watch ---- */

/** Minutes between two checks of a home page (crates/core/src/monitor.rs). */
const EVERY = 5;
const hour = (h: number) => `${String(Math.floor(h)).padStart(2, "0")}:${h % 1 ? "30" : "00"}`;

function Day({ on }: { on: boolean }) {
  const [from, to, what] = on ? [8, 18.5, "Computer on"] : [10, 12.5, "App open"];
  const x = (h: number) => 8 + (h / 24) * 404;
  const checks = ((to - from) * 60) / EVERY;
  const said = `${what}, ${hour(from)} to ${hour(to)}`;
  return (
    <figure>
      <figcaption>
        When your sites are checked <span>an example day, hours</span>
      </figcaption>
      <svg viewBox="0 0 420 84" role="img" aria-label={`${said}: ${checks} checks, one every ${EVERY} minutes.`}>
        <rect x={x(0)} y="26" width="404" height="22" rx="4" fill="none" stroke="var(--line-ui)" strokeDasharray="3 3" />
        <rect x={x(from)} y="26" width={x(to) - x(from)} height="22" rx="4" fill="var(--k-plugin)" />
        <text className="e" x={x((from + to) / 2)} y="16" textAnchor="middle">
          {said}
        </text>
        {[0, 6, 12, 18, 24].map((h) => (
          <text key={h} x={x(h)} y="68" textAnchor={h === 0 ? "start" : h === 24 ? "end" : "middle"}>
            {hour(h)}
          </text>
        ))}
      </svg>
      <p>
        {checks} checks that day. Trouble at 15:00 is noticed {on ? "within minutes" : "the next time you open the app"}.
      </p>
    </figure>
  );
}

function Watch({ site }: { site?: Site }) {
  const auto = useAutostart();
  const [refused, setRefused] = useState<string | null>(null);
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [test, setTest] = useState<"" | "sending" | "sent" | "saw" | "blocked">("");
  const [canOpen, setCanOpen] = useState(false);
  useEffect(() => {
    api.appSettings().then(setSettings, fail);
    api.noticeSettings(false).then(setCanOpen, () => {});
  }, []);
  const start = (on: boolean) => {
    setRefused(null);
    auto.set(on).catch((e) => setRefused(String(e)));
  };
  const notify = (down: boolean) => {
    setTest("");
    const next = { ...settings!, notices: { ...settings!.notices, down } };
    setSettings(next);
    api.saveAppSettings(next).then(setSettings, (e) => {
      setSettings(settings);
      fail(e);
    });
  };
  const send = () => {
    setTest("sending");
    api.testNotice().then(() => setTest("sent"), () => setTest("blocked"));
  };
  const on = settings?.notices.down ?? true;
  const why = refused ?? auto.error;
  return (
    <div className="kw">
      <div>
        <h1 id="ob-h" tabIndex={-1}>
          Keep watch while you work
        </h1>
        <p className="ob-lead">The app checks your sites only while it runs on this computer. Choose how much it does by itself.</p>
        <div className="kw-set">
          <div>
            <input type="checkbox" role="switch" id="kw-start" aria-describedby="kw-start-d" checked={auto.on === true} disabled={auto.on === null || auto.busy} onChange={(e) => start(e.target.checked)} />
            <label htmlFor="kw-start">Start with this computer</label>
            <p id="kw-start-d">It starts without a window. Its icon sits near the clock.</p>
            <div className="extra" role="alert">
              {why && (
                <p className="callout danger">
                  <Glyph name="alert" />
                  <span>
                    <b>Your computer didn&rsquo;t allow this.</b> {why} You can also add WP Sites HQ to the start-up apps in your system&rsquo;s settings.
                  </span>
                </p>
              )}
            </div>
          </div>
          <div>
            <input type="checkbox" role="switch" id="kw-notify" aria-describedby="kw-notify-d" checked={on} disabled={!settings} onChange={(e) => notify(e.target.checked)} />
            <label htmlFor="kw-notify">Tell me when a site goes down or comes back</label>
            <p id="kw-notify-d">A desktop notice, after three failed checks in a row. One notice for each time, not one for each check. Alerts by email, Slack, Discord or Telegram can be added later in Settings.</p>
            {on && (
              <div className="extra">
                <div className="row" role="status">
                  {test === "sent" && <Status tone="ok">Sent. Did you see it?</Status>}
                  {test === "saw" && <Status tone="ok">Notices work on this computer</Status>}
                  {test === "sent" ? (
                    <>
                      <Button small onClick={() => setTest("saw")}>
                        Yes
                      </Button>
                      <Button small onClick={() => setTest("blocked")}>
                        No
                      </Button>
                    </>
                  ) : (
                    test !== "saw" && (
                      <Button small disabled={test === "sending"} onClick={send}>
                        Send a test notice
                      </Button>
                    )
                  )}
                </div>
                <div role="status">
                  {test === "blocked" && (
                    <div className="callout warning">
                      <Glyph name="alert" />
                      <div>
                        <b>Your computer may be hiding notices.</b> Allow them for WP Sites HQ in your system&rsquo;s notification settings, and check that Do Not Disturb is off.
                        {canOpen && (
                          <div>
                            <Button small onClick={() => api.noticeSettings(true).catch(fail)}>
                              Open notification settings
                              <Glyph name="external" />
                            </Button>
                          </div>
                        )}
                      </div>
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>
        </div>
      </div>
      <div className="kw-see">
        <Day on={auto.on === true} />
        <figure>
          <figcaption>What a notice looks like</figcaption>
          <div className={on ? "osn" : "osn off"}>
            <svg viewBox="0 0 256 256" aria-hidden="true">
              <rect width="256" height="256" rx="58" fill="#01824C" />
              <g transform="translate(48.64 48.64) scale(0.62)" fill="#ffffff">
                <path d="M30 126A88 88 0 1 0 206 126A88 88 0 1 0 30 126ZM66 126A52 52 0 1 0 170 126A52 52 0 1 0 66 126Z" fillRule="evenodd" />
                <path d="M118 178H210A18 18 0 0 1 210 214H118Z" />
              </g>
            </svg>
            <b>{site?.name ?? "Corner Bakery"} is down</b>
            <time>15:02</time>
            <span>The server didn&rsquo;t answer.</span>
          </div>
          {!on && <p>Off. You see it on Overview when you open the app.</p>}
        </figure>
      </div>
    </div>
  );
}

/* ---- Your reports ---- */

function Brand({ brand, onChange }: { brand: ReportBranding | null; onChange: (change: Partial<ReportBranding>) => void }) {
  const [page, setPage] = useState<string | null>(null);
  useEffect(() => {
    if (!brand) return;
    let live = true;
    const t = setTimeout(() => api.reportExample({ ...brand, name: brand.name.trim() || "Your business name" }).then((p) => live && setPage(p), () => {}), page ? 250 : 0);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [brand]);
  return (
    <div className="my">
      <div>
        <h1 id="ob-h" tabIndex={-1}>
          Put your name on client reports
        </h1>
        <p className="ob-lead">Send clients a monthly report? It carries your brand, not ours. If not, skip this.</p>
        {brand && (
          <div className="my-f">
            <label className="field">
              <span>Business name</span>
              <input className="input" maxLength={120} value={brand.name} placeholder="For example, Studio North" onChange={(e) => onChange({ name: e.target.value })} />
            </label>
            <LogoField client={null} logo={brand.logo} onChange={(logo) => onChange({ logo })} />
            <div className="field">
              <span>Accent colour</span>
              <ColorInput label="Accent colour" value={brand.accent} onChange={(accent) => onChange({ accent })} />
            </div>
          </div>
        )}
      </div>
      <div className="my-p">
        <span className="tag">Example report</span>
        {page && <img className="paper" src={picture(page)} alt="The first page of an example report with your name, logo and colour" />}
      </div>
    </div>
  );
}

/* ---- The steps ---- */

export function Onboarding({ resumed }: { resumed: boolean }) {
  const { at, save, finish } = useStart();
  const theme = useTheme();
  const { sites } = useSites();
  const monitors = useMonitors();
  // Just connected: here before the list of sites says so.
  const [fresh, setFresh] = useState<Site>();
  const [stopped, setStopped] = useState(resumed);
  const [importing, setImporting] = useState(false);
  const [brand, setBrand] = useState<ReportBranding | null>(null);
  const [saving, setSaving] = useState(false);
  const step = at.step;
  const listed = sites?.find((s) => s.id === at.site_id);
  const seen = useRef<number | null>(null);
  if (listed) seen.current = listed.id;
  const site = listed ? withMonitors([listed], monitors ?? [])[0] : fresh && fresh.id === at.site_id && seen.current !== fresh.id ? fresh : undefined;
  const check = useFirstCheck(site, step !== "site" && step !== "welcome");

  // Removed while it was read: there is nothing to go on with, so back to adding one.
  const gone = sites !== null && at.site_id !== null && !site;
  useEffect(() => {
    if (!gone) return;
    if (step === "read" || step === "found") {
      save({ step: "site", site_id: null, url: "" });
      toast("That site was removed. Add another one, or skip this for now.", { tone: "info", stay: true });
    } else save({ site_id: null });
  }, [gone, step]);

  const first = useRef(true);
  useEffect(() => {
    // Every step starts at its heading. Not at the very start of the app: nothing was pressed yet.
    if (first.current) first.current = false;
    else document.getElementById("ob-h")?.focus();
    document.getElementById("content")?.scrollTo?.(0, 0);
  }, [step]);
  useEffect(() => {
    if (step === "brand" && !brand) api.reportBranding().then(setBrand, fail);
  }, [step]);

  const to = (s: Step) => {
    setStopped(false);
    save({ step: s });
  };
  const connected = (s: Site) => {
    setFresh(s);
    setStopped(false);
    save({ step: "read", site_id: s.id, url: s.url });
  };
  const go = (g: Go) => (g.link ? api.openLink(site!.url.replace(/\/+$/, "") + g.link, site!.id).catch(fail) : finish(g.open));
  const saveBrand = async () => {
    setSaving(true);
    try {
      if (brand) {
        const s = await api.appSettings();
        await api.saveAppSettings({ ...s, report_name: brand.name.trim(), report_accent: brand.accent });
      }
      finish();
    } catch (e) {
      fail(e);
      setSaving(false);
    }
  };

  const skip = (label: string, run: () => void) => (
    <Button className="ghost" onClick={run}>
      {label}
    </Button>
  );
  const strip = stopped && step !== "welcome" && (
    <div className="resumed" role="status">
      <span>
        You stopped here last time.{" "}
        {step === "site" ? (at.url ? "The address is saved." : "") : "Everything before this step is saved."}
      </span>
      <button
        type="button"
        className="link"
        onClick={() => {
          setStopped(false);
          save({ step: "welcome", url: "", site_id: null });
        }}
      >
        Start again
      </button>
    </div>
  );
  const frame = { step, strip, ...theme };

  let body;
  if (step === "site")
    body = (
      <Frame {...frame} back={() => to("welcome")} skip={skip("Skip for now", () => finish())}>
        <FirstSite site={site} onConnected={connected} />
      </Frame>
    );
  else if (step === "read" || (step === "found" && !(site && check.over)))
    body = (
      <Frame
        {...frame}
        step="read"
        back={() => to("site")}
        note={check.over ? "" : "You can go on. The check carries on by itself."}
        skip={skip("Skip", () => to("watch"))}
        next={
          <Button kind="primary" arrow disabled={!check.over} onClick={() => to("found")}>
            See what we found
          </Button>
        }
      >
        <FirstCheck site={site} {...check} />
      </Frame>
    );
  else if (step === "found")
    body = (
      <Frame
        {...frame}
        back={() => to("read")}
        skip={skip("Skip the rest", () => finish())}
        next={
          <Button kind={findings(site!, check.read).lead.go ? undefined : "primary"} arrow onClick={() => to("watch")}>
            Continue
          </Button>
        }
      >
        <Found site={site!} read={check.read} onGo={go} onImport={() => setImporting(true)} />
      </Frame>
    );
  else if (step === "watch")
    body = (
      <Frame
        {...frame}
        back={() => to(site ? "found" : "site")}
        note="You can change both in Settings."
        skip={skip("Skip the rest", () => finish())}
        next={
          <Button kind="primary" arrow onClick={() => to("brand")}>
            Continue
          </Button>
        }
      >
        <Watch site={site} />
      </Frame>
    );
  else if (step === "brand")
    body = (
      <Frame
        {...frame}
        back={() => to("watch")}
        note="Optional. You find this again under Reports."
        skip={skip("Skip", () => finish())}
        next={
          <Button kind="primary" arrow disabled={saving} onClick={saveBrand}>
            Save and finish
          </Button>
        }
      >
        <Brand brand={brand} onChange={(c) => setBrand((b) => b && { ...b, ...c })} />
      </Frame>
    );
  else body = <Welcome {...theme} />;
  return (
    <>
      {body}
      {importing && (
        <ImportSites
          onClose={() => setImporting(false)}
          onAdded={(n) => {
            setImporting(false);
            toast(added(n), { action: { label: "Open Sites", run: () => finish({ section: "Sites" }) } });
          }}
        />
      )}
      <Toaster />
      <Tooltips />
    </>
  );
}
