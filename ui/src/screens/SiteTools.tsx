// SPDX-License-Identifier: GPL-3.0-or-later
// Classic Monks Pro's own lists from every site shown: broken links, emails, scheduled tasks and code snippets.
// Each is read when it is opened and is gone when the page is left. All of it is text from the sites: only a web
// address becomes a link.
import "../styles/screens/site-tools.css";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, hasPro, hasTool, noTools, type EmailList, type EmailRow, type LinkRow, type Site, type SiteList, type SnippetRow, type TaskList, type TaskRow } from "../api";
import { Menu, SearchInput, Segmented, Tabs } from "../components/controls";
import { Empty, Skeleton, toast } from "../components/feedback";
import { Page, Toolbar } from "../components/page";
import { Sheet } from "../components/Sheet";
import { SiteTile } from "../components/SiteTile";
import { Button, Glyph, Status, type GlyphName } from "../components/ui";
import { nowOffline } from "../fleet";
import { dayTime, time } from "../format";
import { showSetting } from "./ClassicMonks";

type Tab = "links" | "emails" | "tasks" | "snippets";
/** What each list needs: its tool, and the switch on the Classic Monks page that turns it on. */
const LISTS: Record<Tab, { label: string; tool: string; part: string; setting: string }> = {
  links: { label: "Broken links", tool: "get-broken-links", part: "Broken Link Detection", setting: "Broken Link Detection" },
  emails: { label: "Emails", tool: "get-email-logs", part: "Email logging", setting: "Email Logging" },
  tasks: { label: "Scheduled tasks", tool: "list-cron-events", part: "Scheduled tasks", setting: "" },
  snippets: { label: "Snippets", tool: "list-snippets", part: "The Code Manager", setting: "Code Manager" },
};
const TABS = Object.keys(LISTS) as Tab[];
const ABOUT_PRO = "https://classicmonks.com";
/** Sites read at the same time, and rows drawn before "Show 100 more". */
const AT_ONCE = 6;
const ROWS = 100;
/** Site notes shown one each; more fold into one. */
const NOTES = 3;
/** The missing sites' line stays away until their number changes. */
const HIDDEN = "mc-site-tools-missing";

const bySite = (a: Site, b: Site) => a.name.localeCompare(b.name, undefined, { numeric: true });
const names = (sites: Site[]) => {
  const all = sites.map((s) => s.name);
  return all.length <= 3 ? all.join(all.length === 2 ? " and " : ", ").replace(/, ([^,]*)$/, " and $1") : `${all.slice(0, 2).join(", ")} and ${all.length - 2} more`;
};

/** Why a site has no such list here, or null when it does. */
type Reason = "pro" | "basic" | "sign_in" | "allow";
function missing(s: Site, tool: string): Reason | null {
  if (s.sign_in_again || noTools(s)) return "sign_in";
  if (s.mode === "basic") return "basic";
  if (hasTool(s, tool)) return null;
  return hasPro(s) ? "allow" : "pro";
}
const WHY: Record<Reason, (n: number) => string> = {
  pro: (n) => (n === 1 ? "doesn't have Classic Monks Pro" : "don't have Classic Monks Pro"),
  basic: (n) => (n === 1 ? "is in Basic mode" : "are in Basic mode"),
  sign_in: (n) => (n === 1 ? "needs you to sign in" : "need you to sign in"),
  allow: (n) => (n === 1 ? "has Classic Monks Pro, but this list isn't allowed or is newer than its version" : "have Classic Monks Pro, but this list isn't allowed or is newer than their version"),
};

/** A web address, for what may become a link. Everything else a site sends stays text. */
function web(url: string): URL | null {
  try {
    const u = new URL(url);
    return u.protocol === "https:" || u.protocol === "http:" ? u : null;
  } catch {
    return null;
  }
}
const open = (url: string, site?: number) => api.openLink(url, site).catch((e) => toast(String(e), { tone: "danger" }));

/** One site's answer: what was read last stays when a later read fails. */
type Read<L> = { list?: L; at?: number; search: string; error?: string; reading: boolean };

/**
 * A list from many sites, a few at a time; each site's rows show as they come. `ask` reads one site from `offset`.
 * Searching asks only the sites whose list didn't fit: the others are all here.
 */
