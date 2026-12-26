// SPDX-License-Identifier: GPL-3.0-or-later
// A report being made: its real pages on the left, what is in it on the right. Each change is
// kept for the client's next report and drawn again; only the pages it changed are replaced.
import { listen } from "@tauri-apps/api/event";
import { useEffect, useRef, useState, type CSSProperties } from "react";
import { api, fileBase64, type DrawnReport, type OpenReport, type ReportAsk, type ReportBranding, type ReportChoices, type ReportEdits, type ReportPart, type SavedReport, type Site } from "../api";
import { ColorInput, FilePicker, Menu, Select } from "../components/controls";
import { Button, Glyph, HeadActions, Status } from "../components/ui";
import { SiteTile } from "../components/SiteTile";
import { Skeleton, toast } from "../components/feedback";
import { month as monthName } from "../format";
import { picture, type ReportHead } from "./Reports";

const PARTS: Record<ReportPart, string> = { uptime: "Uptime", speed: "Speed", updates: "Updates", security: "Security", published: "Published", store: "Shop sales", search: "Google search" };
const NUMBERS = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
const count = (n: number, one: string) => `${NUMBERS[n] ?? n} ${n === 1 ? one : `${one}s`}`;
const big = (s: string) => s[0].toUpperCase() + s.slice(1);
const fail = (e: unknown) => toast(String(e), { tone: "danger" });
/** The core refuses more, so a huge file isn't read for nothing. */
const LOGO_MAX = 1024 * 1024;
const NEXT_MAX = 5;

/** Where a file is, as an address a browser or a mail opens on this computer. */
export const fileLink = (path: string) => {
  const p = path.replace(/\\/g, "/");
  return `file://${p.startsWith("/") ? "" : "/"}${p.split("/").map(encodeURIComponent).join("/").replace(/^([A-Za-z])%3A/, "$1:")}`;
};

type Props = {
  ask: ReportAsk;
  again: number | null;
  name: string;
  sites: Site[];
  onHead: (h: ReportHead | null) => void;
  onSaved: () => void;
  onBack: () => void;
  onSecurity: () => void;
};

/**
 * The report's state: opened once, then drawn after each change. One drawing runs at a time, and the
 * newest change waits for it, so typing never queues up work.
 */
function useReport(ask: ReportAsk, again: number | null) {
  const [open, setOpen] = useState<OpenReport | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [edits, setEdits] = useState<ReportEdits | null>(null);
  const [drawn, setDrawn] = useState<DrawnReport | null>(null);
  const [pages, setPages] = useState<string[]>([]);
  const [reading, setReading] = useState<Map<number, string>>(new Map());
  const now = useRef<{ id: number; edits: ReportEdits } | null>(null);
  const have = useRef(new Map<string, string>());
  const timer = useRef(0);
  const waits = useRef<{ keep: boolean } | null>(null);
  const work = useRef<Promise<void> | null>(null);
  const gone = useRef(false);

  const step = async () => {
    while (waits.current && now.current) {
      const { keep } = waits.current;
      const { id, edits } = now.current;
      waits.current = null;
      try {
        const d = await api.drawReport(id, edits, keep);
        const got = new Map<string, string>();
        // The pages that changed; the old ones stay on screen until all are here.
        await Promise.all([...new Set(d.pages)].map(async (p) => got.set(p, have.current.get(p) ?? picture(await api.reportPage(id, p)))));
        if (gone.current || now.current?.id !== id) continue;
        have.current = got;
        setDrawn(d);
        setPages(d.pages.map((p) => got.get(p)!));
      } catch (e) {
        // A newer change is on its way: its answer is the one that counts.
        if (!gone.current && !waits.current && now.current?.id === id) fail(e);
      }
    }
  };
  /** Draw now, and wait for it. */
  const settle = async () => {
    clearTimeout(timer.current);
    work.current ??= step().finally(() => (work.current = null));
    await work.current;
  };
  const redraw = (keep: boolean, wait: number) => {
    waits.current = { keep: keep || !!waits.current?.keep };
    clearTimeout(timer.current);
    timer.current = window.setTimeout(settle, wait);
  };
  const edit = (next: ReportEdits, keep = true) => {
    if (!now.current) return;
    now.current.edits = next;
    setEdits(next);
    redraw(keep, 200);
  };
  /** Read the sites. A second try keeps what was changed since the first. */
  const load = async () => {
    setError(null);
    setReading(new Map());
    const mine = now.current?.edits;
    if (!mine) setOpen(null);
    try {
      const o = await api.openReport(ask, again);
      if (gone.current) return;
      const next = mine ?? { choices: o.choices, branding: o.branding };
      now.current = { id: o.id, edits: next };
      setOpen(o);
      setEdits(next);
      redraw(false, 0);
      return o;
    } catch (e) {
      if (gone.current) return;
      if (mine) fail(e);
      else setError(String(e));
    }
  };
  useEffect(() => {
    gone.current = false;
    const off = listen<{ site: number; what: string }>("report-reading", (e) => setReading((m) => new Map(m).set(e.payload.site, e.payload.what)));
    load();
    return () => {
      // What was typed last is still kept.
      if (waits.current?.keep) settle();
      gone.current = true;
      off.then((f) => f()).catch(() => {});
    };
  }, []);
  return { open, setOpen, error, edits, drawn, pages, reading, load, edit, settle };
}

