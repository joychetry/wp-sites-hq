// SPDX-License-Identifier: GPL-3.0-or-later
// Security: known vulnerabilities, abandoned plugins and changed files on every site.
import "../styles/screens/security.css";
import { useId, useState } from "react";
import { ago, api, signInWord, type Advisory, type SecurityReport, type Site, type SiteInventory, type Tone, type Vulnerability } from "../api";
import { SiteTile } from "../components/SiteTile";
import { PkgTile, slugOf } from "../components/PkgTile";
import { Button, Details, Glyph, HeadActions, Icon, Status } from "../components/ui";
import { askSignIn, Empty, Skeleton, toast } from "../components/feedback";
import { Page } from "../components/page";
import type { PlanRow } from "../components/JobSheet";
import { byName, month, vulnSummary, vulnTitle } from "../format";
import { heldBy } from "../fleet";
import { HeldPill, LetThrough, onSites } from "../components/Held";

const SEVERITY_TONE: Record<string, "danger" | "warning"> = { critical: "danger", high: "danger" };
const KIND: Record<string, string> = { plugin: "plugin", theme: "theme" };

const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

/** A card names this many sites before it asks: 300 sites can share one WordPress. */
const SHOW_SITES = 8;
const rated = (s: string | null) => (s ? s[0].toUpperCase() + s.slice(1) : "Not rated");

/** The update that fixes a vulnerable plugin, when the site already offers one that new, or the one WordPress is offered. */
export function fixOf(v: Vulnerability, site: Site, inv: SiteInventory | undefined): PlanRow | null {
  // Nothing can run there before the sign-in; the card says so.
  if (site.sign_in_again) return null;
  if (v.kind === "wordpress") {
    const i = inv?.inventory;
    if (!i?.wordpress_update) return null;
    return { site: site.name, name: "WordPress", label: "Update WordPress", from: i.wordpress, to: i.wordpress_update, change: { site_id: site.id, action: { do: "update_core" } } };
  }
  if (v.kind !== "plugin" || !v.fixed_in) return null;
  const p = inv?.inventory.plugins.find((p) => p.id === v.id);
  if (!p?.update || p.update.localeCompare(v.fixed_in, undefined, { numeric: true }) < 0) return null;
  return {
    site: site.name,
    name: p.name,
    label: `Update ${p.name}`,
    from: p.version,
    to: p.update,
    change: { site_id: site.id, action: { do: "update_plugin", plugin: p.id } },
  };
}

/** The affected sites that can't be updated until somebody signs in. */
function SignInFirst({ sites }: { sites: Site[] }) {
  if (sites.length === 0) return null;
  return (
    <p className="callout warning with-act">
      <Glyph name="login" />
      <span>
        <b>Sign in to {onSites(sites.map((s) => s.name))} first.</b> WP Sites HQ can't update {sites.length === 1 ? "it" : "them"} before that.
      </span>
      <Button small arrow aria-label={`${signInWord(sites[0])}: ${sites[0].name}`} onClick={() => askSignIn(sites[0].id)}>
        {signInWord(sites[0])}
      </Button>
    </p>
  );
}

/** A fix a rule holds: who decided it, on which site, and the way back. */
function OnHold({ rows, inventory }: { rows: PlanRow[]; inventory: Props["inventory"] }) {
  if (rows.length === 0) return null;
  return (
    <ul className="sec-held" aria-label="Fixes on hold">
      {rows.map((r) => {
        const held = heldBy(r.change, inventory)!;
        return (
          <li key={`${r.change.site_id}`}>
            <HeldPill held={held} />
            <span>
              {r.to} on {r.site}
              {held.note && <small>{held.note}</small>}
            </span>
            <LetThrough item={{ ...r, name: r.name!, held }} />
          </li>
        );
      })}
    </ul>
  );
}