function useLists<R, L extends SiteList<R>>(sites: Site[], ask: (site: number, offset: number, search: string) => Promise<L>, search: string) {
  const [reads, setReads] = useState<Record<number, Read<L>>>({});
  const now = useRef(reads);
  const turn = useRef<Record<number, number>>({});
  const waiting = useRef<(() => Promise<void>)[]>([]);
  const running = useRef(0);
  const gone = useRef(false);
  const put = (id: number, r: Read<L>) => {
    now.current = { ...now.current, [id]: r };
    if (!gone.current) setReads(now.current);
  };
  const next = () => {
    while (running.current < AT_ONCE && waiting.current.length) {
      running.current++;
      waiting.current.shift()!().finally(() => {
        running.current--;
        next();
      });
    }
  };
  /** Reads a site's list again, as much of it as is shown, or its next page. */
  const read = useCallback(
    (id: number, more = false) => {
      const mine = (turn.current[id] = (turn.current[id] ?? 0) + 1);
      const had = now.current[id];
      put(id, { ...had, search: had?.search ?? search, error: undefined, reading: true });
      return new Promise<void>((done) => {
        waiting.current.push(async () => {
          const have = had?.list?.rows ?? [];
          let list: L | undefined;
          try {
            let rows: R[] = more ? have : [];
            const upTo = more ? rows.length + 1 : Math.max(1, have.length);
            while (rows.length < upTo && !gone.current) {
              list = await ask(id, rows.length, search);
              if (!list.rows.length) break;
              rows = [...rows, ...list.rows];
              // Only the links have pages.
              if (list.rows.length < ROWS || list.total == null || rows.length >= list.total) break;
            }
            if (mine === turn.current[id] && list) put(id, { list: { ...list, rows }, at: Date.now() / 1000, search, reading: false });
          } catch (e) {
            if (mine === turn.current[id]) put(id, { ...now.current[id], error: String(e), reading: false });
          }
          done();
        });
        next();
      });
    },
    [ask, search],
  );
  const ids = sites.map((s) => s.id).join(",");
  // What to list changed (another choice above the table): start over.
  useEffect(() => {
    // `turn` goes on counting: an answer to the old question is still on its way.
    now.current = {};
    setReads({});
    for (const id in turn.current) turn.current[id]++;
    waiting.current = [];
  }, [ask]);
  useEffect(() => {
    for (const s of sites) {
      const r = now.current[s.id];
      const all = r?.list && r.search === "" && r.list.rows.length < ROWS;
      if (!r || (r.search !== search && !all)) read(s.id);
    }
    // `ids` stands for the sites.
  }, [ids, read]);
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      waiting.current = [];
    };
  }, []);
  return { reads, read };
}

type Row<R> = { site: Site; r: R };
type TableProps<R, L extends SiteList<R>> = {
  tab: Tab;
  sites: Site[];
  offline: boolean;
  siteF: number | null;
  /** As typed, and as asked of the sites a moment later. */
  typed: string;
  search: string;
  ask: (site: number, offset: number, search: string) => Promise<L>;
  /** The words of a row a search looks in. */
  words: (r: R) => string;
  order?: (a: R, b: R) => number;
  /** The table with its columns, around the rows. */
  table: (body: ReactNode) => ReactNode;
  legend: string;
  empty: string;
  emptyMore: string;
  row: (x: Row<R>, act: Act) => ReactNode;
  /** Notes about the sites themselves, from their lists. */
  notes?: (lists: { site: Site; list: L }[]) => ReactNode;
  above?: (lists: { site: Site; list: L }[]) => ReactNode;
  cut: (names: string) => string;
  onOff: (site: Site) => void;
};
/** Runs a change to a row once, says how it went, and reads the site's list again. */
type Act = { busy: boolean; run: (work: () => Promise<Said>) => void };
type Said = { text: string; undo?: () => Promise<Said> };