export function ReportEditor({ ask, again, name, sites, onHead, onSaved, onBack, onSecurity }: Props) {
  const r = useReport(ask, again);
  const { open, edits, drawn, pages } = r;
  const [panel, setPanel] = useState<"contents" | "words" | "brand">("contents");
  const [saved, setSaved] = useState<(SavedReport & { where: string }) | null>(null);
  const [saving, setSaving] = useState(false);
  const [retrying, setRetrying] = useState(false);
  const month = monthName(`${ask.month}-01`);
  const own = ask.client_id === null ? sites.filter((s) => ask.site_ids.includes(s.id)) : sites.filter((s) => s.client_id === ask.client_id);
  const n = open?.sites.length ?? own.length;

  useEffect(() => {
    onHead({ title: name, about: n ? `${month}, ${count(n, "site")}` : month, back: onBack });
  }, [n]);
  useEffect(() => () => onHead(null), []);

  const edit = (next: ReportEdits, keep?: boolean) => {
    setSaved(null);
    r.edit(next, keep);
  };
  const save = async (documents = false) => {
    if (!open || !edits) return;
    setSaving(true);
    try {
      const s = await api.saveReport(open.id, edits, documents);
      setSaved({ ...s, where: documents ? "Documents" : "Downloads" });
      toast(`Saved ${s.pdf.split(/[\\/]/).pop()}`, { action: { label: "Show in folder", run: () => api.showFile(s.pdf).catch(fail) } });
      onSaved();
    } catch (e) {
      toast(String(e), { tone: "danger", action: documents ? undefined : { label: "Save in Documents", run: () => save(true) } });
    } finally {
      setSaving(false);
    }
  };
  const retry = async () => {
    setRetrying(true);
    const o = await r.load();
    setRetrying(false);
    if (o && !o.misses.length) toast("Everything is in the report now.");
  };

  const ready = !!open && pages.length > 0;
  return (
    <div className="page with-side rp-edit">
      <HeadActions>
        <span role="status">{saved && <Status tone="ok">Saved in {saved.where}</Status>}</span>
        {saved && (
          <>
            <Button onClick={() => api.openFile(saved.pdf).catch(fail)}>
              Open the PDF
              <Glyph name="external" />
            </Button>
            <Menu
              label="More ways to open or share"
              items={[
                { label: "Open the web page", run: () => api.openFile(saved.html).catch(fail) },
                { label: "Copy a link to the file", run: () => navigator.clipboard.writeText(fileLink(saved.pdf)).then(() => toast("Copied. The link works on this computer only."), () => fail("Couldn't copy the link.")) },
                { label: "Show in folder", run: () => api.showFile(saved.pdf).catch(fail) },
              ]}
            />
          </>
        )}
        <Button kind="primary" disc="download" disabled={!ready || saving} onClick={() => save()}>
          {saving ? "Saving…" : saved ? "Save again" : "Save as PDF"}
        </Button>
      </HeadActions>
      <Preview month={month} letter={!!edits?.choices.letter} pages={pages} drawn={drawn}>
        {!ready && <Reading own={own} month={month} reading={r.reading} error={r.error} onRetry={r.load} done={!!open} />}
      </Preview>
      <aside className="insp rp-panel" aria-label="What is in the report">
        <div className="rp-tab">
          {/* Always three, so they share the row; nothing here can end up in a "More" menu. */}
          <div className="segmented" role="group" aria-label="Part to edit">
            {(["contents", "words", "brand"] as const).map((p) => (
              <button key={p} type="button" aria-pressed={panel === p} onClick={() => setPanel(p)}>
                {{ contents: "Contents", words: "Words", brand: "Branding" }[p]}
              </button>
            ))}
          </div>
        </div>
        <div className="rp-in" key={panel}>
          {!open && !r.error && <Skeleton label="Waiting for the sites…" rows={7} />}
          {open && edits && (
            <>
              {open.misses.length > 0 && <Misses open={open} busy={retrying} onRetry={retry} />}
              {open.changed.length > 0 && <Changed list={open.changed} />}
              {open.differs.length > 0 && <Differs list={open.differs} onSecurity={onSecurity} />}
              {panel === "contents" && <Contents open={open} c={edits.choices} onChange={(choices) => edit({ ...edits, choices })} />}
              {panel === "words" && <Words c={edits.choices} onChange={(choices) => edit({ ...edits, choices })} />}
              {panel === "brand" && (
                <Branding
                  open={open}
                  b={edits.branding}
                  darker={drawn?.darker}
                  onChange={(branding, keep) => edit({ ...edits, branding }, keep)}
                  onOwn={async (on) => {
                    // What was typed belongs to the branding it was typed for.
                    await r.settle();
                    const branding = await api.setReportBranding(ask.client_id!, on);
                    r.setOpen({ ...open, own: on });
                    edit({ ...edits, branding }, false);
                  }}
                />
              )}
            </>
          )}
        </div>
        <div role="status" className="rp-note">
          {drawn?.missing && (
            <p className="callout warning">
              <Glyph name="alert" />
              <span>
                No font on this computer has {[...drawn.missing].length === 1 ? "this letter" : "these letters"}: <b>{[...drawn.missing].slice(0, 12).join(" ")}</b>. The report shows an empty box instead. Install a font that has them, then start WP Sites HQ again.
              </span>
            </p>
          )}
        </div>
      </aside>
    </div>
  );
}