/** Everything known about one version of WordPress, read when it is opened. */
function Advisories({ version, n }: { version: string; n: number }) {
  const [open, setOpen] = useState(false);
  const [list, setList] = useState<Advisory[] | null>(null);
  const [failed, setFailed] = useState("");
  const id = useId();
  const read = () => {
    setFailed("");
    api.wordpressProblems(version).then(setList, (e) => setFailed(String(e)));
  };
  return (
    <>
      <button type="button" className="sec-open" aria-expanded={open} aria-controls={id} onClick={() => (setOpen(!open), !open && !list && read())}>
        {open ? "Hide" : "Show"} {n === 1 ? "it" : `all ${n}`}
        <Glyph name="chevron-down" />
      </button>
      <div id={id} hidden={!open}>
        {failed ? (
          <p className="callout warning with-act" role="alert">
            <Glyph name="alert" />
            <span>
              <b>The list didn't load.</b> {failed}
            </span>
            <Button small onClick={read}>
              Try again
            </Button>
          </p>
        ) : !list ? (
          open && <Skeleton label={`Reading what is known about WordPress ${version}`} rows={4} />
        ) : (
          <ul className="advisories" aria-label={`Known vulnerabilities in WordPress ${version}`}>
            {list.map((a, i) => (
              <li key={i}>
                <Status pill tone={a.severity ? (SEVERITY_TONE[a.severity] ?? "warning") : "unknown"}>
                  {rated(a.severity)}
                </Status>
                <div>
                  <b>{vulnSummary(a.title)}</b>
                  <span>{a.title}</span>
                </div>
                {a.link && (
                  <Button small className="ghost" aria-label={`Read more about ${a.title}`} onClick={() => api.openLink(a.link!).catch((e) => toast(String(e), { tone: "danger" }))}>
                    Read more
                    <Glyph name="external" />
                  </Button>
                )}
              </li>
            ))}
          </ul>
        )}
      </div>
    </>
  );
}

/** One version of WordPress and every site that runs it: one problem a site, settled by one update. */
function WordPress({ hits, fixes: offered, inventory, onPlan }: { hits: { site: Site; x: Vulnerability }[]; fixes: PlanRow[]; inventory: Props["inventory"]; onPlan: Props["onPlan"] }) {
  const [all, setAll] = useState(false);
  const fixes = offered.filter((f) => !heldBy(f.change, inventory));
  const x = hits[0].x;
  const n = x.count ?? 1;
  const todos = new Map<string, string[]>();
  for (const { site, x } of hits) todos.set(x.todo ?? "", [...(todos.get(x.todo ?? "") ?? []), site.name]);
  const away = hits.filter(({ site }) => site.health === "down");
  const where = fixes.length === 1 ? fixes[0].site : plural(fixes.length, "site");
  const label = fixes.length === 1 ? `Update to ${fixes[0].to} on ${where}` : `Update WordPress on ${where}`;
  return (
    <li className={`card vuln ${x.urgent ? "danger" : "warning"}`}>
      <div className="card-body">
        <div className="vhead">
          <span className={`tile ${x.urgent ? "danger" : "warning"}`}>
            <Glyph name="shield" />
          </span>
          <div>
            <span className="row">
              <Status pill tone={x.urgent ? "danger" : "warning"}>
                {x.urgent ? "Urgent" : "Soon"}
              </Status>
              <span className="meta named">WordPress itself</span>
            </span>
            <h3>{vulnTitle(x)}</h3>
            <p>
              {n > 1 && "It counts as one problem, because one update deals with them together. "}
              {x.urgent && (n > 1 ? "At least one is rated high or needs no account." : "It is rated high or needs no account.")}
            </p>
          </div>
        </div>
        <dl className="dl well">
          <div>
            <dt>What to do</dt>
            <dd>
              {[...todos].map(([todo, names]) => (
                <span key={todo}>
                  {todos.size > 1 && <b>{names.length > 2 ? plural(names.length, "site") : names.join(" and ")}: </b>}
                  {todo}
                </span>
              ))}
            </dd>
          </div>
          <div>
            <dt>Sites affected</dt>
            <dd>
              {(all ? hits : hits.slice(0, SHOW_SITES)).map(({ site }) => (
                <span key={site.id} className="conn">
                  <SiteTile site={site} size="sm" />
                  {site.name}
                </span>
              ))}
              {hits.length > SHOW_SITES && (
                <button type="button" className="sec-open" aria-expanded={all} onClick={() => setAll(!all)}>
                  {all ? "Show fewer sites" : `Show all ${hits.length} sites`}
                  <Glyph name="chevron-down" />
                </button>
              )}
            </dd>
          </div>
        </dl>
        {away.length > 0 && (
          <p className="callout warning">
            <Glyph name="unplug" />
            <span>
              <b>{away.length > 2 ? plural(away.length, "site") : away.map(({ site }) => site.name).join(" and ")} {away.length === 1 ? "was" : "were"} down at the last check.</b> Check again, then update once {away.length === 1 ? "it is" : "they are"} up.
            </span>
          </p>
        )}
        <Advisories version={x.installed} n={n} />
        <SignInFirst sites={hits.map((h) => h.site).filter((s) => s.sign_in_again)} />
        <OnHold rows={offered.filter((f) => heldBy(f.change, inventory))} inventory={inventory} />
        {fixes.length > 0 && (
          <div className="row acts">
            <Button arrow kind="soft" onClick={() => onPlan(`Update WordPress on ${where}`, offered)}>
              {label}
            </Button>
          </div>
        )}
      </div>
    </li>
  );
}