function List<R extends { id?: number }, L extends SiteList<R>>(p: TableProps<R, L>) {
  const { tab, sites, siteF, typed, search, offline } = p;
  const { reads, read } = useLists<R, L>(sites, p.ask, search);
  const [limit, setLimit] = useState(ROWS);
  const [busy, setBusy] = useState<Set<number>>(new Set());
  const body = useRef<HTMLTableSectionElement>(null);
  useEffect(() => setLimit(ROWS), [p.ask, siteF, typed]);

  const shown = sites.filter((s) => siteF == null || s.id === siteF);
  const lists = shown.flatMap((site) => (reads[site.id]?.list ? [{ site, list: reads[site.id].list! }] : []));
  const want = typed.trim().toLowerCase();
  const all: Row<R>[] = lists.flatMap(({ site, list }) => list.rows.filter((r) => !want || p.words(r).toLowerCase().includes(want)).map((r) => ({ site, r })));
  if (p.order) all.sort((a, b) => p.order!(a.r, b.r));
  const rows = all.slice(0, limit);
  // More of a site's list than is here. The links can go on; the others say so.
  const cut = lists.filter(({ list }) => (list.total != null ? list.total > list.rows.length : list.rows.length >= ROWS));
  const goOn = tab === "links" ? cut : [];
  const more = () => {
    setLimit(limit + ROWS);
    // The sites whose rows end within what is shown next.
    let end = 0;
    for (const { site, list } of lists) {
      end += list.rows.length;
      if (end <= limit + ROWS && goOn.some((c) => c.site === site)) read(site.id, true);
    }
  };

  const act = (site: Site, id: number): Act => ({
    busy: busy.has(id),
    run: async (work) => {
      if (busy.has(id)) return;
      setBusy((b) => new Set(b).add(id));
      const at = [...(body.current?.rows ?? [])].findIndex((tr) => tr.dataset.id === String(id));
      const say = async (w: () => Promise<Said>) => {
        try {
          const { text, undo } = await w();
          toast(text, { undo: undo && (() => say(undo)) });
        } catch (e) {
          toast(String(e), { tone: "danger" });
        }
        // Whatever the answer was, what the site has now is what counts.
        await read(site.id);
      };
      await say(work);
      setBusy((b) => new Set([...b].filter((x) => x !== id)));
      // The row went: a keyboard user goes on from the one that took its place.
      requestAnimationFrame(() => {
        if (document.activeElement !== document.body) return;
        const left = body.current?.rows;
        const to = left?.length ? left[Math.min(Math.max(at, 0), left.length - 1)] : null;
        (to?.querySelector<HTMLElement>("button") ?? document.getElementById("content"))?.focus();
      });
    },
  });

  const off = shown.filter((s) => reads[s.id]?.list?.off);
  const failed = shown.filter((s) => reads[s.id]?.error);
  const reading = shown.filter((s) => reads[s.id]?.reading && !reads[s.id]?.list);
  const oldest = Math.min(...shown.flatMap((s) => reads[s.id]?.at ?? []));
  const first = reading.length > 0 || shown.some((s) => !reads[s.id]);

  let table;
  if (rows.length) {
    table = (
      <>
        <p className="legend" id={`${tab}-legend`}>
          {p.legend}
        </p>
        {p.table(
          <tbody ref={body}>
            {rows.map((x) => (
              <tr key={`${x.site.id}-${x.r.id ?? (x.r as unknown as SnippetRow).file}`} data-id={x.r.id}>
                {p.row(x, act(x.site, x.r.id ?? 0))}
              </tr>
            ))}
          </tbody>,
        )}
        <div className="card-foot">
          <span className="count" role="status">
            {rows.length < all.length || goOn.length ? `${rows.length} shown` : `${all.length} in all`}
            {first ? `, ${reading.length === 1 ? "1 site" : `${reading.length} sites`} still to answer` : ""}
          </span>
          {(rows.length < all.length || goOn.length > 0) && (
            <Button small onClick={more} disabled={goOn.some((c) => reads[c.site.id]?.reading)}>
              Show 100 more
            </Button>
          )}
        </div>
      </>
    );
  } else if (first) {
    table = <Skeleton label={`Reading ${LISTS[tab].label.toLowerCase()} on ${shown.length === 1 ? shown[0].name : `${shown.length} sites`}…`} />;
  } else if (!lists.length) {
    table = (
      <Empty alert title={shown.length === 1 ? `${shown[0].name} didn't answer` : "No site answered"} action={<Button onClick={() => shown.forEach((s) => read(s.id))}>Try again</Button>}>
        <p>{offline ? "This computer is offline. Nothing was changed." : reads[shown[0].id]?.error}</p>
      </Empty>
    );
  } else if (off.length === lists.length) {
    table = (
      <Empty title={`${LISTS[tab].part} is off`}>
        <p>It is off on {off.length === 1 ? off[0].name : "every site shown"}, so there is nothing to list. Turn it on in the site&rsquo;s Classic Monks settings.</p>
      </Empty>
    );
  } else {
    table = (
      <Empty picture={want ? "search" : "done"} title={want ? "Nothing matches" : p.empty}>
        <p>{want ? "Try other words, or clear the search." : p.emptyMore}</p>
      </Empty>
    );
  }

  return (
    <>
      {offline && lists.length > 0 && (
        <div className="callout with-act">
          <Glyph name="unplug" />
          <span role="status">
            <b>This computer is offline.</b> The list shows what was read at {time(oldest)}.
          </span>
          <Button small onClick={async () => ((await nowOffline()) ? toast("This computer is still offline.", { tone: "info" }) : shown.forEach((s) => read(s.id)))}>
            Try again
          </Button>
        </div>
      )}
      {p.above?.(lists)}
      <section className="card" aria-label={LISTS[tab].label}>
        {table}
      </section>
      {(off.length > 0 || cut.length > goOn.length || failed.length > 0 || p.notes) && (
        <ul className="pnotes" aria-label="Notes about your sites">
          {p.notes?.(lists)}
          {!offline && lists.length > 0 && (
            <Each sites={failed} many={(n) => `${n} sites didn't answer`} icon="alert" tone="warning">
              {(s) => ({
                text: `${s.name} didn't answer. ${reads[s.id].error}${reads[s.id].at ? ` Its rows are from ${time(reads[s.id].at!)}.` : ""}`,
                act: "Try again",
                label: `Try again: ${s.name}`,
                run: () => void read(s.id),
              })}
            </Each>
          )}
          <Each sites={off} many={(n) => `${LISTS[tab].part} is off on ${n} sites`} icon="info">
            {(s) => ({ text: `${LISTS[tab].part} is off on ${s.name}.`, act: "Open its settings", label: `Open its settings: ${s.name}`, run: () => p.onOff(s) })}
          </Each>
          {cut.length > goOn.length && (
            <li className="callout">
              <Glyph name="info" />
              <span>{p.cut(names(cut.map((c) => c.site)))}</span>
            </li>
          )}
        </ul>
      )}
    </>
  );
}