/** The pages as they will be saved. Each keeps its size while its picture changes, so nothing jumps. */
function Preview({ month, letter, pages, drawn, children }: { month: string; letter: boolean; pages: string[]; drawn: DrawnReport | null; children: React.ReactNode }) {
  const [zoom, setZoom] = useState<"fit" | "100">("fit");
  const [at, setAt] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const sheets = () => [...(box.current?.querySelectorAll<HTMLElement>(".rp-paper") ?? [])];
  const look = () => {
    const b = box.current;
    if (!b) return;
    const line = b.scrollTop + b.clientHeight * 0.4;
    setAt(Math.max(0, sheets().filter((p) => p.offsetTop - b.offsetTop <= line).length - 1));
  };
  useEffect(look, [pages.length, zoom, letter]);
  const go = (to: number) => {
    const b = box.current;
    const p = sheets()[to];
    if (b && p) b.scrollTo({ top: p.offsetTop - b.offsetTop - 8, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  };
  const last = pages.length - 1;
  return (
    <section className="rp-view" aria-label="Preview">
      <div className="rp-tools">
        <span role="status">{pages.length ? `Page ${Math.min(at, last) + 1} of ${pages.length}` : "Preparing the preview"}</span>
        {pages.length > 0 && (
          <>
            <button type="button" className="icon-btn" aria-label="Previous page" disabled={at <= 0} onClick={() => go(at - 1)}>
              <Glyph name="chevron-left" />
            </button>
            <button type="button" className="icon-btn" aria-label="Next page" disabled={at >= last} onClick={() => go(at + 1)}>
              <Glyph name="chevron-right" />
            </button>
            <div className="segmented" role="group" aria-label="Zoom">
              <button type="button" aria-pressed={zoom === "fit"} onClick={() => setZoom("fit")}>
                Fit width
              </button>
              <button type="button" aria-pressed={zoom === "100"} onClick={() => setZoom("100")}>
                100%
              </button>
            </div>
          </>
        )}
      </div>
      {pages.length ? (
        <div className={`rp-scroll ${zoom === "fit" ? "fit" : ""}`} ref={box} tabIndex={0} role="region" aria-label="The report, as it will be saved" onScroll={look} style={{ "--w": letter ? "816px" : "794px", "--r": letter ? "8.5 / 11" : "210 / 297" } as CSSProperties}>
          <div className="sr-only">
            <h2>Summary for {month}</h2>
            {drawn?.summary.map((s, i) => <p key={i}>{s}</p>)}
          </div>
          {pages.map((src, i) => (
            <img key={i} className="rp-paper" src={src} alt={`Page ${i + 1} of the report`} />
          ))}
        </div>
      ) : (
        <div className="rp-scroll">{children}</div>
      )}
    </section>
  );
}

function Reading({ own, month, reading, error, onRetry, done }: { own: Site[]; month: string; reading: Map<number, string>; error: string | null; onRetry: () => void; done: boolean }) {
  if (error)
    return (
      <div className="rp-read" role="alert">
        <h2>The report couldn&rsquo;t be made</h2>
        <p>{error}</p>
        <div>
          <Button onClick={onRetry}>
            Try again
            <Glyph name="refresh" />
          </Button>
        </div>
      </div>
    );
  const word = month.split(" ")[0];
  return (
    <div className="rp-read">
      <h2 role="status">{done ? "Laying out the pages" : own.length ? `Reading ${word} from ${count(own.length, "site")}` : `Reading ${word} from your sites`}</h2>
      {own.length > 0 && (
        <ul>
          {own.map((s) => {
            const what = reading.get(s.id);
            return (
              <li key={s.id}>
                <SiteTile site={s} />
                <b>{s.name}</b>
                {done || what === "" ? (
                  <Status tone="ok">Read</Status>
                ) : (
                  <span className="busy">
                    <Glyph name="loader" />
                    {what ? big(what) : "Waiting"}
                  </span>
                )}
              </li>
            );
          })}
        </ul>
      )}
      <p className="dim">Uptime, updates and security are on this computer already. Posts, sales and searches are read from the sites.</p>
    </div>
  );
}

const SHOWN = 4;
function Misses({ open, busy, onRetry }: { open: OpenReport; busy: boolean; onRetry: () => void }) {
  const m = open.misses;
  return (
    <div className="callout warning rp-warn" role="status">
      <Glyph name="alert" />
      <div>
        <p>
          <b>{big(count(m.length, "figure"))} couldn&rsquo;t be read</b>
        </p>
        <ul>
          {m.slice(0, SHOWN).map((x) => (
            <li key={x.site + x.what}>
              {x.site}: {x.what}. {x.why}
            </li>
          ))}
          {m.length > SHOWN && <li>And {count(m.length - SHOWN, "more").replace(/s$/, "")}.</li>}
        </ul>
        <p>The report says so in {m.length === 1 ? "its" : "their"} place. Turn a section off to leave it out.</p>
        <Button small disabled={busy} onClick={onRetry}>
          {busy ? "Trying again…" : "Try again"}
          <Glyph name="refresh" />
        </Button>
      </div>
    </div>
  );
}

function Changed({ list }: { list: OpenReport["changed"] }) {
  return (
    <div className="callout rp-warn">
      <Glyph name="info" />
      <div>
        <p>
          <b>Not the same as the last one you saved</b>
        </p>
        <ul>
          {list.map(([what, then, now]) => (
            <li key={what}>
              {what}: {then} then, {now} now
            </li>
          ))}
        </ul>
      </div>
    </div>
  );
}

/** For the agency only: a client can do nothing with it, and it is often harmless. */
function Differs({ list, onSecurity }: { list: OpenReport["differs"]; onSecurity: () => void }) {
  const says = list.map(([site, what]) => `Files of ${what} on ${site} differ from WordPress.org\u2019s copies.`);
  return (
    <div className="callout rp-warn">
      <Glyph name="info" />
      <div>
        {says.length === 1 ? (
          <p>{says[0]} This isn&rsquo;t in the report.</p>
        ) : (
          <>
            <ul>
              {says.slice(0, SHOWN).map((s) => (
                <li key={s}>{s}</li>
              ))}
              {says.length > SHOWN && <li>And {count(says.length - SHOWN, "more site")}.</li>}
            </ul>
            <p>This isn&rsquo;t in the report.</p>
          </>
        )}
        <button type="button" className="link" onClick={onSecurity}>
          Open Security
        </button>
      </div>
    </div>
  );
}

function Contents({ open, c, onChange }: { open: OpenReport; c: ReportChoices; onChange: (c: ReportChoices) => void }) {
  const list = useRef<HTMLUListElement>(null);
  const on = (k: string) => !c.off.includes(k);
  const set = (k: string, yes: boolean) => onChange({ ...c, off: yes ? c.off.filter((x) => x !== k) : [...c.off, k] });
  const usual = open.parts.map((p) => p.part);
  const order = [...new Set([...(c.order as ReportPart[]).filter((p) => usual.includes(p)), ...usual])];
  const part = (k: ReportPart) => open.parts.find((p) => p.part === k)!;
  const live = order.filter((k) => part(k).live);
  const move = (k: ReportPart, by: 1 | -1) => {
    const other = live[live.indexOf(k) + by];
    onChange({ ...c, order: order.map((x) => (x === k ? other : x === other ? k : x)) });
    // The row moved under the button. Keep the focus on it, or on its other button at the end.
    requestAnimationFrame(() => {
      const b = [...(list.current?.querySelectorAll<HTMLButtonElement>(`[data-part="${k}"] button`) ?? [])];
      (b[by < 0 ? 0 : 1]?.disabled ? b[by < 0 ? 1 : 0] : b[by < 0 ? 0 : 1])?.focus();
    });
  };
  const row = (k: string, label: string, note = "") => (
    <label>
      <input type="checkbox" checked={on(k)} onChange={(e) => set(k, e.target.checked)} />
      <span>{label}</span>
      {note && <small>{note}</small>}
    </label>
  );
  return (
    <>
      <div className="rp-sec">
        <h3>First page</h3>
        <ul>
          <li className="fixed">
            Summary<small>Always in</small>
          </li>
          <li className={on("figures") ? "" : "off"}>{row("figures", "The month in figures")}</li>
          <li className={on("note") ? "" : "off"}>{row("note", "Your note", c.note.trim() ? "" : "Empty")}</li>
        </ul>
      </div>
      <div className="rp-sec">
        <h3>{open.sites.length > 1 ? "For each site" : "About the site"}</h3>
        <ul ref={list}>
          {live.map((k, i) => (
            <li key={k} data-part={k} className={on(k) ? "" : "off"}>
              {row(k, PARTS[k])}
              <button type="button" className="icon-btn" aria-label={`Move ${PARTS[k]} up`} disabled={i === 0} onClick={() => move(k, -1)}>
                <Glyph name="arrow-up" />
              </button>
              <button type="button" className="icon-btn down" aria-label={`Move ${PARTS[k]} down`} disabled={i === live.length - 1} onClick={() => move(k, 1)}>
                <Glyph name="arrow-up" />
              </button>
            </li>
          ))}
          {order
            .filter((k) => !part(k).live)
            .map((k) => (
              <li key={k} className="off dead">
                <label>
                  <input type="checkbox" disabled />
                  <span>{PARTS[k]}</span>
                  <small>{part(k).why}</small>
                </label>
              </li>
            ))}
        </ul>
      </div>
      <div className="rp-sec">
        <h3>Last page</h3>
        <ul>
          <li className={on("next") ? "" : "off"}>{row("next", "What you suggest next", c.next.some((n) => n.title.trim()) ? "" : "Empty")}</li>
          <li className="fixed">
            How it was measured<small>Always in</small>
          </li>
        </ul>
      </div>
      <label className="field">
        <span>Paper</span>
        <Select className="input" aria-label="Paper" value={c.letter ? "letter" : "a4"} onChange={(e) => onChange({ ...c, letter: e.target.value === "letter" })}>
          <option value="a4">A4</option>
          <option value="letter">US Letter</option>
        </Select>
      </label>
      {open.client && <p className="rp-kept">These choices are kept for {open.client} next month.</p>}
    </>
  );
}

function Words({ c, onChange }: { c: ReportChoices; onChange: (c: ReportChoices) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const add = useRef<HTMLButtonElement>(null);
  const set = (i: number, n: Partial<ReportChoices["next"][number]>) => onChange({ ...c, next: c.next.map((x, k) => (k === i ? { ...x, ...n } : x)) });
  return (
    <>
      <label className="field">
        <span>Your note</span>
        <textarea className="input" rows={8} maxLength={5000} placeholder="What mattered this month, in a few lines" value={c.note} onChange={(e) => onChange({ ...c, note: e.target.value })} />
        <small>On the first page, under your name. Leave it empty to leave it out.</small>
      </label>
      <div className="field">
        <span id="rp-next">What you suggest next</span>
        <small>Up to five. Each needs a title.</small>
      </div>
      <div className="rp-nexts" ref={box} role="group" aria-labelledby="rp-next">
        {c.next.map((n, i) => (
          <div className="rp-next" key={i}>
            <div className="row">
              <input className="input" aria-label={`Suggestion ${i + 1}: title`} placeholder="Title" maxLength={300} value={n.title} onChange={(e) => set(i, { title: e.target.value })} />
              <button
                type="button"
                className="icon-btn"
                aria-label={`Remove suggestion ${i + 1}`}
                onClick={() => {
                  onChange({ ...c, next: c.next.filter((_, k) => k !== i) });
                  add.current?.focus();
                }}
              >
                <Glyph name="trash" />
              </button>
            </div>
            <textarea className="input" rows={2} aria-label={`Suggestion ${i + 1}: why`} placeholder="Why, in a sentence or two" maxLength={5000} value={n.why} onChange={(e) => set(i, { why: e.target.value })} />
          </div>
        ))}
        <div>
          <Button
            small
            ref={add}
            // Not `disabled`: the focus is here after a suggestion is removed or added.
            aria-disabled={c.next.length >= NEXT_MAX || undefined}
            onClick={() => {
              if (c.next.length >= NEXT_MAX) return;
              onChange({ ...c, next: [...c.next, { title: "", why: "" }] });
              requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(".rp-next:nth-last-child(2) input")?.focus());
            }}
          >
            Add a suggestion
            <Glyph name="plus" />
          </Button>
        </div>
      </div>
      <p className="rp-kept">Next month starts with an empty note. Suggestions stay until you remove them.</p>
    </>
  );
}

const MIME = { svg: "image/svg+xml", png: "image/png", jpg: "image/jpeg" };

function Branding({ open, b, darker, onChange, onOwn }: { open: OpenReport; b: ReportBranding; darker?: string | null; onChange: (b: ReportBranding, keep?: boolean) => void; onOwn: (on: boolean) => Promise<void> }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const client = open.ask.client_id;
  const box = useRef<HTMLDivElement>(null);
  const logo = async (file?: File) => {
    setError(null);
    if (file && file.size > LOGO_MAX) return setError("This file is over 1 MB. Use a smaller one.");
    setBusy(true);
    try {
      onChange({ ...b, logo: await api.setReportLogo(client, file ? await fileBase64(file) : null) }, false);
      requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("button")?.focus());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <>
      {client !== null && open.client && (
        <div className="field">
          <span>Use this branding for</span>
          <div className="segmented" role="group" aria-label="Use this branding for">
            <button type="button" aria-pressed={!open.own} onClick={() => open.own && onOwn(false).catch(fail)}>
              All reports
            </button>
            <button type="button" aria-pressed={open.own} onClick={() => !open.own && onOwn(true).catch(fail)}>
              This client
            </button>
          </div>
          <small>{open.own ? `Only ${open.client} gets this. Other clients keep your usual branding.` : "Changes show in every client's next report."}</small>
        </div>
      )}
      <div className="field" ref={box}>
        <span>Logo</span>
        {b.logo ? (
          <div className="rp-logo">
            <img src={`data:${MIME[b.logo.ext]};base64,${b.logo.data}`} alt="Your logo" />
            <Button small disabled={busy} aria-label="Remove the logo" onClick={() => logo()}>
              Remove
            </Button>
          </div>
        ) : (
          <FilePicker label="Choose a logo" accept=".png,.jpg,.jpeg,.svg,image/png,image/jpeg,image/svg+xml" hint="or drop it here" disabled={busy} busy={busy ? "Checking…" : undefined} onFile={(f) => f && logo(f)} />
        )}
        {error && (
          <span className="err" role="alert">
            {error}
          </span>
        )}
        <small>PNG, JPG or SVG, up to 1 MB. It stays on this computer.</small>
      </div>
      <label className="field">
        <span>Business name</span>
        <input className="input" maxLength={120} value={b.name} onChange={(e) => onChange({ ...b, name: e.target.value })} />
      </label>
      <div className="field">
        <span>Accent colour</span>
        <ColorInput label="Accent colour" value={b.accent} onChange={(accent) => onChange({ ...b, accent })} />
      </div>
      <label className="field">
        <span>Contact line</span>
        <input className="input" maxLength={300} value={b.contact} onChange={(e) => onChange({ ...b, contact: e.target.value })} />
        <small>At the foot of every page.</small>
      </label>
      <label className="row check">
        <input type="checkbox" checked={b.white_label} onChange={(e) => onChange({ ...b, white_label: e.target.checked })} />
        <span>Leave out &ldquo;Made with WP Sites HQ&rdquo;</span>
      </label>
      {/* Last in the panel, so choosing a colour doesn't move the fields under it. */}
      <div role="status">
        {darker && (
          <p className="callout">
            <Glyph name="info" />
            <span>
              This colour is too light to read as words on white. The band keeps it. Words and chart lines use <b className="mono">{darker}</b>.
            </span>
          </p>
        )}
      </div>
    </>
  );
}