type Props = {
  sites: Site[];
  reports: SecurityReport[];
  inventory: Map<number, SiteInventory>;
  onPlan: (title: string, rows: PlanRow[]) => void;
};

export function Security({ sites, reports, inventory, onPlan }: Props) {
  const [scanning, setScanning] = useState(false);
  // Errors float as toasts, so the rows don't move under the pointer.
  const setError = (text: string) => toast(text, { tone: "danger" });
  const byId = new Map(reports.map((r) => [r.site_id, r]));
  const named = [...sites].sort(byName);
  const scanned = named.filter((s) => byId.has(s.id));
  const each = <T,>(pick: (r: SecurityReport) => T[]) =>
    scanned.flatMap((s) => pick(byId.get(s.id)!).map((x) => ({ site: s, x })));
  const vulns = each((r) => r.vulnerabilities);
  const abandoned = each((r) => r.abandoned);
  const changed = each((r) => r.checksums?.changed ?? []);
  const fixes = vulns.flatMap(({ site, x }) => fixOf(x, site, inventory.get(site.id)) ?? []);
  const everyFix = [...new Map(fixes.map((f) => [`${f.change.site_id}:${f.label}`, f])).values()];
  // A fix a rule holds isn't counted, and the review says why it is left out.
  const uniqueFixes = everyFix.filter((f) => !heldBy(f.change, inventory));
  const oldest = Math.min(...scanned.map((s) => byId.get(s.id)!.checked_at));
  // One card per vulnerability, with every site that has it.
  const groups = new Map<string, typeof vulns>();
  for (const v of vulns) {
    // WordPress is one card for each version.
    const key = `${v.x.kind}:${v.x.id}:${v.x.kind === "wordpress" ? v.x.installed : v.x.title}`;
    groups.set(key, [...(groups.get(key) ?? []), v]);
  }
  const cards = [...groups.values()];
  // A site nobody could answer for in full isn't called clear.
  const clear = scanned.filter((s) => {
    const r = byId.get(s.id)!;
    return !r.unanswered && r.vulnerabilities.length + r.abandoned.length + (r.checksums?.changed.length ?? 0) === 0;
  });
  const partly = scanned.filter((s) => byId.get(s.id)!.unanswered).length;
  const onlyPlugins = uniqueFixes.every((f) => f.change.action.do === "update_plugin");
  const fixAll = onlyPlugins ? `Update ${plural(uniqueFixes.length, "vulnerable plugin")}` : `Run ${plural(uniqueFixes.length, "security update")}`;
  const vulnSites = new Set(vulns.map(({ site }) => site.id)).size;
  const [lastN, ...lastUnit] = (Number.isFinite(oldest) ? ago(oldest) : "not yet").split(" ");
  const notes = named.flatMap((s): [string, string][] => {
    const r = byId.get(s.id);
    if (!r) return [[s.name, "Not scanned yet."]];
    return r.notes.map((n) => [s.name, n]);
  });

  const scan = async () => {
    setScanning(true);
    await api.scanSecurity().catch((e) => setError(String(e)));
    setScanning(false);
  };

  if (sites.length === 0) {
    return (
      <Page>
        <Empty picture="shield" title="No sites yet">
          <p>Add a site to scan it for known vulnerabilities, abandoned plugins and changed files.</p>
        </Empty>
      </Page>
    );
  }

  // The update button for one affected site, when the site offers the fixed version.
  const fixFor = (x: Vulnerability, site: Site) => {
    const fix = fixOf(x, site, inventory.get(site.id));
    return fix && !heldBy(fix.change, inventory) ? (
      <Button arrow key={site.id} kind="soft" aria-label={`Update to ${fix.to} on ${site.name}`} onClick={() => onPlan(`Update ${x.name} on ${site.name}`, [fix])}>
        Update to {fix.to} on {site.name}
      </Button>
    ) : null;
  };

  return (
    <Page className="sec">
      <HeadActions>
        <Button disabled={scanning} onClick={scan}>
          {scanning ? "Scanning" : "Scan all sites"}
          <Glyph name="shield" />
        </Button>
        {uniqueFixes.length > 0 && (
          <Button kind="primary" arrow onClick={() => onPlan(fixAll, everyFix)}>
            {fixAll}
          </Button>
        )}
      </HeadActions>
      <span className="sr-only" role="status">
        {scanning ? "Scanning every site" : Number.isFinite(oldest) ? `Scanned ${ago(oldest)}` : "Not scanned yet"}
      </span>
      <section className="g3" aria-label="Security at a glance">
        <div className={`stat ${vulns.length ? "alert" : ""}`}>
          <h2 className="label">Security problems</h2>
          <p className="stat-n">
            <strong>{vulns.length}</strong> {vulns.length ? `on ${plural(vulnSites, "site")}` : "known"}
          </p>
        </div>
        <div className="stat">
          <h2 className="label">Sites clear</h2>
          <p className="stat-n">
            <strong>{clear.length}</strong> of {sites.length}
          </p>
        </div>
        <div className="stat">
          <h2 className="label">Last scan</h2>
          <p className="stat-n">
            {/^\d/.test(lastN) ? (
              <>
                <strong>{lastN}</strong> {lastUnit.join(" ")}
              </>
            ) : (
              <strong>{[lastN, ...lastUnit].join(" ")}</strong>
            )}
          </p>
        </div>
      </section>
      <div className="sec-split">
        <div className="stack">
          <h2 className="sr-only" id="sec-vulns">
            Known vulnerabilities
          </h2>
          {cards.length === 0 && (scanned.length === 0 || partly > 0) ? (
            <div className="callout with-act">
              <Glyph name="shield" />
              <span>
                {scanned.length === 0 ? (
                  <>
                    <b>Not scanned yet.</b> Scan your sites to compare what they run with the list of known vulnerabilities.
                  </>
                ) : (
                  <>
                    <b>Nothing found, but not everything could be checked.</b> See Not fully scanned for what is missing.
                  </>
                )}
              </span>
              <Button small disabled={scanning} onClick={scan}>
                {scanning ? "Scanning" : scanned.length === 0 ? "Scan now" : "Scan again"}
              </Button>
            </div>
          ) : cards.length === 0 ? (
            <p className="callout ok">
              <Glyph name="shield" />
              <span>
                <b>No known vulnerabilities.</b> None in the versions your sites run.
              </span>
            </p>
          ) : (
            <ul className="vulns" aria-labelledby="sec-vulns">
              {cards.map((hits) => {
                const x = hits[0].x;
                if (x.kind === "wordpress") return <WordPress key={`wordpress:${x.installed}`} hits={hits} fixes={hits.flatMap(({ site, x }) => fixOf(x, site, inventory.get(site.id)) ?? [])} inventory={inventory} onPlan={onPlan} />;
                const tone = x.severity ? (SEVERITY_TONE[x.severity] ?? "warning") : "";
                const kind = KIND[x.kind];
                const affected = new Set(hits.map(({ site }) => site.id));
                // Sites that run the same plugin without this vulnerability.
                const fine = scanned.flatMap((s) => {
                  const p = x.kind === "plugin" && !affected.has(s.id) ? inventory.get(s.id)?.inventory.plugins.find((p) => p.id === x.id) : undefined;
                  return p ? [`${s.name}, on ${p.version}`] : [];
                });
                const away = hits.filter(({ site }) => site.health === "down");
                const out = hits.map((h) => h.site).filter((s) => s.sign_in_again);
                const fixes = hits.map(({ site }) => fixFor(x, site)).filter(Boolean);
                const held = hits.flatMap(({ site }) => fixOf(x, site, inventory.get(site.id)) ?? []).filter((f) => heldBy(f.change, inventory));
                return (
                  <li key={`${x.kind}:${x.id}:${x.title}`} className={`card vuln ${tone}`}>
                    <div className="card-body">
                      <div className="vhead">
                        <span className={`tile ${tone || "warning"}`}>
                          <Glyph name="shield" />
                        </span>
                        <div>
                          <span className="row">
                            <Status pill tone={(tone || "unknown") as Tone}>{rated(x.severity)}</Status>
                            <span className="meta named">
                              <PkgTile kind={x.kind} slug={x.kind === "plugin" ? slugOf(x.id) : x.id} name={x.name} size="xs" />
                              {x.name} · {kind}
                            </span>
                          </span>
                          <h3>{`Vulnerability in a ${kind}: ${x.name}`}</h3>
                          <p>{vulnSummary(x.title)}</p>
                          <Details>{x.title}</Details>
                        </div>
                      </div>
                      <dl className="dl well">
                        <div>
                          <dt>Installed</dt>
                          <dd className="m">{[...new Set(hits.map(({ x }) => x.installed))].join(", ")}</dd>
                        </div>
                        <div>
                          <dt>Fixed in</dt>
                          <dd className="m">{x.fixed_in ?? "No fix yet"}</dd>
                        </div>
                        <div>
                          <dt>Sites affected</dt>
                          <dd>
                            {hits.map(({ site, x }) => (
                              <span key={site.id} className="conn">
                                <SiteTile site={site} size="sm" />
                                {site.name}, on {x.installed}
                              </span>
                            ))}
                          </dd>
                        </div>
                        {fine.length > 0 && (
                          <div>
                            <dt>Not affected</dt>
                            <dd>{fine.join("; ")}</dd>
                          </div>
                        )}
                      </dl>
                      {away.length > 0 && (
                        <p className="callout warning">
                          <Glyph name="unplug" />
                          <span>
                            <b>{away.map(({ site }) => site.name).join(", ")} {away.length === 1 ? "was" : "were"} down at the last check.</b> Check again, then update once {away.length === 1 ? "it is" : "they are"} up.
                          </span>
                        </p>
                      )}
                      <SignInFirst sites={out} />
                      <OnHold rows={held} inventory={inventory} />
                      <div className="row acts">
                        {fixes}
                        {fixes.length + held.length + out.length === 0 && x.fixed_in && <span className="dim">Update to {x.fixed_in} once the site offers it</span>}
                        {x.link && (
                          <Button className="ghost" aria-label={`Read more about ${x.title}`} onClick={() => api.openLink(x.link!).catch((e) => setError(String(e)))}>
                            Read more
                            <Glyph name="external" />
                          </Button>
                        )}
                      </div>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}

          {abandoned.length > 0 && (
            <section className="card" aria-labelledby="sec-abandoned">
              <div className="card-head">
                <h2 id="sec-abandoned">Abandoned plugins</h2>
                <span className="dim">No release in two years, or closed</span>
              </div>
              <table className="t" aria-labelledby="sec-abandoned">
                <colgroup>
                  <col className="c-text" />
                  <col className="c-fill" />
                  <col className="c-version" />
                </colgroup>
                <thead>
                  <tr>
                    <th scope="col">Site</th>
                    <th scope="col">Plugin</th>
                    <th scope="col">Installed</th>
                  </tr>
                </thead>
                <tbody>
                  {abandoned.map(({ site, x }) => (
                    <tr key={`${site.id}:${x.id}`}>
                      <td data-tip={site.name}>
                        <span className="site">
                          <SiteTile site={site} size="sm" />
                          <b>{site.name}</b>
                        </span>
                      </td>
                      <td>
                        {/* The plugin, and why it counts as abandoned on a quieter second line. */}
                        <span className="site">
                          <PkgTile kind="plugin" slug={slugOf(x.id)} name={x.name} size="sm" />
                          <span>
                            <b>{x.name}</b>
                            <span className="sub">
                              {x.closed
                                ? `Closed on WordPress.org${x.reason ? ` (${x.reason.replace(/-/g, " ")})` : ""}, so no more updates. Replace it.`
                                : `No release since ${x.last_updated ? month(x.last_updated) : "a long time"}. Find a maintained one.`}
                            </span>
                          </span>
                        </span>
                      </td>
                      <td className="m">{x.version}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </section>
          )}

          {changed.length > 0 && (
            <section className="card" aria-labelledby="sec-files">
              <div className="card-head">
                <h2 id="sec-files">Files that differ from WordPress.org</h2>
              </div>
              <table className="t" aria-labelledby="sec-files">
                <colgroup>
                  <col className="c-text" />
                  <col className="c-text" />
                  <col className="c-fill" />
                </colgroup>
                <thead>
                  <tr>
                    <th scope="col">Site</th>
                    <th scope="col">Where</th>
                    <th scope="col">Files</th>
                  </tr>
                </thead>
                <tbody>
                  {changed.map(({ site, x }) => {
                    const files = [...x.modified.map((f) => `${f} (changed)`), ...x.missing.map((f) => `${f} (missing)`), ...x.added.map((f) => `${f} (extra)`)];
                    return (
                      <tr key={`${site.id}:${x.name}`}>
                        <td data-tip={site.name}>
                          <span className="site">
                            <SiteTile site={site} size="sm" />
                            <b>{site.name}</b>
                          </span>
                        </td>
                        <td data-tip={x.name}>
                          <span className="site">
                            <b>{x.name}</b>
                          </span>
                        </td>
                        <td className="wrap m">
                          {files.slice(0, 5).join(", ")}
                          {files.length > 5 && `, and ${files.length - 5} more`}
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </section>
          )}
        </div>

        <div className="stack">
          <section className="card" aria-labelledby="sec-clear">
            <div className="card-head">
              <h2 id="sec-clear">Sites with no known problems</h2>
            </div>
            {clear.length === 0 ? (
              <Empty small title={scanned.length ? partly === scanned.length ? "No site could be checked in full yet" : "None of the scanned sites is clear" : "No site scanned yet"} />
            ) : (
              <ul className="fixes">
                {clear.map((s) => {
                  const inv = inventory.get(s.id)?.inventory;
                  return (
                    <li key={s.id} className="fix">
                      <SiteTile site={s} />
                      <div>
                        <b>{s.name}</b>
                        <span>{inv ? `${plural(inv.plugins.length + inv.themes.length, "plugin and theme", "plugins and themes")} scanned` : `Scanned ${ago(byId.get(s.id)!.checked_at)}`}</span>
                      </div>
                      <span className="st pill ok">
                        <Icon tone="ok" />
                        Clear
                      </span>
                    </li>
                  );
                })}
              </ul>
            )}
          </section>
          {notes.length > 0 && (
            <section className="card" aria-labelledby="sec-notes">
              <div className="card-head">
                <h2 id="sec-notes">Not fully scanned</h2>
              </div>
              <ul className="fixes">
                {notes.map(([name, why], i) => {
                  const s = named.find((s) => s.name === name)!;
                  return (
                    <li key={`${name}:${i}`} className="fix two">
                      <SiteTile site={s} />
                      <div>
                        <b>{name}</b>
                        <span>{why}</span>
                      </div>
                    </li>
                  );
                })}
              </ul>
            </section>
          )}
          <p className="note" id="security-legend">
            {scanned.length === 0
              ? "Every site is scanned once a day while WP Sites HQ runs."
              : vulns.length + abandoned.length + changed.length === 0
                ? partly
                  ? `Nothing found on ${plural(scanned.length, "site")}, ${partly} of them not checked in full.`
                  : `No known problems on ${plural(scanned.length, "site")}.`
                : `Across ${plural(scanned.length, "scanned site")}: ${plural(vulns.length, "security problem")}, ${plural(abandoned.length, "abandoned plugin")} and ${plural(changed.length, "changed install", "changed installs")}.`}{" "}
            Vulnerabilities come from WPVulnerability, checked against the version each site runs. Sites are scanned once a day while WP Sites HQ runs.
          </p>
        </div>
      </div>
    </Page>
  );
}