type NoteOf = { text: string; act: string; label: string; run: () => void };
/** A note for each site, or one that opens into them when there are many. */
function Each({ sites, many, icon, tone, children }: { sites: Site[]; many: (n: number) => string; icon: GlyphName; tone?: string; children: (s: Site) => NoteOf }) {
  const [each, setEach] = useState(false);
  if (sites.length > NOTES && !each)
    return (
      <li className={`callout with-act ${tone ?? ""}`}>
        <Glyph name={icon} />
        <span>
          {many(sites.length)}: {names(sites)}.
        </span>
        <Button small onClick={() => setEach(true)}>
          Show each site
        </Button>
      </li>
    );
  return sites.map((s) => {
    const n = children(s);
    return (
      <li key={s.id} className={`callout with-act ${tone ?? ""}`}>
        <Glyph name={icon} />
        <span>{n.text}</span>
        <Button small aria-label={n.label} onClick={n.run}>
          {n.act}
        </Button>
      </li>
    );
  });
}

const SiteCell = ({ site }: { site: Site }) => (
  <td>
    <span className="site" data-tip={site.name}>
      <SiteTile site={site} size="sm" />
      <span className="cut">{site.name}</span>
    </span>
  </td>
);
/** Text from a site on one line, whole in its tip. */
const Cut = ({ text, className, none }: { text: string; className?: string; none?: string }) => (
  <span className={`cut ${className ?? ""}`} data-tip={text || undefined}>
    {text || <span className="dim">{none}</span>}
  </span>
);
/** The quieter second line of a cell. */
const Sub = ({ text, className }: { text: string; className?: string }) =>
  text ? (
    <span className={`sub cut ${className ?? ""}`} data-tip={text}>
      {text}
    </span>
  ) : null;
/** Words from a line's start, for the middle of one. */
const lower = (s: string) => s.replace(/^[A-Z](?=[a-z])/, (c) => c.toLowerCase());
const Tool = ({ icon, label, tip, disabled, onClick }: { icon: GlyphName; label: string; tip: string; disabled?: boolean; onClick: () => void }) => (
  <button type="button" className="icon-btn" aria-label={label} data-tip={tip} disabled={disabled} onClick={onClick}>
    <Glyph name={icon} />
  </button>
);

type ConfirmProps = { title: string; children: ReactNode; go: string; danger?: boolean; onGo: () => void; onClose: () => void };
function Confirm({ title, children, go, danger, onGo, onClose }: ConfirmProps) {
  return (
    <Sheet
      dialog
      fit
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button className="ghost" onClick={onClose}>
            Close without changes
          </Button>
          <Button
            kind={danger ? "danger" : "primary"}
            onClick={() => {
              onClose();
              onGo();
            }}
          >
            {go}
          </Button>
        </>
      }
    >
      <p className="ask">{children}</p>
    </Sheet>
  );
}

const CODES: Record<number, string> = {
  400: "bad request",
  401: "asks for a login",
  403: "refused",
  404: "not found",
  405: "refused",
  408: "too slow",
  410: "gone for good",
  429: "too many visits",
  500: "server error",
  502: "server error",
  503: "not available now",
  504: "too slow",
};
const problem = (l: LinkRow) => (l.code > 0 ? `${l.code}, ${CODES[l.code] ?? (l.code >= 500 ? "server error" : l.error || "an error")}` : l.error || "No answer");
/** A page by its path when it is on the site, else its whole address. */
const pageOf = (l: LinkRow, site: Site) => {
  const [u, home] = [web(l.page), web(site.url)];
  return u && home && u.host === home.host ? u.pathname + u.search : l.page;
};

type Common = Pick<TableProps<never, SiteList<never>>, "sites" | "offline" | "siteF" | "typed" | "search" | "onOff">;

