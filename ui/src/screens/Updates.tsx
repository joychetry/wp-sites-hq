// SPDX-License-Identifier: GPL-3.0-or-later
// Updates: everything waiting on every site, picked and sent to the plan.
import { Fragment, useMemo, useState } from "react";
import "../styles/screens/updates.css";
import { ago, api, blocked, isQueued, siteStatus, useQueued, type Job, type SecurityReport, type Site, type SiteInventory, type Vulnerability } from "../api";
import { Button, Details, Glyph, HeadActions, Icon, Status } from "../components/ui";
import { askOpenSite, askSignIn } from "../components/feedback";
import { byName, startsAt, vulnSummary, vulnTitle } from "../format";
import { SiteTile } from "../components/SiteTile";
import { ChangeTile } from "../components/PkgTile";
import { Empty, toast } from "../components/feedback";
import { Page, Toolbar } from "../components/page";
import type { PlanRow } from "../components/JobSheet";
import { heldOf, planTitle, noneRead, updatesOf, type Kind, type Row } from "../fleet";
import { Menu } from "../components/controls";
import { OnHold, packageOf, useRowRules } from "../components/Held";

export { heldOf, planTitle, updatesOf } from "../fleet";

/** Sites whose updates aren't in the list, and why. */
function unseen(sites: Site[], inventory: Map<number, SiteInventory>): [Site, string][] {
  return sites.flatMap((s): [Site, string][] => {
    const inv = inventory.get(s.id);
    const why =
      blocked(s, inv) ??
      (!inv!.inventory.updates_known ? "Basic mode can't see updates. They need the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site." : null) ??
      (inv!.inventory.needs_credentials
        ? "WordPress here needs FTP details to update, so its updates can't run from WP Sites HQ."
        : null);
    return why ? [[s, why]] : [];
  });
}

/** The known vulnerability this update fixes, from the site's last security check. */
export function fixes(r: Row, report: SecurityReport | undefined): Vulnerability | undefined {
  const a = r.change.action;
  // WordPress: when the version offered is known to have fewer than the one that runs.
  if (a.do === "update_core")
    return report?.vulnerabilities.find((v) => v.kind === "wordpress" && v.installed === r.from && v.offer?.version === r.to && (v.offer?.left ?? Infinity) < (v.count ?? 1));
  const id = a.do === "update_plugin" ? a.plugin : a.do === "update_theme" ? a.theme : null;
  return report?.vulnerabilities.find(
    (v) =>
      v.id === id &&
      v.kind !== "wordpress" &&
      !!v.fixed_in &&
      !!r.to &&
      r.to.localeCompare(v.fixed_in, undefined, { numeric: true }) >= 0,
  );
}

/**
 * Sites a page leaves out, each with why and the one step that brings it back: Updates, Plugins and Themes.
 * Sign in again opens the sign-in sheet; anything else opens the site in Sites.
 */
