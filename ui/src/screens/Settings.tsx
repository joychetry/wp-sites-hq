// SPDX-License-Identifier: GPL-3.0-or-later
// Settings: how the app looks (remembered on this computer), where report numbers come from,
// Search Console and AgentedSEO, and your site list in and out.
import { FilePicker, Slider } from "../components/controls";
import { useEffect, useState, type ReactNode, type RefObject } from "react";
import "../styles/screens/settings.css";
import { api, useAppUpdate, useAutostart, useBackups, useRules, type AppSettings, type GscStatus, type Imported, type Rule, type Site, type SiteInventory } from "../api";
import { BeforeUpdates, KeepBackups, MoveBackups, OpenBackupFolder } from "../components/BackupFolder";
import { LeaveOut } from "../components/LeaveOut";
import { Channels } from "../components/Channels";
import { fileSize } from "../components/MediaPicker";
import { PictureSettings } from "../components/Pictures";
import { RecoveryKeySheet } from "../components/RecoveryKey";
import { AutoNote, autoSites, stopIgnoring } from "../components/Held";
import type { PlanRow } from "../components/JobSheet";
import { draftOf, draftProblem, RuleFields } from "../components/RuleFields";
import { Button, Glyph, type GlyphName } from "../components/ui";
import { Sheet } from "../components/Sheet";
import { toast } from "../components/feedback";
import { Page } from "../components/page";
import { signIn, useSignIns } from "../signins";
import { useStart } from "../start";
import { setTextSize, textSize, type Density, type ThemeChoice } from "../theme";
import { day, dayTime } from "../format";

/** What an import did, in a sentence or two. */
export function importNote(r: Imported): string {
  const n = (k: number, one: string, many: string) => `${k} ${k === 1 ? one : many}`;
  const parts = [n(r.sites, "site", "sites") + " updated", n(r.clients, "client", "clients") + " added", n(r.costs, "cost or charge", "costs and charges") + " added", ...(r.update_rules ? [n(r.update_rules, "update rule", "update rules") + " added"] : [])];
  const missing = r.not_connected.length
    ? ` Not connected here, so left out: ${r.not_connected.join(", ")}. Add them with Add a site, then import again.`
    : "";
  return `Imported: ${parts.join(", ")}.${missing}`;
}

const fail = (e: unknown) => toast(String(e), { tone: "danger" });

/** A card with an icon and a title in its head. */
function Card({ icon, title, id, children }: { icon: GlyphName; title: string; id: string; children: ReactNode }) {
  return (
    <section className="card" aria-labelledby={id}>
      <div className="card-head">
        <h2 id={id}>
          <Glyph name={icon} />
          {title}
        </h2>
      </div>
      <div className="card-body">{children}</div>
    </section>
  );
}

/** The switch shows the system's own setting, read each time Settings opens. */
function ThisComputer() {
  const { on, error, busy, set, reload } = useAutostart();
  const change = (want: boolean) =>
    set(want).then(() => toast(want ? "WP Sites HQ now starts with this computer." : "WP Sites HQ no longer starts with this computer."), fail);
  return (
    <Card icon="monitor" title="This computer" id="set-computer">
      <div className="dsrc">
        <input type="checkbox" role="switch" id="pc-start" aria-describedby="pc-start-d" checked={on === true} disabled={on === null || busy} onChange={(e) => change(e.target.checked)} />
        <div>
          <label htmlFor="pc-start">Start WP Sites HQ when this computer starts</label>
          <span id="pc-start-d">{error ?? "It starts in the tray, without its window, and begins checking your sites."}</span>
        </div>
        {error && (
          <Button small onClick={reload}>
            Try again
          </Button>
        )}
      </div>
    </Card>
  );
}

/** The first steps again, and their list on Overview. */
function Setup() {
  const { at, save } = useStart();
  return (
    <Card icon="check-circle" title="Setup list" id="set-setup">
      <div className="dsrc">
        <input type="checkbox" role="switch" id="su-show" checked={!at.hidden} onChange={(e) => save({ hidden: !e.target.checked })} />
        <div>
          <label htmlFor="su-show">Show the setup list on Overview</label>
        </div>
      </div>
      <div className="row acts-row">
        <Button small onClick={() => save({ step: "welcome", url: "", site_id: null, hidden: false })}>
          Go through the first steps again
        </Button>
      </div>
    </Card>
  );
}