function Links(p: Common) {
  const [show, setShow] = useState<"broken" | "maybe">("broken");
  const [asking, setAsking] = useState<{ x: Row<LinkRow>; act: Act } | null>(null);
  const ask = useCallback((site: number, offset: number) => api.linksList(site, show === "maybe", offset), [show]);
  return (
    <>
      <Segmented
        label="Which links"
        options={[
          { id: "broken", label: "Broken" },
          { id: "maybe", label: "Maybe" },
        ]}
        value={show}
        onChange={setShow}
      />
      <List<LinkRow, SiteList<LinkRow>>
        {...p}
        // The tool has no search: what is typed looks in the rows that are here.
        search=""
        tab="links"
        ask={ask}
        words={(l) => `${l.url} ${l.page} ${l.code}`}
        legend={
          show === "broken"
            ? "Links on your pages that lead nowhere. Dates are in each site's own time zone."
            : "Links that refused the site's check or were slow: these often work for people, so open one before you change it. Dates are in each site's own time zone."
        }
        empty={show === "broken" ? "No broken links found" : "No doubtful links"}
        emptyMore={show === "broken" ? "Each site looks for them by itself. Links that may work are under Maybe." : "Links that sometimes answer show here."}
        cut={() => ""}
        table={(body) => (
          <table className="t" aria-label="Broken links" aria-describedby="links-legend">
            <colgroup>
              <col className="c-fill" />
              <col className="c-wide" />
              <col className="c-text" />
              <col className="c-act-lg" />
            </colgroup>
            <thead>
              <tr>
                <th scope="col">Address</th>
                <th scope="col">Problem</th>
                <th scope="col">Site</th>
                <th scope="col" className="act">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            {body}
          </table>
        )}
        row={(x, act) => {
          const l = x.r;
          const page = pageOf(l, x.site);
          return (
            <>
              <td>
                {/* The app opens other sites only over https. */}
                {web(l.url)?.protocol === "https:" ? (
                  <button type="button" className="linkish m" data-tip={l.url} onClick={() => open(l.url)}>
                    {l.url}
                  </button>
                ) : (
                  <Cut className="m" text={l.url} none="no address" />
                )}
                <Sub text={page && `On ${page}`} />
              </td>
              <td>
                <span className="site" data-tip={problem(l)}>
                  <Status tone={l.warning ? "warning" : "danger"}>
                    <span className="cut">{problem(l)}</span>
                  </Status>
                </span>
                <Sub text={l.checked && `Checked ${lower(dayTime(l.checked) || l.checked)}`} />
              </td>
              <SiteCell site={x.site} />
              <td className="act">
                <div className="rowacts">
                  <Button small disabled={act.busy} aria-label={`${act.busy ? "Working…" : "Replace"}: ${l.url} on ${page}`} onClick={() => setAsking({ x, act })}>
                    {act.busy ? "Working…" : "Replace"}
                  </Button>
                  <Tool icon="external" label={`Open the page ${page} on ${x.site.name}`} tip="Open the page" disabled={!web(l.page)} onClick={() => open(l.page, x.site.id)} />
                  <Tool
                    icon="refresh"
                    label={`Check ${page} on ${x.site.name} again`}
                    tip="Check this page again"
                    disabled={act.busy || !hasTool(x.site, "rescan-post-links")}
                    onClick={() =>
                      act.run(async () => {
                        const n = await api.rescanLinks(l.id);
                        return { text: n === 0 ? `No broken links on ${page} now.` : `${page} has ${n === 1 ? "1 broken link" : `${n} broken links`}.` };
                      })
                    }
                  />
                </div>
              </td>
            </>
          );
        }}
      />
      {asking && <Replace {...asking} onClose={() => setAsking(null)} />}
    </>
  );
}

function Replace({ x, act, onClose }: { x: Row<LinkRow>; act: Act; onClose: () => void }) {
  const [url, setUrl] = useState("");
  const [bad, setBad] = useState(false);
  const typed = url.trim();
  const same = typed === x.r.url;
  const fine = !!web(typed) && /^https?:\/\//i.test(typed) && !/\s/.test(typed) && !same;
  const go = () => {
    if (!fine) return setBad(true);
    onClose();
    act.run(async () => {
      const done = await api.replaceLink(x.r.id, typed);
      return {
        text: `Replaced in ${done.places === 1 ? "1 place" : `${done.places} places`} on ${x.site.name}.`,
        undo:
          done.undo == null
            ? undefined
            : async () => {
                await api.undoLink(done.undo!);
                return { text: "The old link is back." };
              },
      };
    });
  };
  return (
    <Sheet
      dialog
      fit
      title="Replace a broken link"
      intro={`On ${pageOf(x.r, x.site)}, ${x.site.name}`}
      onClose={onClose}
      footer={
        <>
          <Button className="ghost" onClick={onClose}>
            Close without changes
          </Button>
          <Button kind="primary" onClick={go}>
            Replace the link
          </Button>
        </>
      }
    >
      <form
        onSubmit={(e) => {
          e.preventDefault();
          go();
        }}
      >
        <div className="field">
          <span>Old address</span>
          <p className="old">{x.r.url}</p>
        </div>
        <label className="field">
          <span>New address</span>
          <input
            className="input"
            type="text"
            inputMode="url"
            autoFocus
            placeholder="https://"
            value={url}
            aria-invalid={bad && !fine}
            aria-describedby="new-url-err new-url-note"
            onChange={(e) => setUrl(e.target.value)}
            onBlur={() => url && setBad(true)}
          />
          <span className="err" id="new-url-err">
            {bad && !fine ? (same ? "That is the address the link has now." : "Enter a full web address that starts with https:// or http://.") : ""}
          </span>
          <small id="new-url-note">Changes every copy of it on that page.</small>
        </label>
      </form>
    </Sheet>
  );
}

const MAIL: Record<string, [string, "ok" | "danger" | "unknown"]> = {
  sent: ["Sent", "ok"],
  failed: ["Failed", "danger"],
  suppressed: ["Held back", "unknown"],
};
const mail = (e: EmailRow) => MAIL[e.status] ?? [e.status || "Not known", "unknown"];

