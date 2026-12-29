// SPDX-License-Identifier: GPL-3.0-or-later
// Update rules where the updates are: ignore one, see what is on hold and why, let it through, and what's new in it.
import { useEffect, useState, type ReactNode } from "react";
import "../styles/screens/rules.css";
import { api, type Action, type Changes, type Rule, type Site, type SiteInventory, type Vulnerability } from "../api";
import type { Row } from "../fleet";
import { day, vulnTitle } from "../format";
import type { PlanRow } from "./JobSheet";
import { Menu } from "./controls";
import { Skeleton, toast } from "./feedback";
import { ChangeTile } from "./PkgTile";
import { Sheet } from "./Sheet";
import { Button, Glyph } from "./ui";

const fail = (e: unknown) => void toast(String(e), { tone: "danger" });
const plural = (n: number, one: string, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;
/** "Alpha", "Alpha and Beta" or "3 sites". */
export const onSites = (names: string[]) => (names.length > 2 ? `${names.length} sites` : names.join(" and "));

/** What a rule calls the thing this change updates; null for a change no rule can hold. */
export function packageOf(a: Action): { kind: Rule["kind"]; package: string } | null {
  if (a.do === "update_plugin") return { kind: "plugin", package: a.plugin };
  if (a.do === "update_theme") return { kind: "theme", package: a.theme };
  return a.do === "update_core" ? { kind: "core", package: "wordpress" } : null;
}

type NewRule = Omit<Rule, "id" | "created_at">;
const same = (a: NewRule, b: NewRule) => a.site_id === b.site_id && a.kind === b.kind && a.package === b.package && a.rule === b.rule && a.version === b.version;

async function add(r: NewRule, words: string) {
  try {
    const made = (await api.addRule(r)).rules.find((x) => same(x, r));
    toast(words, { undo: made && (() => api.removeRule(made.id).catch(fail)) });
  } catch (e) {
    fail(e);
  }
}

/** Ends these rules. A rule can cover more than the row it was ended from, so the words say how far. */
export async function stopIgnoring(name: string, ids: number[]) {
  try {
    const gone = (await api.rules()).rules.filter((r) => ids.includes(r.id));
    for (const id of ids) await api.removeRule(id);
    toast(`${name} is no longer ignored${gone.some((r) => r.site_id === null) ? " on any site" : ""}.`, {
      undo: async () => {
        for (const { id: _, created_at: __, ...r } of gone) await api.addRule(r).catch(fail);
      },
    });
  } catch (e) {
    fail(e);
  }
}

type Item = { name: string; from?: string | null; to?: string | null; change: PlanRow["change"] };
export const dontWait = ({ name, to, change }: Item) =>
  add({ ...packageOf(change.action)!, site_id: null, rule: "no_wait", version: to!, name }, `${name} ${to} doesn't wait any more.`);

/**
 * The row menu's rules. Ignoring an update that fixes a known vulnerability asks first. `node` holds the
 * dialog and the "What's new" sheet, and stays while the row it came from leaves the list.
 */
export function useRowRules() {
  const [ask, setAsk] = useState<{ rule: NewRule; words: string; vuln: Vulnerability; to: string } | null>(null);
  const [news, setNews] = useState<Item | null>(null);
  const items = (r: Item & { site: string }, vuln?: Vulnerability) => {
    const p = packageOf(r.change.action);
    if (!p || !r.to) return [];
    const { name, to, site } = r;
    const ignore = (site_id: number | null, version: string | null, words: string) => () => {
      const rule: NewRule = { ...p, site_id, rule: "ignore", version, name };
      if (vuln) setAsk({ rule, words, vuln, to });
      else add(rule, words);
    };
    const id = r.change.site_id;
    return [
      { label: "What's new", run: () => setNews(r) },
      { label: `Ignore version ${to}`, run: ignore(null, to, `${name} ${to} is ignored on every site.`) },
      // WordPress is ignored one version at a time: its updates close security holes.
      ...(p.kind === "core"
        ? [{ label: `Ignore ${to} on ${site}`, run: ignore(id, to, `${name} ${to} is ignored on ${site}.`) }]
        : [
            { label: `Ignore on ${site}`, run: ignore(id, null, `Updates of ${name} are ignored on ${site}.`) },
            { label: "Ignore on every site", run: ignore(null, null, `Updates of ${name} are ignored on every site.`) },
          ]),
    ];
  };
  const node = (
    <>
      {news && <WhatsNew item={news} onClose={() => setNews(null)} />}
      {ask && (
        <Sheet
          dialog
          title={`Ignore ${ask.rule.name} ${ask.to}?`}
          icon={
            <span className="tile warning">
              <Glyph name="shield" />
            </span>
          }
          onClose={() => setAsk(null)}
          footer={
            <>
              <Button onClick={() => setAsk(null)}>Keep the update</Button>
              <Button
                kind="danger"
                onClick={() => {
                  setAsk(null);
                  add(ask.rule, ask.words);
                }}
              >
                Ignore it
              </Button>
            </>
          }
        >
          <p>
            {(ask.vuln.count ?? 1) > 1 ? `${vulnTitle(ask.vuln)}. ${ask.to} fixes ${ask.vuln.offer?.left ? "some of them" : "them"}.` : `${ask.rule.name} ${ask.vuln.installed} has a known vulnerability that ${ask.to} fixes.`} Ignore it anyway?
          </p>
        </Sheet>
      )}
    </>
  );
  return { items, node, whatsNew: setNews };
}

/** The changes between the installed and the offered version, as plain text from the core. */
export function WhatsNew({ item: { name, from, to, change }, onClose }: { item: Item; onClose: () => void }) {
  const [said, setSaid] = useState<Changes | null>(null);
  const [failed, setFailed] = useState<string | null>(null);
  const p = packageOf(change.action)!;
  const read = () => {
    setFailed(null);
    api.packageChanges(p.kind, p.package, from ?? "", to ?? "").then(setSaid, (e) => setFailed(String(e)));
  };
  useEffect(read, []);
  return (
    <Sheet
      title={`${name} ${from ? `${from} to ` : ""}${to}`}
      intro={said?.releases.length ? "What changed, in the maker's own words." : "What's new"}
      onClose={onClose}
      footer={
        <>
          {said?.link && (
            <Button onClick={() => api.openLink(said.link!).catch(fail)}>
              {p.kind === "core" ? `Read about ${to}` : "Open on WordPress.org"}
              <Glyph name="external" />
            </Button>
          )}
          <Button onClick={onClose}>Close</Button>
        </>
      }
    >
      <div className="wn-text">
        {failed ? (
          <p className="callout warning with-act" role="alert">
            <Glyph name="alert" />
            <span>
              <b>{failed}</b>
            </span>
            <Button small onClick={read}>
              Try again
            </Button>
          </p>
        ) : !said ? (
          <Skeleton label={`Reading what's new in ${name}`} rows={5} />
        ) : (
          <>
            {said.releases.map((r) => (
              <section key={r.version} aria-label={`Version ${r.version}`}>
                <h3>
                  {r.version} {r.date && <small>{day(r.date) || r.date}</small>}
                </h3>
                <Lines text={r.text} />
              </section>
            ))}
            {said.note && (
              <p className="callout">
                <Glyph name="info" />
                <span>{said.note}</span>
              </p>
            )}
          </>
        )}
      </div>
    </Sheet>
  );
}

/** Lines that start with "• " as a list, the rest as paragraphs. */
function Lines({ text }: { text: string }) {
  const out: ReactNode[] = [];
  let list: string[] = [];
  const flush = () => {
    if (list.length) out.push(<ul key={out.length}>{list.map((l, i) => <li key={i}>{l}</li>)}</ul>);
    list = [];
  };
  for (const l of text.split("\n").filter(Boolean))
    if (l.startsWith("• ")) list.push(l.slice(2));
    else flush(), out.push(<p key={out.length}>{l}</p>);
  flush();
  return out.length ? <>{out}</> : <p className="dim">The maker wrote nothing about this version.</p>;
}

/** "Ignored by you" or "Waits until 30 December", with the way out. */
export function HeldPill({ held }: { held: NonNullable<Row["held"]> }) {
  // Ignoring a fix is a risk someone took, so it stays in view; a wait is only a note.
  const risky = held.fixes && held.by === "ignored";
  return (
    <span className={`st pill ${risky ? "warning" : ""}`}>
      <Glyph name={risky ? "alert" : held.by === "ignored" ? "minus-circle" : held.by === "waits" ? "clock" : "info"} />
      {held.reason}
    </span>
  );
}

export function LetThrough({ item, small = true }: { item: Item & { held?: Row["held"] }; small?: boolean }) {
  const [busy, setBusy] = useState(false);
  const h = item.held;
  if (!h || h.by === "unknown" || (h.by === "ignored" && !h.rules?.length)) return null;
  const go = () => {
    setBusy(true);
    (h.by === "ignored" ? stopIgnoring(item.name, h.rules!) : dontWait(item)).finally(() => setBusy(false));
  };
  return (
    <Button small={small} disabled={busy} aria-label={h.by === "ignored" ? `Stop ignoring ${item.name}` : undefined} onClick={go}>
      {h.by === "ignored" ? "Stop ignoring" : `Don't wait for ${item.to}`}
    </Button>
  );
}

/** Sites where WordPress updates this plugin or theme by itself, so a rule in WP Sites HQ doesn't stop it. */
export function autoSites(sites: Site[], inventory: Map<number, SiteInventory>, kind: "plugin" | "theme", id: string, only?: number | null): Site[] {
  return sites.filter((s) => (only == null || s.id === only) && inventory.get(s.id)?.inventory[kind === "plugin" ? "plugins" : "themes"].some((p) => p.id === id && p.auto_update));
}

/** Said wherever such a rule is, with the way to turn them off; the app never does that by itself. No connector can for a theme. */
export function AutoNote({ name, plugin, on, waits, onPlan }: { name: string; /** None for a theme. */ plugin?: string; on: Site[]; waits?: boolean; onPlan: (title: string, rows: PlanRow[]) => void }) {
  if (on.length === 0) return null;
  return (
    <p className={plugin ? "callout warning with-act" : "callout warning"}>
      <Glyph name="alert" />
      <span>
        WordPress updates {name} by itself on {onSites(on.map((s) => s.name))}. {waits ? "Waiting" : "Ignoring it"} here doesn&rsquo;t stop that.{!plugin && " Turn it off in the site's WordPress dashboard, under Appearance > Themes."}
      </span>
      {plugin && <Button
        small
        arrow
        onClick={() =>
          onPlan(
            `Turn off automatic updates of ${name}`,
            on.map((s) => ({ site: s.name, icon: s.icon, name, label: `Turn off automatic updates of ${name}`, change: { site_id: s.id, action: { do: "auto_update_plugin", plugin, on: false } } })),
          )
        }
      >
        Turn off automatic updates
      </Button>}
    </p>
  );
}

const SHOW = 50;

/** Under the updates: how many are on hold, and why once it is opened. */
export function OnHold({ rows, sites, onPlan, onNews }: { rows: Row[]; sites: Site[]; onPlan: (title: string, rows: PlanRow[]) => void; onNews: (r: Item) => void }) {
  const [open, setOpen] = useState(false);
  const [shown, setShown] = useState(SHOW);
  if (rows.length === 0) return null;
  // One line for each update and reason, however many sites have it.
  const groups = new Map<string, Row[]>();
  for (const r of rows) {
    const p = packageOf(r.change.action)!;
    const key = [p.kind, p.package, r.from, r.to, r.held!.reason, r.held!.note, r.held!.rules?.join()].join("|");
    groups.set(key, [...(groups.get(key) ?? []), r]);
  }
  const list = [...groups.entries()];
  return (
    <section className="card onhold" aria-labelledby="on-hold">
      <div className="card-head">
        <h2 id="on-hold">
          {rows.length === 1 ? "1 update is" : `${rows.length} updates are`} on hold
        </h2>
        <Button small className="ghost" aria-expanded={open} aria-controls="on-hold-list" aria-label={open ? "Hide the updates on hold" : "Show the updates on hold"} onClick={() => setOpen(!open)}>
          {open ? "Hide" : "Show"}
        </Button>
      </div>
      <div id="on-hold-list" hidden={!open}>
        {open && (
          <>
            <ul>
              {list.slice(0, shown).map(([key, all]) => {
                const r = all[0];
                const h = r.held!;
                const p = packageOf(r.change.action)!;
                const auto = sites.filter((s) => all.some((x) => x.auto && x.change.site_id === s.id));
                return (
                  <li key={key}>
                    <ChangeTile action={r.change.action} name={r.name} />
                    <span className="oh-what">
                      <b>
                        {r.name} {r.to}
                      </b>
                      <small>
                        On {onSites(all.map((x) => x.site))}
                        {r.from && `, now ${r.from}`}
                      </small>
                    </span>
                    <span className="oh-why">
                      <HeldPill held={h} />
                      {(h.fixes || h.note) && (
                        <small>
                          {[h.fixes && "It fixes a known vulnerability.", h.note].filter(Boolean).join(" ")}
                        </small>
                      )}
                    </span>
                    <span className="oh-acts">
                      <LetThrough item={r} />
                      <Menu small className="icon-btn" label={`More for ${r.name} ${r.to}`} items={[{ label: "What's new", run: () => onNews(r) }]} />
                    </span>
                    <AutoNote name={r.name} plugin={p.kind === "plugin" ? p.package : undefined} on={auto} waits={h.by !== "ignored"} onPlan={onPlan} />
                  </li>
                );
              })}
            </ul>
            {list.length > shown && (
              <div className="card-foot">
                <span className="dim grow">
                  {shown} of {plural(list.length, "update")} shown
                </span>
                <Button small onClick={() => setShown(shown + SHOW)}>
                  Show more
                </Button>
              </div>
            )}
          </>
        )}
      </div>
    </section>
  );
}