function YourData() {
  const [busy, setBusy] = useState(false);
  const exportAs = async (csv: boolean) => {
    setBusy(true);
    try {
      const path = await api.exportSites(csv);
      toast(`Saved ${path}`, { action: { label: "Show in folder", icon: "folder", run: () => api.showFile(path).catch(fail) } });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  const importFile = async (file: File | undefined) => {
    if (!file) return;
    setBusy(true);
    try {
      const r = await api.importSites(await file.text());
      // A list of sites left out is worth reading at leisure.
      toast(importNote(r), { stay: r.not_connected.length > 0 });
    } catch (e) {
      fail(e);
    } finally {
      setBusy(false);
    }
  };
  return (
    <Card icon="folder" title="Your data" id="set-data">
      <p className="hint">
        Take your sites, groups, tags, notes, clients and costs with you, or bring them in from another computer. Exports go into
        Downloads; passwords and sign-ins never go in the file. CSV has the site list only, for a spreadsheet.
      </p>
      <div className="row acts-row">
        <Button small disabled={busy} onClick={() => exportAs(false)}>
          Export as JSON
          <Glyph name="download" />
        </Button>
        <Button small disabled={busy} onClick={() => exportAs(true)}>
          Export as CSV
          <Glyph name="download" />
        </Button>
        <FilePicker label="Import a JSON or CSV file" accept=".json,.csv,application/json,text/csv" disabled={busy} onFile={importFile} hint="" />
      </div>
    </Card>
  );
}

/** The search numbers reports may add. Both integrations start off. */
function useReportSettings() {
  const [s, setS] = useState<AppSettings | null>(null);
  const [gsc, setGsc] = useState<GscStatus | null>(null);
  const [busy, setBusy] = useState(false);
  // The Google sign-in may have been started before this page was left, and end after it was opened again.
  const google = !!useSignIns().google;
  useEffect(() => {
    api.appSettings().then(setS, fail);
  }, []);
  useEffect(() => {
    if (!google) api.gscStatus().then(setGsc, () => {});
  }, [google]);
  const run = async (what: () => Promise<unknown>, done?: string) => {
    setBusy(true);
    try {
      await what();
      if (done) toast(done);
      return true;
    } catch (e) {
      fail(e);
      return false;
    } finally {
      setBusy(false);
    }
  };
  const connectGoogle = () => signIn("google", api.gscConnect, (g) => (setGsc(g), toast("Connected to Search Console.")), fail);
  const save = (next: AppSettings, done = "Saved.") =>
    run(async () => {
      setS(await api.saveAppSettings(next));
      setGsc(await api.gscStatus());
    }, done);
  return { s, setS, gsc, setGsc, busy: busy || google, google, connectGoogle, run, save };
}
type ReportSettings = ReturnType<typeof useReportSettings>;

function Reports({ onReports }: { onReports: () => void }) {
  return (
    <Card icon="file" title="Reports" id="set-reports">
      <p className="hint">Your logo, business name, colour and contact line are on the report itself: open a client&rsquo;s report, then Branding. You see each change on the real pages.</p>
      <div className="row acts-row">
        <Button small arrow onClick={onReports}>
          Open Reports
        </Button>
      </div>
    </Card>
  );
}

function DataSources({ s, setS, gsc, setGsc, busy, google, connectGoogle, run, save }: ReportSettings & { s: AppSettings }) {
  const [setup, setSetup] = useState(false);
  const [client, setClient] = useState({ id: "", secret: "" });
  const gscLine = !s.search_console
    ? "Clicks and searches for each site. Nothing is sent to Google while this is off."
    : gsc?.connected
      ? "Your Google account is connected, read only."
      : gsc?.client
        ? "Your Google client is saved. Connect your Google account next."
        : "Needs your own Google client. Set it up to start.";
  return (
    <Card icon="chart" title="Data sources" id="set-sources">
      <div className="dsrc">
        <input
          type="checkbox"
          role="switch"
          id="ds-seo"
          aria-describedby="ds-seo-d"
          checked={s.agentedseo}
          disabled={busy}
          onChange={(e) => save({ ...s, agentedseo: e.target.checked }, e.target.checked ? "AgentedSEO numbers go into reports for sites that have it." : "AgentedSEO is off.")}
        />
        <div>
          <label htmlFor="ds-seo">Read SEO numbers from AgentedSEO</label>
          <span id="ds-seo-d">On sites that have it installed.</span>
        </div>
      </div>
      <div className="dsrc">
        <input
          type="checkbox"
          role="switch"
          id="ds-gsc"
          aria-describedby="ds-gsc-d"
          checked={s.search_console}
          disabled={busy}
          onChange={(e) => {
            const on = e.target.checked;
            // Without a Google client nothing would work yet: the switch turns on from the dialog's Save and connect.
            if (on && !gsc?.client) return setSetup(true);
            save({ ...s, search_console: on }, on ? "Search Console is on." : "Search Console is off.");
          }}
        />
        <div>
          <label htmlFor="ds-gsc">Add Google Search Console to reports</label>
          <span id="ds-gsc-d">{gscLine}</span>
          {s.search_console && gsc?.client && (
            <div className="row acts-row">
              {!gsc.connected && (
                <Button arrow small kind="primary" disabled={busy} onClick={connectGoogle}>
                  Connect your Google account
                </Button>
              )}
              <Button small className="ghost" disabled={busy} onClick={() => run(async () => setGsc(await api.gscForget()), "Removed the Google client and sign-in from this computer.")}>
                Remove the Google client
              </Button>
            </div>
          )}
          {google && <span>Finish signing in to Google in your browser.</span>}
        </div>
        {s.search_console && gsc && !gsc.client && (
          <Button small onClick={() => setSetup(true)}>
            Set up
          </Button>
        )}
      </div>
      {setup && (
        <Sheet
          asks
          dialog
          title="Google Search Console"
          icon={
            <span className="tile neutral">
              <Glyph name="chart" />
            </span>
          }
          intro="Connect your own Google Cloud project, so reports can read clicks and searches."
          onClose={() => setSetup(false)}
          footer={
            <>
              <Button onClick={() => setSetup(false)}>Close without saving</Button>
              <Button
                kind="primary"
                arrow
                disabled={busy || !client.id.trim() || !client.secret.trim()}
                onClick={() =>
                  run(async () => {
                    setGsc(await api.gscSetClient(client.id, client.secret));
                    if (!s.search_console) setS(await api.saveAppSettings({ ...s, search_console: true }));
                    setSetup(false);
                  }).then((ok) => void (ok && connectGoogle()))
                }
              >
                Save and connect
              </Button>
            </>
          }
        >
          <p className="callout">
            <Glyph name="info" />
            <span>Make an OAuth client of the Desktop app type in Google Cloud, with the Search Console API turned on, then paste its ID and secret here.</span>
          </p>
          <label className="field">
            <span>Google client ID</span>
            <input className="input mono" spellCheck={false} autoComplete="off" value={client.id} onChange={(e) => setClient({ ...client, id: e.target.value })} />
          </label>
          <div className="field">
            <label className="field">
              <span>Google client secret</span>
              <input className="input" type="password" autoComplete="off" aria-describedby="gsc-kept" value={client.secret} onChange={(e) => setClient({ ...client, secret: e.target.value })} />
            </label>
            <small className="lockline" id="gsc-kept">
              <Glyph name="lock" />
              Encrypted on this computer.
            </small>
          </div>
        </Sheet>
      )}
    </Card>
  );
}

const NOTICES: [keyof AppSettings["notices"], string][] = [
  ["down", "A site goes down or comes back"],
  ["vulnerability", "A new vulnerability"],
  ["certificate", "A certificate is about to end"],
  ["domain", "A domain is about to end"],
  ["sign_in", "A site needs a new sign-in"],
  ["backup", "Backups fail or stop happening"],
  ["report", "A client's report waits for you"],
  ["looks", "A site looks different after updates that ran by themselves"],
];

function Notices({ s, busy, save }: ReportSettings & { s: AppSettings }) {
  const [sending, setSending] = useState(false);
  const test = async () => {
    setSending(true);
    await api.testNotice().then(() => toast("Test notice sent."), fail);
    setSending(false);
  };
  return (
    <Card icon="bell" title="Notices" id="set-notices">
      <p className="hint">Shown on this computer while WP Sites HQ runs. What you turn off here is still listed under Alerts.</p>
      {NOTICES.map(([kind, label]) => (
        <div className="dsrc" key={kind}>
          <input type="checkbox" role="switch" id={`nt-${kind}`} checked={s.notices[kind]} disabled={busy} onChange={(e) => save({ ...s, notices: { ...s.notices, [kind]: e.target.checked } })} />
          <div>
            <label htmlFor={`nt-${kind}`}>{label}</label>
          </div>
        </div>
      ))}
      <div className="row acts-row">
        <Button small disabled={sending} onClick={test}>
          Send a test notice
          <Glyph name="bell" />
        </Button>
      </div>
    </Card>
  );
}

type Rulers = { sites: Site[]; inventory: Map<number, SiteInventory>; onPlan: (title: string, rows: PlanRow[]) => void };

/** Which updates wait, until when, and what is never updated. */
function UpdateRules({ s, busy, save, sites, inventory, onPlan }: ReportSettings & { s: AppSettings } & Rulers) {
  const start = () => ({ ...draftOf(s.update_wait, s.update_window), fixes: !s.update_wait_fixes });
  const [d, setD] = useState(start);
  const [bad, setBad] = useState(false);
  const changed = JSON.stringify(d) !== JSON.stringify(start());
  const problem = draftProblem(d, bad);
  return (
    <Card icon="clock" title="Update rules" id="set-rules">
      <p className="hint">For every site. One site can have its own under Sites. AI apps keep to these rules and can&rsquo;t change them.</p>
      <RuleFields value={d} onChange={(next) => setD({ ...d, ...next })} onBad={setBad} fixes={{ on: d.fixes, set: (fixes) => setD({ ...d, fixes }) }} />
      <div className="row acts-row">
        <Button
          small
          kind="primary"
          disabled={busy || !changed || !!problem}
          onClick={() => save({ ...s, update_wait: Number(d.wait), update_wait_fixes: !d.fixes, update_window: d.window }, "Saved the update rules.")}
        >
          Save the update rules
        </Button>
        <span className="err" role="status">
          {problem}
        </span>
      </div>
      <Ignored sites={sites} inventory={inventory} onPlan={onPlan} />
    </Card>
  );
}

function Ignored({ sites, inventory, onPlan }: Rulers) {
  const { data, error } = useRules();
  const list = (data?.rules ?? []).filter((r) => r.rule === "ignore");
  const where = (r: Rule) => (r.site_id === null ? "On every site" : `On ${sites.find((s) => s.id === r.site_id)?.name ?? "a site you removed"}`);
  return (
    <section className="ignored" aria-labelledby="set-ignored">
      <h3 id="set-ignored">Ignored</h3>
      {error ? (
        <p className="hint" role="alert">
          The list didn&rsquo;t load. {error}
        </p>
      ) : list.length === 0 ? (
        <p className="hint">{data ? "You aren't ignoring anything." : "Reading the list"}</p>
      ) : (
        <ul>
          {list.map((r) => (
            <li key={r.id}>
              <span>
                <b>
                  {r.name} {r.version}
                </b>
                <small>
                  {where(r)}, {r.version ? "only this version" : "every version"}
                </small>
              </span>
              <Button small aria-label={`Stop ignoring ${[r.name, r.version].filter(Boolean).join(" ")}: ${where(r)}`} onClick={() => stopIgnoring(r.name, [r.id])}>
                Stop ignoring
              </Button>
              {r.kind !== "core" && <AutoNote name={r.name} plugin={r.kind === "plugin" ? r.package : undefined} on={autoSites(sites, inventory, r.kind, r.package, r.site_id)} onPlan={onPlan} />}
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}

function Choice<T extends string>({ label, value, options, onChange }: {
  label: string;
  value: T;
  options: [T, string, GlyphName?][];
  onChange: (v: T) => void;
}) {
  return (
    <div className="segmented inline" role="group" aria-label={label}>
      {options.map(([v, text, icon]) => (
        <button key={v} type="button" aria-pressed={v === value} onClick={() => onChange(v)}>
          {text}
          {icon && <Glyph name={icon} />}
        </button>
      ))}
    </div>
  );
}

const mb = (n: number) => `${(n / 1048576).toFixed(1)} MB`;

/**
 * New versions come from GitHub Releases, signed. Off by default a click installs; with "Install updates
 * automatically" on, the app downloads in the background and installs when nothing is running (see App).
 */
function AppUpdate({ s, save, saving }: { s: AppSettings | null; save: ReportSettings["save"]; saving: boolean }) {
  const { data: st, reload } = useAppUpdate();
  const [busy, setBusy] = useState<"check" | "install" | null>(null);
  const check = async () => {
    setBusy("check");
    try {
      if (!(await api.updateCheck()).found) toast("You have the newest version of WP Sites HQ.");
      reload();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  // A successful install restarts the app, so only a failure comes back.
  const install = async () => {
    setBusy("install");
    try {
      await api.updateInstall();
    } catch (e) {
      fail(e);
    } finally {
      setBusy(null);
    }
  };
  const found = st?.found;
  const progress = st?.progress;
  return (
    <Card icon="refresh" title="Updates for WP Sites HQ" id="set-app">
      <p className="hint">
        New versions come from the WP Sites HQ releases on GitHub. Each one is signed, and WP Sites HQ checks the signature before it
        installs anything. It looks for one at start and every six hours. Installing restarts the app; your sites and settings stay.
      </p>
      <dl className="upd-facts">
        <dt>This version</dt>
        <dd>{st?.current ?? "Not known yet"}</dd>
        <dt>Last checked</dt>
        <dd>{st?.checked_at ? dayTime(st.checked_at) : "Not yet"}</dd>
        <dt>New version</dt>
        <dd>{found ? found.version + (found.date ? `, released ${day(found.date)}` : "") : st?.checked_at ? "None, you have the newest" : "Not known yet"}</dd>
      </dl>
      {found && (
        <section className="upd-notes" aria-label={`What's new in ${found.version}`}>
          <b>What&rsquo;s new in {found.version}</b>
          {/* Plain text: React escapes it, so nothing in latest.json can run as HTML. */}
          <p>{found.notes.replace(/^#+\s*/gm, "").trim() || "This version has no notes."}</p>
        </section>
      )}
      {progress && (
        <p className="hint" aria-live="polite">
          Downloading {found?.version}: {mb(progress[0])}
          {progress[1] ? ` of ${mb(progress[1])}` : ""}
        </p>
      )}
      {st?.ready && s?.auto_update && <p className="hint">Downloaded and checked. It installs when no job or site change is running and nothing is unsaved.</p>}
      {s && (
        <div className="dsrc">
          <input
            type="checkbox"
            role="switch"
            id="upd-auto"
            aria-describedby="upd-auto-d"
            checked={s.auto_update}
            disabled={saving}
            onChange={async (e) => {
              const on = e.target.checked;
              const ok = await save({ ...s, auto_update: on }, on ? "New versions now install by themselves when nothing is running." : "New versions now wait for your click.");
              // Start the download now rather than at the next check.
              if (ok && on) api.updateCheck().catch(() => {});
            }}
          />
          <div>
            <label htmlFor="upd-auto">Install updates automatically</label>
            <span id="upd-auto-d">Downloads in the background, then installs and restarts when no job or site change is running and nothing is unsaved.</span>
          </div>
        </div>
      )}
      <div className="row acts-row">
        <Button small disabled={!!busy} onClick={check}>
          {busy === "check" ? "Checking" : "Check for a new version"}
        </Button>
        {found && (
          <Button arrow small kind="primary" disabled={!!busy || !!progress} onClick={install}>
            {busy === "install" ? "Installing" : `Install ${found.version} now`}
          </Button>
        )}
      </div>
    </Card>
  );
}

type Props = {
  theme: ThemeChoice;
  setTheme: (t: ThemeChoice) => void;
  density: Density;
  setDensity: (d: Density) => void;
  /** Opens the Reports page: branding is set on a report. */
  onReports: () => void;
  onCheck: () => void;
  /** Set by an alert about them: open with where alerts go in view. */
  /** The card to open at, by its id. */
  toCard?: RefObject<string | null>;
} & Partial<Rulers>;

/** Where backups go, and the key that opens them without this computer. */
function BackupSettings() {
  const { data, error } = useBackups();
  const [open, setOpen] = useState<"key" | "move" | "other" | null>(null);
  const moving = !!data?.busy.some((b) => b.doing === "move");
  const choose = () => api.backupChooseFolder().then((ok) => ok && toast("Backups go to this folder now."), fail);
  return (
    <Card icon="history" title="Backups" id="set-backups">
      <p className="hint">Every backup goes to one folder on this computer or a disk of yours, encrypted. Nothing goes to us.</p>
      <div className="field">
        <span>Backup folder</span>
        <p className="bk-path mono">{data?.folder ?? error ?? "Reading"}</p>
        <small>
          {data &&
            (!data.ready
              ? "The folder isn't there. Connect the disk or choose another folder."
              : `${data.free != null ? `${fileSize(data.free)} free. ` : ""}${moving ? "Your backups are being moved to another folder now." : data.message || ""}`)}
        </small>
      </div>
      <div className="row acts-row">
        {data && (
          <Button small disabled={moving} onClick={() => (data.can_choose ? choose() : setOpen("move"))}>
            {data.can_choose ? "Choose another folder" : "Move to another folder"}
          </Button>
        )}
        <Button small onClick={() => setOpen("other")}>
          Open a backup folder
          <Glyph name="folder" />
        </Button>
        <Button small onClick={() => setOpen("key")}>
          Show the recovery key
          <Glyph name="lock" />
        </Button>
      </div>
      {data?.has_key && <small className="lockline">{data.key_saved_at ? `You saved the recovery key on ${day(data.key_saved_at)}.` : "You haven't saved the recovery key yet. If this computer is lost, only that key opens your backups."}</small>}
      {data && <KeepBackups data={data} />}
      {data && <BeforeUpdates data={data} />}
      {data && (
        <div className="field">
          <span>Leave out</span>
          <small>Files of these types and in these folders stay out of the backups of every site that has no lists of its own.</small>
          <LeaveOut data={data} />
        </div>
      )}
      {open === "key" && <RecoveryKeySheet saved={data?.key_saved_at != null} onClose={() => setOpen(null)} />}
      {open === "other" && <OpenBackupFolder onClose={() => setOpen(null)} />}
      {open === "move" && data && <MoveBackups data={data} onClose={() => setOpen(null)} />}
    </Card>
  );
}

export function Settings({ theme, setTheme, density, setDensity, onReports, onCheck, toCard, sites = [], inventory = new Map(), onPlan = () => {} }: Props) {
  const [pct, setPct] = useState(textSize);
  const rs = useReportSettings();
  // Once the cards above it are there.
  const ready = !!rs.s;
  useEffect(() => {
    if (!ready || !toCard?.current) return;
    const id = toCard.current;
    toCard.current = null;
    document.getElementById(id)?.scrollIntoView?.({ block: "start" });
  }, [ready, toCard]);
  return (
    <Page className="setpage">
      <div className="g2">
        <div className="stack">
          <Card icon="sun" title="Look" id="set-look">
            <div className="field">
              <span>Theme</span>
              <Choice
                label="Theme"
                value={theme}
                onChange={setTheme}
                options={[
                  ["system", "Same as my computer", "monitor"],
                  ["light", "Light", "sun"],
                  ["dark", "Dark", "moon"],
                ]}
              />
            </div>
            <div className="field">
              <span>Density</span>
              <Choice
                label="Density"
                value={density}
                onChange={setDensity}
                options={[
                  ["comfortable", "Comfortable"],
                  ["compact", "Compact"],
                ]}
              />
              <small>Comfortable is easier to read. Compact fits more sites on the screen.</small>
            </div>
            <div className="field">
              <span>Text size</span>
              <Slider
                label="Text size"
                value={pct}
                min={90}
                max={130}
                step={10}
                format={(n) => `${n}%`}
                onChange={(n) => {
                  setPct(n);
                  setTextSize(n);
                }}
              />
              <small>Makes every word in WP Sites HQ bigger or smaller. Your computer&rsquo;s own text size still applies.</small>
            </div>
          </Card>
          <ThisComputer />
          <Setup />
          <BackupSettings />
          <YourData />
          <AppUpdate s={rs.s} save={rs.save} saving={rs.busy} />
        </div>
        <div className="stack">
          {rs.s && <UpdateRules {...rs} s={rs.s} sites={sites} inventory={inventory} onPlan={onPlan} />}
          {rs.s && (
            <Card icon="image" title="Pictures of updates" id="set-pictures">
              <PictureSettings on={rs.s.pictures} busy={rs.busy} onChange={(pictures) => rs.save({ ...rs.s!, pictures })} />
            </Card>
          )}
          <Reports onReports={onReports} />
          {rs.s && <DataSources {...rs} s={rs.s} />}
          {rs.s && <Notices {...rs} s={rs.s} />}
          <Card icon="message" title="Alerts elsewhere" id="set-channels">
            <Channels />
          </Card>
          <Card icon="plug" title="Help" id="set-help">
            <p className="hint">When something doesn&rsquo;t work, check the folder, database, keychain and internet connection WP Sites HQ needs. It ends with a report you can copy.</p>
            <div className="row acts-row">
              <Button small onClick={onCheck}>
                Check this computer
              </Button>
            </div>
          </Card>
        </div>
      </div>
    </Page>
  );
}