function Emails(p: Common) {
  const [show, setShow] = useState<"failed" | "sent" | "all">("failed");
  const [asking, setAsking] = useState<{ x: Row<EmailRow>; act: Act } | null>(null);
  const [error, setError] = useState<Row<EmailRow> | null>(null);
  const ask = useCallback((site: number, _: number, search: string) => api.emailsList(site, show === "all" ? "" : show, search), [show]);
  return (
    <>
      <Segmented
        label="Which emails"
        options={[
          { id: "failed", label: "Failed" },
          { id: "sent", label: "Sent" },
          { id: "all", label: "All" },
        ]}
        value={show}
        onChange={setShow}
      />
      <List<EmailRow, EmailList>
        {...p}
        tab="emails"
        ask={ask}
        words={(e) => `${e.to} ${e.subject}`}
        order={(a, b) => b.at.localeCompare(a.at)}
        legend="Newest first, from each site's own log and in its time zone. Nothing of it is saved in WP Sites HQ."
        empty={show === "failed" ? "No failed emails in the log" : "No emails in the log"}
        emptyMore={show === "failed" ? "Emails a site couldn't send show here." : "Emails show here once a site sends one."}
        cut={(n) => `The newest 100 emails of ${n} are listed. Search to find older ones.`}
        above={(lists) => {
          const rates = lists.flatMap(({ site, list }) => (list.sent_rate == null ? [] : [{ site, rate: list.sent_rate }])).sort((a, b) => a.rate - b.rate);
          if (!rates.length) return null;
          return (
            <p className="rates">
              {rates
                .slice(0, 3)
                .map((r) => `${+r.rate.toFixed(1)}% sent in 30 days on ${r.site.name}`)
                .join(" · ")}
              {rates.length > 3 && ` · more on ${rates.length - 3} other ${rates.length === 4 ? "site" : "sites"}`}
            </p>
          );
        }}
        table={(body) => (
          <table className="t" aria-label="Emails" aria-describedby="emails-legend">
            <colgroup>
              <col className="c-fill" />
              <col className="c-status" />
              <col className="c-text" />
              <col className="c-act-lg" />
            </colgroup>
            <thead>
              <tr>
                <th scope="col">Email</th>
                <th scope="col">Status and time</th>
                <th scope="col">Site</th>
                <th scope="col" className="act">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            {body}
          </table>
        )}
        row={(x, act) => {
          const e = x.r;
          const [word, tone] = mail(e);
          return (
            <>
              <td>
                <Cut text={e.subject} none="no subject" />
                <Sub text={e.to && `To ${e.to}`} />
              </td>
              <td>
                <Status tone={tone}>{word}</Status>
                <Sub text={dayTime(e.at) || e.at} />
              </td>
              <SiteCell site={x.site} />
              <td className="act">
                <div className="rowacts">
                  {e.status === "failed" && <Tool icon="info" label={`See the error for “${e.subject}”`} tip="See the error" onClick={() => setError(x)} />}
                  {e.status === "failed" && !e.can_send && <span className="sub">The site tries again</span>}
                  {e.can_send && hasTool(x.site, "resend-email") && (
                    <Button small disabled={act.busy} aria-label={`${act.busy ? "Sending…" : "Send again"}: “${e.subject}” to ${e.to}`} onClick={() => setAsking({ x, act })}>
                      {act.busy ? "Sending…" : "Send again"}
                    </Button>
                  )}
                </div>
              </td>
            </>
          );
        }}
      />
      {asking && (
        <Confirm
          title="Send this email again?"
          go="Send again"
          onClose={() => setAsking(null)}
          onGo={() =>
            asking.act.run(async () => {
              await api.resendEmail(asking.x.r.id);
              return { text: `Sent again from ${asking.x.site.name}.` };
            })
          }
        >
          Send “{asking.x.r.subject}” to {asking.x.r.to} again? It goes to the same people as before.
        </Confirm>
      )}
      {error && (
        <Sheet
          dialog
          fit
          title="Why it wasn't sent"
          intro={`“${error.r.subject}” to ${error.r.to}`}
          onClose={() => setError(null)}
          footer={
            <Button kind="primary" onClick={() => setError(null)}>
              Close
            </Button>
          }
        >
          <p className="ask">{error.r.error || `${error.site.name} didn't write down why.`}</p>
        </Sheet>
      )}
    </>
  );
}

/** How often a task repeats, in words; the site's own name for a rhythm without a plain one. */
function every(t: TaskRow): string {
  if (!t.schedule) return "Runs once";
  const unit = (n: number, one: string) => (n === 1 ? `Every ${one}` : `Every ${n} ${one}s`);
  for (const [secs, word] of [[604800, "week"], [86400, "day"], [3600, "hour"], [60, "minute"]] as const)
    if (t.interval >= secs && t.interval % secs === 0) return unit(t.interval / secs, word);
  return t.schedule;
}