export function NotInList({ notes }: { notes: [Site, string][] }) {
  if (notes.length === 0) return null;
  return (
    <section className="card" aria-labelledby="not-in-list">
      <div className="card-head">
        <h2 id="not-in-list">Not in this list</h2>
        <span className="dim">{plural(notes.length, "site")}</span>
      </div>
      <ul className="unseen-list">
        {notes.map(([s, why]) => {
          const signIn = s.sign_in_again || /sign in again/i.test(why);
          return (
            <li key={s.id}>
              <SiteTile site={s} size="sm" />
              <span>
                <b>{s.name}</b>
                <span className="dim">{why}</span>
              </span>
              <Button arrow small onClick={() => (signIn ? askSignIn(s.id) : askOpenSite(s.id))}>
                {signIn ? "Sign in again" : "Open in Sites"}
              </Button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** "Good to know" about one update: a badge when it needs a look, quiet words otherwise. */
function goodToKnow(r: Row, vuln: Vulnerability | undefined): [string, "danger" | "warning" | null] {
  if (vuln) return ["Security fix", "danger"];
  if (r.kind === "Translations") return ["No code changes", null];
  if (r.from && r.to && r.from.split(".")[0] !== r.to.split(".")[0]) return ["Major release", "warning"];
  if (r.kind === "Theme" && r.active) return ["Active theme", null];
  if (r.kind === "Plugin" && r.active === false) return ["Not active", null];
  return ["Minor release", null];
}

const KINDS: [Kind | "all", string, string][] = [
  ["all", "All", ""],
  ["WordPress", "WordPress", "k-core"],
  ["Plugin", "Plugins", "k-plugin"],
  ["Theme", "Themes", "k-theme"],
  ["Translations", "Translations", "k-tr"],
];
const KEY_WORD: Record<Kind, [string, string]> = {
  WordPress: ["WordPress", "WordPress"],
  Plugin: ["plugin", "plugins"],
  Theme: ["theme", "themes"],
  Translations: ["Translations", "Translations"],
};

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;


type Props = {
  sites: Site[];
  inventory: Map<number, SiteInventory>;
  reports?: SecurityReport[];
  onPlan: (title: string, rows: PlanRow[]) => void;
  /** Opens a queued job. */
  onJob?: (job: Job) => void;
};

/** Changes someone confirmed that wait for an update window. */
function Queued({ jobs, onJob }: { jobs: Job[]; onJob: (job: Job) => void }) {
  if (jobs.length === 0) return null;
  return (
    <section className="card" aria-labelledby="queued">
      <div className="card-head">
        <h2 id="queued">Waiting for the update window</h2>
      </div>
      <ul className="unseen-list">
        {jobs.map((j) => {
          const left = j.items.filter(isQueued);
          return (
            <li key={j.id}>
              <span className="tile sm neutral">
                <Glyph name="clock" />
              </span>
              <span>
                <b>{j.title}</b>
                <span className="dim">
                  Queued for {startsAt(Math.min(...left.map((i) => i.queued_for!)))}, {plural(left.length, "change")} on {plural(new Set(left.map((i) => i.site_id)).size, "site")}.
                  {left.find((i) => i.message) && ` ${left.find((i) => i.message)!.message}`}
                </span>
              </span>
              <Button small arrow aria-label={`Open: ${j.title}`} onClick={() => onJob(j)}>
                Open
              </Button>
            </li>
          );
        })}
      </ul>
    </section>
  );
}

const same = (a: Row["change"]["action"], b: Row["change"]["action"]) => a.do === b.do && packageOf(a)?.package === packageOf(b)?.package;

export function Updates({ sites, inventory, reports = [], onPlan, onJob = () => {} }: Props) {
  const queued = useQueued();
  const rules = useRowRules();
  /** When a row is already queued for, so nobody queues it twice without knowing. */
  const queuedFor = (r: Row) => queued.flatMap((j) => j.items).find((i) => isQueued(i) && i.site_id === r.change.site_id && same(i.action, r.change.action))?.queued_for;
  const held = useMemo(() => [...sites].sort(byName).flatMap((s) => heldOf(s, inventory.get(s.id))), [sites, inventory]);
  const rows = useMemo(() => {
    const byId = new Map(reports.map((r) => [r.site_id, r]));
    return [...sites]
      .sort(byName)
      .flatMap((s) => updatesOf(s, inventory.get(s.id)))
      .map((r) => {
        const vuln = fixes(r, byId.get(r.change.site_id));
        return { ...r, vuln, note: vuln ? "security fix" : undefined };
      });
  }, [sites, inventory, reports]);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [kind, setKind] = useState<Kind | "all">("all");
  const [grouped, setGrouped] = useState(true);
  const [reading, setReading] = useState(false);
  // Errors float as toasts, so the rows don't move under the pointer.
  const setError = (text: string) => toast(text, { tone: "danger" });
  const chosen = rows.filter((r) => picked.has(r.key));
  const shown = rows.filter((r) => kind === "all" || r.kind === kind);
  const notes = unseen(sites, inventory);
  const unread = noneRead(sites, inventory);
  const oldest = Math.min(...sites.map((s) => inventory.get(s.id)?.fetched_at ?? Infinity));
  const siteCount = (list: Row[]) => new Set(list.map((r) => r.change.site_id)).size;
  const count = (k: Kind) => rows.filter((r) => r.kind === k).length;
  const security = rows.filter((r) => r.vuln);
  const groups = useMemo(() => {
    const m = new Map<number, typeof shown>();
    shown.forEach((r) => m.set(r.change.site_id, [...(m.get(r.change.site_id) ?? []), r]));
    return [...m].map(([id, list]) => ({ site: sites.find((s) => s.id === id)!, list }));
  }, [shown, sites]);

  const toggle = (keys: string[], on: boolean) =>
    setPicked((p) => {
      const next = new Set(p);
      keys.forEach((k) => (on ? next.add(k) : next.delete(k)));
      return next;
    });
  const box = (keys: string[], label: string) => {
    const all = keys.length > 0 && keys.every((k) => picked.has(k));
    return (
      <button
        type="button"
        className="box"
        role="checkbox"
        aria-checked={all ? true : keys.some((k) => picked.has(k)) ? "mixed" : false}
        aria-label={label}
        onClick={() => toggle(keys, !all)}
      />
    );
  };

  const readAgain = async () => {
    setReading(true);
    await api.refreshInventory().catch((e) => setError(String(e)));
    setReading(false);
  };

  const row = (r: (typeof rows)[number]) => {
    const [words, tone] = goodToKnow(r, r.vuln);
    const at = queuedFor(r);
    const more = rules.items(r, r.vuln);
    return (
      <tr key={r.key} className={picked.has(r.key) ? "sel" : undefined}>
        <td>{box([r.key], `Select ${r.label} on ${r.site}`)}</td>
        <td>
          <div className="item">
            <ChangeTile action={r.change.action} name={r.name} />
            <span>
              <b className="cut" data-tip={r.name}>
                {r.name}
              </b>
              <small>{[r.kind !== r.name && r.kind, !grouped && r.site].filter(Boolean).join(" · ")}</small>
            </span>
          </div>
        </td>
        <td>
          {r.from && r.to ? (
            <span className="vto">
              <s>{r.from}</s>
              <Glyph name="arrow" />
              <span className="sr-only"> to </span>
              <b>{r.to}</b>
            </span>
          ) : (
            <span className="dim">Not known</span>
          )}
        </td>
        <td>
          {tone ? (
            <span className={`st pill ${tone}`} data-tip={r.vuln && vulnSummary(r.vuln.title)}>
              {r.vuln ? <Glyph name="shield" /> : <Icon tone={tone} />}
              {words}
            </span>
          ) : (
            <span className="dim">{words}</span>
          )}
          {at && <small className="upd-queued">Queued for {startsAt(at)}</small>}
        </td>
        <td className="act">{more.length > 0 && <Menu small className="icon-btn" label={`More for ${r.name} on ${r.site}`} items={more} />}</td>
      </tr>
    );
  };

  // The right column: what is waiting, security fixes first, and how to go back.
  const side = (
    <div className="stack updates-side">
      <section className="stat" aria-label="What's waiting">
        <div className="stat-top">
          <h2 className="label">What's waiting</h2>
        </div>
        <p className="stat-n">
          <strong>{unread ? "Not known" : rows.length}</strong> {unread ? "" : rows.length ? `${rows.length === 1 ? "update" : "updates"} on ${plural(siteCount(rows), "site")}` : "nothing waiting"}
        </p>
        {rows.length > 0 && (
          <>
            <div
              className="mix"
              role="img"
              aria-label={KINDS.slice(1)
                .filter(([k]) => count(k as Kind) > 0)
                .map(([k]) => `${count(k as Kind)} ${KEY_WORD[k as Kind][count(k as Kind) === 1 ? 0 : 1]}`)
                .join(", ")}
            >
              {KINDS.slice(1).map(([k, , cls]) => count(k as Kind) > 0 && <i key={k} className={cls} style={{ flex: count(k as Kind) }} />)}
            </div>
            <ul className="mix-key">
              {KINDS.slice(1).map(
                ([k, label, cls]) =>
                  count(k as Kind) > 0 && (
                    <li key={k} className={cls}>
                      <i aria-hidden="true" />
                      {label} <b>{count(k as Kind)}</b>
                    </li>
                  ),
              )}
            </ul>
          </>
        )}
      </section>
      {security.length > 0 && (
        <section className="card upd-alert" aria-labelledby="upd-alert-t">
          <div className="card-body">
            <div className="row">
              <span className="tile sm danger">
                <Glyph name="shield" />
              </span>
              <b id="upd-alert-t">Action needed</b>
              <span className="st pill danger">{plural(security.length, "security fix", "security fixes")}</span>
            </div>
            <p className="dim">
              {security.length === 1 ? "This update fixes known problems" : "These updates fix known problems"}, from the last
              security check. Run {security.length === 1 ? "it" : "them"} first.
            </p>
            <ul className="upd-fixes">
              {security.map((r) => (
                <li key={r.key}>
                  <b>
                    {r.name} {r.to}
                  </b>{" "}
                  on {r.site}
                  {r.vuln!.kind === "wordpress" ? (
                    <small>
                      {vulnTitle(r.vuln!)}.{r.vuln!.offer!.left! > 0 && ` ${r.to} still has ${r.vuln!.offer!.left}.`}
                    </small>
                  ) : (
                    <>
                      <small>{vulnSummary(r.vuln!.title)}</small>
                      <Details>{r.vuln!.title}</Details>
                    </>
                  )}
                </li>
              ))}
            </ul>
          </div>
        </section>
      )}
      <p className="callout">
        <Glyph name="history" />
        <span>
          <b>A release misbehaves?</b> WP Sites HQ loads each site's home page, and the pages you add under Sites, before and
          after every update. If one breaks, the plugin or theme is put back. WordPress itself can't be put back from here. To go
          back later, open the plugin in Plugins or the theme in Themes.
        </span>
      </p>
    </div>
  );

  return (
    <Page className="updates" side={side}>
      <HeadActions>
        <Button disabled={reading} onClick={readAgain}>
          {reading ? "Checking" : "Check for updates"}
          <Glyph name="refresh" />
        </Button>
        {/* Follows the kind filter: what you see is what it updates. */}
        <Button kind="primary" arrow disabled={shown.length === 0} onClick={() => onPlan(planTitle(shown), [...shown, ...held.filter((r) => kind === "all" || r.kind === kind)])}>
          {kind === "all" ? `Update all${rows.length ? ` ${rows.length}` : ""}` : `Update ${shown.length} shown`}
        </Button>
      </HeadActions>
      <Toolbar>
        <div className="segmented inline" role="group" aria-label="Show">
          {KINDS.filter(([k]) => k !== "Translations" || count("Translations") > 0).map(([k, label]) => (
            <button key={k} type="button" aria-pressed={kind === k} onClick={() => setKind(k)}>
              {label} <small>{k === "all" ? rows.length : count(k)}</small>
            </button>
          ))}
        </div>
        <label className="row check end">
          <input type="checkbox" checked={grouped} onChange={(e) => setGrouped(e.target.checked)} />
          <span>Group by site</span>
        </label>
      </Toolbar>
      <section className="card" aria-label="Pending updates">
        {rows.length === 0 ? (
          <Empty picture={unread ? "sites" : "done"} title={unread ? "Updates can't be read now" : "No updates waiting"}>
            <p>
              {unread
                ? "None of these sites can be read now. See why below."
                : held.length > 0
                  ? "Everything a site offers is on hold by your update rules. See why below."
                : "Every site that WP Sites HQ can read is up to date. Sites read their updates from WordPress.org about twice a day."}
            </p>
          </Empty>
        ) : shown.length === 0 ? (
          <Empty small title="Nothing of this kind is waiting" />
        ) : (
          <table className="t" aria-label="Updates waiting">
            <colgroup>
              <col className="c-tick" />
              <col className="c-fill" />
              <col className="c-text" />
              <col className="c-text" />
              <col className="c-act" />
            </colgroup>
            <thead>
              <tr>
                <th className="tick">{box(shown.map((r) => r.key), "Select every update")}</th>
                <th>Update</th>
                <th>Version</th>
                <th>Good to know</th>
                <th className="act">
                  <span className="sr-only">More</span>
                </th>
              </tr>
            </thead>
            <tbody>
              {grouped
                ? groups.map(({ site, list }) => {
                    const st = siteStatus(site);
                    return (
                      <Fragment key={site.id}>
                        <tr className="grp">
                          <td>{box(list.map((r) => r.key), `Select every update on ${site.name}`)}</td>
                          <td colSpan={4}>
                            <div className="item">
                              <SiteTile site={site} size="sm" />
                              <b>{site.name}</b>
                              <span className="dim">{plural(list.length, "update")}</span>
                              {st.tone !== "ok" && (
                                <>
                                  <Status pill tone={st.tone}>
                                    {st.label}
                                  </Status>
                                  <span className="dim">Checked {ago(inventory.get(site.id)?.fetched_at ?? null)}</span>
                                </>
                              )}
                            </div>
                          </td>
                        </tr>
                        {list.map(row)}
                      </Fragment>
                    );
                  })
                : shown.map(row)}
            </tbody>
          </table>
        )}
        {rows.length > 0 && (
          // Always there, so ticking a row doesn't move anything.
          <div className="card-foot">
            <span className="dim grow" role="status">
              {reading
                ? "Checking every site"
                : chosen.length
                  ? `${plural(chosen.length, "update")} selected`
                  : Number.isFinite(oldest)
                    ? `Checked ${ago(oldest)}`
                    : ""}
            </span>
            <Button arrow small disabled={chosen.length === 0} onClick={() => onPlan(planTitle(chosen), chosen)}>
              {chosen.length ? `Update ${chosen.length} selected` : "Update selected"}
            </Button>
          </div>
        )}
      </section>
      <OnHold rows={held} sites={sites} onPlan={onPlan} onNews={rules.whatsNew} />
      <Queued jobs={queued} onJob={onJob} />
      <NotInList notes={notes} />
      {rules.node}
    </Page>
  );
}