function Tasks(p: Common) {
  const [asking, setAsking] = useState<{ x: Row<TaskRow>; act: Act; what: "run" | "delete" } | null>(null);
  const ask = useCallback((site: number, _: number, search: string) => api.tasksList(site, search), []);
  const on = asking?.x;
  return (
    <>
      <List<TaskRow, TaskList>
        {...p}
        tab="tasks"
        ask={ask}
        words={(t) => t.hook}
        order={(a, b) => a.at - b.at}
        legend="Soonest first, in this computer's time. A task more than 10 minutes late by its site's own clock is overdue."
        empty="No scheduled tasks"
        emptyMore="WordPress and its plugins add their own."
        cut={(n) => `The next 100 tasks of ${n} are listed. Search to find the others.`}
        notes={(lists) => {
          const stuck = lists.filter(({ list }) => list.stuck);
          return stuck.map(({ site }) => (
            <li key={site.id} className="callout warning">
              <Glyph name="alert" />
              <span>Scheduled tasks aren&rsquo;t running on {site.name}. The host may have to run WP-Cron.</span>
            </li>
          ));
        }}
        table={(body) => (
          <table className="t" aria-label="Scheduled tasks" aria-describedby="tasks-legend">
            <colgroup>
              <col className="c-fill" />
              <col className="c-text" />
              <col className="c-text" />
              <col className="c-act-lg" />
            </colgroup>
            <thead>
              <tr>
                <th scope="col">Task</th>
                <th scope="col">Next run</th>
                <th scope="col">Site</th>
                <th scope="col" className="act">
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            {body}
          </table>
        )}
        row={(x, act) => {
          const t = x.r;
          return (
            <>
              <td>
                <Cut className="m" text={t.hook} none="no name" />
                <Sub className="args" text={t.args} />
              </td>
              <td>
                {t.late ? <Status tone="warning">{dayTime(t.at)}</Status> : dayTime(t.at)}
                <Sub text={t.late ? `Overdue. ${every(t)}` : every(t)} />
              </td>
              <SiteCell site={x.site} />
              <td className="act">
                <div className="rowacts">
                  <Button small disabled={act.busy || !hasTool(x.site, "run-cron-event")} aria-label={`${act.busy ? "Working…" : "Run now"}: ${t.hook} on ${x.site.name}`} onClick={() => setAsking({ x, act, what: "run" })}>
                    {act.busy ? "Working…" : "Run now"}
                  </Button>
                  <Tool icon="trash" label={`Delete ${t.hook} from ${x.site.name}`} tip="Delete" disabled={act.busy || !hasTool(x.site, "delete-cron-event")} onClick={() => setAsking({ x, act, what: "delete" })} />
                </div>
              </td>
            </>
          );
        }}
      />
      {asking && on && asking.what === "run" && (
        <Confirm
          title="Run this task now?"
          go="Run now"
          onClose={() => setAsking(null)}
          onGo={() =>
            asking.act.run(async () => {
              await api.runTask(on.r.id);
              return { text: `Ran ${on.r.hook} on ${on.site.name}.` };
            })
          }
        >
          Run {on.r.hook} on {on.site.name} now? It does whatever the plugin made it for.
        </Confirm>
      )}
      {asking && on && asking.what === "delete" && (
        <Confirm
          title="Delete this scheduled task?"
          go="Delete the task"
          danger
          onClose={() => setAsking(null)}
          onGo={() =>
            asking.act.run(async () => {
              const { undo } = await api.deleteTask(on.r.id);
              return {
                text: `Deleted ${on.r.hook} from ${on.site.name}.`,
                undo:
                  undo == null
                    ? undefined
                    : async () => {
                        await api.undoTask(undo);
                        return { text: `${on.r.hook} is back on ${on.site.name}.` };
                      },
              };
            })
          }
        >
          {on.r.hook} on {on.site.name}. The plugin that made it may add it again.
        </Confirm>
      )}
    </>
  );
}

const RUNS: Record<string, string> = {
  init: "Everywhere",
  frontend: "On the site",
  backend: "In the dashboard",
  wp_head: "In every page's head",
  wp_footer: "At the end of every page",
  wp_body_open: "At the start of every page",
  admin_head: "In the dashboard's head",
  admin_footer: "At the end of the dashboard",
  login_enqueue_scripts: "On the login page",
  before_content: "Before the content",
  after_content: "After the content",
};

function Snippets(p: Common) {
  const ask = useCallback((site: number, _: number, search: string) => api.snippetsList(site, search), []);
  return (
    <List<SnippetRow & { id?: number }, SiteList<SnippetRow>>
      {...p}
      tab="snippets"
      ask={ask}
      words={(s) => `${s.name} ${s.description}`}
      legend="The code each site's Code Manager keeps. Change it there: WP Sites HQ only lists it, never its code."
      empty="No snippets"
      emptyMore="Code added in a site's Code Manager shows here."
      cut={(n) => `The first 100 of ${n} are listed. Search to find the others.`}
      table={(body) => (
        <table className="t" aria-label="Snippets" aria-describedby="snippets-legend">
          <colgroup>
            <col className="c-fill" />
            <col className="c-wide" />
            <col className="c-text" />
            <col className="c-wide" />
          </colgroup>
          <thead>
            <tr>
              <th scope="col">Name</th>
              <th scope="col">On or draft</th>
              <th scope="col">Site</th>
              <th scope="col" className="act">
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          {body}
        </table>
      )}
      row={({ site, r: s }) => (
        <>
          <td>
            <Cut className="name" text={s.name || s.file} none="no name" />
            <Sub text={s.description} />
          </td>
          <td>
            {s.on ? <Status tone="ok">On</Status> : <Status tone="unknown">Draft</Status>}
            <Sub text={[s.kind.replace("_", " "), RUNS[s.runs] ? lower(RUNS[s.runs]) : s.runs || "where it is placed"].filter(Boolean).join(", ")} />
          </td>
          <SiteCell site={site} />
          <td className="act">
            <Button
              small
              aria-label={`Open in Code Manager: ${s.name || s.file} on ${site.name}`}
              onClick={() => open(`${site.url.replace(/\/$/, "")}/wp-admin/admin.php?page=classic-monks-code&action=edit&file=${encodeURIComponent(s.file)}`, site.id)}
            >
              Open in Code Manager
              <Glyph name="external" />
            </Button>
          </td>
        </>
      )}
    />
  );
}

/** One line about the sites that aren't in the list, by reason. Hidden, it stays away until their number changes. */
function Missing({ out }: { out: { site: Site; why: Reason }[] }) {
  const [hidden, setHidden] = useState(() => localStorage.getItem(HIDDEN));
  const [show, setShow] = useState(false);
  if (!out.length || hidden === String(out.length)) return null;
  const by = (["pro", "allow", "basic", "sign_in"] as const).map((why) => [why, out.filter((o) => o.why === why).map((o) => o.site)] as const).filter(([, s]) => s.length);
  return (
    <div className="callout with-act missing">
      <Glyph name="info" />
      <span>
        {out.length === 1 ? "1 site isn't listed" : `${out.length} sites aren't listed`}: {by.map(([why, s]) => `${s.length} ${WHY[why](s.length)}`).join(", ")}.
        {show && (
          <ul>
            {by.map(([why, s]) => (
              <li key={why}>
                <b>{s.map((x) => x.name).join(", ")}</b> {WHY[why](s.length)}.
              </li>
            ))}
          </ul>
        )}
      </span>
      <span className="rowacts">
        <Button small aria-expanded={show} aria-label={show ? "Show less about the sites that aren't listed" : "Show the sites that aren't listed"} onClick={() => setShow(!show)}>
          {show ? "Show less" : "Show"}
        </Button>
        <Tool
          icon="x"
          label="Hide this line until the number changes"
          tip="Hide"
          onClick={() => {
            localStorage.setItem(HIDDEN, String(out.length));
            setHidden(String(out.length));
          }}
        />
      </span>
    </div>
  );
}

export function SiteTools({ sites: given, offline, onSettings }: { sites: Site[]; offline: boolean; onSettings: () => void }) {
  const [tab, setTab] = useState<Tab>("links");
  const [siteF, setSiteF] = useState<number | null>(null);
  const [typed, setTyped] = useState("");
  const [search, setSearch] = useState("");
  useEffect(() => {
    const t = setTimeout(() => setSearch(typed.trim()), 400);
    return () => clearTimeout(t);
  }, [typed]);
  // The core keeps what it listed only while this page is open.
  useEffect(() => () => void api.siteToolsLeft().catch(() => {}), []);

  const sites = useMemo(() => [...given].sort(bySite), [given]);
  const { tool } = LISTS[tab];
  const usable = sites.filter((s) => !missing(s, tool));
  const out = sites.flatMap((site) => {
    const why = missing(site, tool);
    return why ? [{ site, why }] : [];
  });
  const none = !sites.some((s) => TABS.some((t) => !missing(s, LISTS[t].tool)));
  const noPro = out.every((o) => o.why === "pro" || o.why === "basic");
  // A site picked here that isn't in the list any more doesn't leave the page empty.
  const picked = usable.find((s) => s.id === siteF);
  const onOff = (s: Site) => {
    showSetting(s.id, LISTS[tab].setting);
    onSettings();
  };
  const list = { sites: usable, offline, siteF: picked?.id ?? null, typed, search, onOff };

  if (none) {
    return (
      <Page className="site-tools">
        {!noPro && <Missing out={out} />}
        <section className="card">
          <Empty picture="plug" title="These tools come with Classic Monks Pro">
            <p>{noPro ? "It isn't on any of your sites." : "No site you are signed in to gives them to WP Sites HQ."}</p>
            <button type="button" className="link" onClick={() => open(ABOUT_PRO)}>
              About Classic Monks Pro
              <Glyph name="external" />
            </button>
          </Empty>
        </section>
      </Page>
    );
  }
  return (
    <Page className="site-tools">
      <Toolbar label="Which rows to show">
        <SearchInput aria-label="Search the list" placeholder="Search the list" value={typed} onChange={(e) => setTyped(e.target.value)} />
        <Menu
          label="Site"
          className={picked ? "chip on" : "chip"}
          items={[{ label: "Any", checked: !picked, run: () => setSiteF(null) }, ...usable.map((s) => ({ label: s.name, checked: picked?.id === s.id, run: () => setSiteF(s.id) }))]}
        >
          Site: <b>{picked?.name ?? "Any"}</b>
        </Menu>
      </Toolbar>
      <Missing key={out.length} out={out} />
      <Tabs label="Site tools" idBase="site-tools" tabs={TABS.map((id) => ({ id, label: LISTS[id].label }))} value={tab} onChange={setTab} />
      <div className="panel" role="tabpanel" id="site-tools-panel" aria-labelledby={`site-tools-tab-${tab}`}>
        {usable.length === 0 ? (
          <section className="card">
            <Empty picture="plug" title={`No site gives ${LISTS[tab].label.toLowerCase()} here`}>
              <p>The line above says why.</p>
            </Empty>
          </section>
        ) : tab === "links" ? (
          <Links {...list} />
        ) : tab === "emails" ? (
          <Emails {...list} />
        ) : tab === "tasks" ? (
          <Tasks {...list} />
        ) : (
          <Snippets {...list} />
        )}
      </div>
    </Page>
  );
}
