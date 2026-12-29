// SPDX-License-Identifier: GPL-3.0-or-later
// Pictures of a site's pages from before and after its updates: the switch in the review, a line for
// each site while the job runs, and the sheet that compares them. A person decides what a change means.
import "../styles/screens/pictures.css";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, can, usePictures, type Job, type JobItem, type Kept, type Looks, type PicturePage, type Site, type SiteInventory, type SitePictures } from "../api";
import { day, time } from "../format";
import { Menu, Segmented, Tabs } from "./controls";
import { toast } from "./feedback";
import { Sheet } from "./Sheet";
import { Button, Glyph, Status } from "./ui";

const SAYS: Record<Looks, string> = { same: "Looks the same", small: "Small changes", different: "Looks different" };
const TONE = { same: "ok", small: "info", different: "warning" } as const;
const GONE: Record<string, string> = {
  age: "The pictures from this job were deleted after 30 days.",
  room: "The pictures from this job were deleted to make room for newer ones.",
  person: "You deleted the pictures from this job.",
};
/** Pairs shown in the list. With 300 sites the words are enough, and Compare has the pictures. */
const PAIRS = 30;
/** The core names no more changed parts than this. */
const MOST = 40;

const fail = (e: unknown) => toast(String(e), { tone: "danger" });
const pageName = (path: string) => (path === "/" ? "Home page" : path);
const areasLine = (n: number) => (n === 0 ? "No part changed" : `${n >= MOST ? `At least ${n}` : n} ${n === 1 ? "area" : "areas"} changed`);

/** Null while it loads, false when it can't be shown. A picture never changes once it was taken. */
function usePicture(page: PicturePage, after: boolean, small: boolean): string | null | false {
  const has = after ? page.after : page.before;
  const [src, setSrc] = useState<string | null | false>(null);
  useEffect(() => {
    setSrc(null);
    if (!has) return;
    let on = true;
    api.picture(page.id, after, small).then((s) => on && setSrc(s ?? false), () => on && setSrc(false));
    return () => void (on = false);
  }, [page.id, after, small, has]);
  return src;
}

/** In the review: pictures for this once, as Settings says unless it is changed here. */
export function PicturesLine({ on, set }: { on: boolean | null; set: (on: boolean) => void }) {
  const [kept, setKept] = useState<Kept | null>(null);
  const [usual, setUsual] = useState(true);
  useEffect(() => {
    api.picturesBrowser().then(setKept, () => {});
    api.appSettings().then((s) => setUsual(s?.pictures ?? true), () => {});
  }, []);
  if (!kept) return null;
  return (
    <div className="jobshots">
      <input type="checkbox" role="switch" id="job-shots" aria-describedby="job-shots-d" checked={!!kept.browser && (on ?? usual)} disabled={!kept.browser} onChange={(e) => set(e.target.checked)} />
      <div>
        <label htmlFor="job-shots">Take pictures before and after</label>
        <span id="job-shots-d">{kept.browser ? "Adds about 1 minute per site." : "Needs Chrome, Edge, Chromium or Brave on this computer. The other checks still run."}</span>
      </div>
    </div>
  );
}

function Pair({ page }: { page: PicturePage }) {
  const srcs = [usePicture(page, false, true), usePicture(page, true, true)];
  // The words beside it say the same, and Compare has both with a description.
  return (
    <span className="shotpair" aria-hidden="true">
      {srcs.map((s, i) => (s ? <img key={i} src={s} alt="" /> : <i key={i} />))}
    </span>
  );
}

/** What a line says under the site's name: what wasn't compared, page by page. */
function notes(s: SitePictures): string {
  if (s.step === "before" || s.step === "after") return "";
  if (s.step === "between") return "The after pictures follow when its updates are done.";
  const said = s.pages.filter((p) => p.note);
  if (s.pages.length === 1) return said[0]?.note ?? "";
  return said.map((p) => `${pageName(p.path)}: ${p.note}`).join(" ");
}

/** The updates of this job that can be put back from a copy kept on the site. */
function kept(job: Job, site: Site | undefined, inventory: SiteInventory | undefined): { name: string; version: string; item: JobItem }[] {
  if (!site || !inventory) return [];
  return job.items.flatMap((item) => {
    const a = item.action;
    if (item.site_id !== site.id || item.state !== "done" || !item.from_version) return [];
    const now =
      a.do === "update_plugin" && can(site, "rollback_plugin")
        ? inventory.inventory.plugins.find((p) => p.id === a.plugin)
        : a.do === "update_theme" && can(site, "rollback_theme")
          ? inventory.inventory.themes.find((t) => t.id === a.theme)
          : undefined;
    return now?.kept_version && now.kept_version === item.from_version ? [{ name: now.name, version: now.kept_version, item }] : [];
  });
}

const ORDER: Record<Looks, number> = { different: 0, small: 1, same: 3 };

type Props = {
  job: Job;
  sites: Site[];
  inventory?: Map<number, SiteInventory>;
  /** Runs a rollback the person confirmed. */
  onRun: (changes: { site_id: number; action: JobItem["action"] }[], title: string) => void;
};

/** A line for each site of a job that had pictures taken. */
export function JobPictures({ job, sites, inventory, onRun }: Props) {
  const all = usePictures(job.id);
  const [open, setOpen] = useState<number | null>(null);
  if (!all?.length) return null;
  // What a person has to look at comes first, once nothing moves any more.
  const rank = (s: SitePictures) => (s.looks ? ORDER[s.looks] : 2);
  const list = job.finished_at != null ? [...all].sort((a, b) => rank(a) - rank(b)) : all;
  const at = all.find((s) => s.site_id === open);
  return (
    <section className="jobshotlist" aria-labelledby="job-looks">
      <h3 id="job-looks">Before and after</h3>
      <ul>
        {list.map((s, i) => {
          const busy = s.step === "before" || s.step === "after";
          const worst = s.pages.find((p) => p.looks && p.looks === s.looks);
          const note = notes(s);
          return (
            <li key={s.site_id}>
              <div>
                <b>{s.site_name}</b>
                <span role="status">
                  {busy ? "Taking pictures" : s.looks ? <Status tone={TONE[s.looks]}>{SAYS[s.looks]}</Status> : s.step === "done" && s.pages.some((p) => p.before) ? "Not compared" : null}
                </span>
                {note && <small>{note}</small>}
              </div>
              {!busy && worst?.before && worst.after && i < PAIRS && <Pair page={worst} />}
              {s.step === "done" && s.pages.some((p) => p.before || p.after || p.gone) && (
                <Button small aria-label={`Compare: ${s.site_name}`} onClick={() => setOpen(s.site_id)}>
                  Compare
                </Button>
              )}
            </li>
          );
        })}
      </ul>
      {at && (
        <Compare
          jobId={job.id}
          site={at}
          back={kept(job, sites.find((s) => s.id === at.site_id), inventory?.get(at.site_id))}
          onRun={onRun}
          onClose={() => setOpen(null)}
        />
      )}
    </section>
  );
}

type View = "side" | "slide" | "changes";
const VIEWS: { id: View; label: string }[] = [
  { id: "side", label: "Side by side" },
  { id: "slide", label: "Slide" },
  { id: "changes", label: "Changes" },
];

/** "Taken 14:10 and 14:16.", with the day when it wasn't today. */
export function takenLine(before: number | null, after: number | null): string {
  const at = [before, after].filter((t): t is number => t != null);
  if (!at.length) return "";
  const today = at.every((t) => day(t) === day(Date.now() / 1000));
  return `Taken ${at.map((t) => (today ? time(t) : `${day(t)}, ${time(t)}`)).join(" and ")}.`;
}

function Shot({ page, after, outline }: { page: PicturePage; after: boolean; outline?: boolean }) {
  const src = usePicture(page, after, false);
  const frame = useRef<HTMLDivElement>(null);
  // The first change can be far down a long page.
  useEffect(() => {
    if (src && outline && after) frame.current?.querySelector(".shot-area")?.scrollIntoView?.({ block: "center" });
  }, [src, outline, after]);
  const words = page.looks ? `. ${SAYS[page.looks]}, ${areasLine(page.areas.length).toLowerCase()}` : "";
  return (
    <figure>
      <figcaption>{after ? "After" : "Before"}</figcaption>
      <div className="shot" ref={frame}>
        {src === null ? (
          <p role="status">Opening the picture</p>
        ) : src === false ? (
          <p>This picture can&rsquo;t be read any more.</p>
        ) : (
          <img src={src} alt={`${pageName(page.path)} ${after ? "after" : "before"} the update${after ? words : ""}`} />
        )}
        {src && outline && page.areas.map((a, i) => <Outline key={i} at={after ? a.after : a.before} />)}
      </div>
    </figure>
  );
}

// The size every picture has (crates/core/src/pictures/compare.rs).
const [WIDTH, HEIGHT] = [1280, 2400];
const of = (n: number, all: number) => `${(n / all) * 100}%`;
const Outline = ({ at: [x, y, w, h] }: { at: [number, number, number, number] }) =>
  w > 0 && h > 0 ? <i className="shot-area" aria-hidden="true" style={{ left: of(x, WIDTH), top: of(y, HEIGHT), width: of(w, WIDTH), height: of(h, HEIGHT) }} /> : null;

/** The after picture over the one from before, up to a line that is dragged or moved with the arrow keys. */
function Slide({ page }: { page: PicturePage }) {
  const [at, setAt] = useState(50);
  const [before, after] = [usePicture(page, false, false), usePicture(page, true, false)];
  if (before === false || after === false) return <p>One of the pictures can&rsquo;t be read any more.</p>;
  if (!before || !after) return <p role="status">Opening the pictures</p>;
  return (
    <>
    <div className="shot-ends" aria-hidden="true">
      <b>Before</b>
      <b>After</b>
    </div>
    <div className="shot-slide" style={{ "--at": `${at}%` } as React.CSSProperties}>
      <img src={before} alt={`${pageName(page.path)} before the update`} />
      <img className="over" src={after} alt={`${pageName(page.path)} after the update${page.looks ? `. ${SAYS[page.looks]}` : ""}`} />
      <input type="range" min={0} max={100} value={at} aria-label="Line between before and after" aria-valuetext={`${at}% before, ${100 - at}% after`} onChange={(e) => setAt(Number(e.target.value))} />
      <span className="shot-line" aria-hidden="true">
        <i>
          <Glyph name="chevron-left" />
          <Glyph name="chevron-right" />
        </i>
      </span>
    </div>
    </>
  );
}

type CompareProps = { jobId: number; site: SitePictures; back: ReturnType<typeof kept>; onRun: Props["onRun"]; onClose: () => void };

function Compare({ jobId, site, back, onRun, onClose }: CompareProps) {
  // The page that changed most is why somebody opens this.
  const [id, setId] = useState(() => (site.pages.find((p) => p.looks && p.looks === site.looks) ?? site.pages[0]).id);
  const [view, setView] = useState<View>("side");
  const [putting, setPutting] = useState<(typeof back)[0] | null>(null);
  useEffect(() => void api.picturesSeen(jobId, site.site_id).catch(() => {}), [jobId, site.site_id]);
  const panel = useRef<HTMLDivElement>(null);
  // Each page and view starts at its top; Changes then goes on to the first one.
  useLayoutEffect(() => {
    const scroller = panel.current?.closest(".content");
    if (scroller) scroller.scrollTop = 0;
  }, [id, view]);
  const page = site.pages.find((p) => p.id === id) ?? site.pages[0];
  const both = page.before && page.after;
  return (
    <Sheet
      title={`${site.site_name}: before and after`}
      intro="WP Sites HQ never undoes an update because of a picture. Many changes are meant to be there."
      onClose={onClose}
      footer={
        <>
          <span className="sum">{takenLine(page.before_at, page.after || page.looks ? page.taken_at : null)}</span>
          <Button onClick={() => api.openPicturePage(page.id).catch(fail)}>
            Open the page
            <Glyph name="external" />
          </Button>
          {back.length === 1 && <Button onClick={() => setPutting(back[0])}>Roll back to {back[0].version}</Button>}
          {back.length > 1 && (
            <Menu label="Roll back" items={back.map((b) => ({ label: `Roll back ${b.name} to ${b.version}`, run: () => setPutting(b) }))}>
              Roll back
              <Glyph name="chevron-down" />
            </Menu>
          )}
          <Button kind="primary" onClick={onClose}>
            Close
          </Button>
        </>
      }
    >
      <div className="cmp" ref={panel}>
        <div className="cmp-bar">
          {site.pages.length > 1 && (
            <Tabs label="Pages" idBase="cmp" value={String(page.id)} onChange={(t) => setId(Number(t))} tabs={site.pages.map((p) => ({ id: String(p.id), label: p.path === "/" ? "Home" : p.path }))} />
          )}
          {both && <Segmented label="View" options={VIEWS} value={view} onChange={setView} />}
          <p role="status">
            {page.looks && <Status tone={TONE[page.looks]}>{SAYS[page.looks]}</Status>}
            {both && page.looks && <span>{areasLine(page.areas.length)}</span>}
          </p>
        </div>
        <div {...(site.pages.length > 1 ? { role: "tabpanel", id: "cmp-panel", "aria-labelledby": `cmp-tab-${page.id}` } : {})}>
          {[page.note, GONE[page.gone]].filter(Boolean).map((t) => (
            <p key={t} className="callout">
              <Glyph name="info" />
              <span>{t}</span>
            </p>
          ))}
          {both && view === "slide" ? (
            <Slide key={page.id} page={page} />
          ) : (
            (page.before || page.after) && (
              <div className="shots" key={page.id}>
                {page.before && <Shot page={page} after={false} outline={view === "changes"} />}
                {page.after && <Shot page={page} after outline={view === "changes"} />}
              </div>
            )
          )}
        </div>
      </div>
      {putting && (
        <Sheet
          dialog
          title={`Roll back ${putting.name} to ${putting.version}?`}
          onClose={() => setPutting(null)}
          footer={
            <>
              <Button onClick={() => setPutting(null)}>Keep the new version</Button>
              <Button
                kind="danger"
                onClick={() => {
                  const a = putting.item.action;
                  const v = putting.version;
                  if (a.do !== "update_plugin" && a.do !== "update_theme") return;
                  onRun(
                    [{ site_id: site.site_id, action: a.do === "update_plugin" ? { do: "rollback_plugin", plugin: a.plugin, version: v } : { do: "rollback_theme", theme: a.theme, version: v } }],
                    `Roll back ${putting.name} on ${site.site_name}`,
                  );
                }}
              >
                Roll back to {putting.version}
              </Button>
            </>
          }
        >
          <p>This runs on {site.site_name} now. Settings saved since the update stay as they are.</p>
        </Sheet>
      )}
    </Sheet>
  );
}

/** Settings: whether pictures are taken, by which browser, and the room they use. */
export function PictureSettings({ on, busy, onChange }: { on: boolean; busy: boolean; onChange: (on: boolean) => void }) {
  const [has, setHas] = useState<Kept | null>(null);
  const [asking, setAsking] = useState(false);
  const [deleting, setDeleting] = useState(false);
  useEffect(() => void api.picturesBrowser().then(setHas, () => {}), []);
  const uses = !has ? "Looking for a browser" : has.browser ? `Uses ${`${has.browser.name} ${has.browser.version}`.trim()} on this computer.` : "Needs Chrome, Edge, Chromium or Brave on this computer. The other checks still run.";
  const remove = async () => {
    setDeleting(true);
    await api.deletePictures().then((k) => (setHas(k), toast("Deleted the pictures.")), fail);
    setDeleting(false);
    setAsking(false);
  };
  const size = has && has.bytes > 0 ? `${Math.max(0.1, has.bytes / 1048576).toFixed(1)} MB` : "";
  return (
    <>
      <p className="hint">Each update can take pictures of the site&rsquo;s pages before and after, so you see at once when a menu or the styles are gone. They stay on this computer.</p>
      <div className="dsrc">
        <input type="checkbox" role="switch" id="set-shots" aria-describedby="set-shots-d" checked={on} disabled={busy} onChange={(e) => onChange(e.target.checked)} />
        <div>
          <label htmlFor="set-shots">Take pictures before and after</label>
          <span id="set-shots-d">{uses}</span>
        </div>
      </div>
      <div className="row acts-row">
        <Button small disabled={!size || deleting} onClick={() => setAsking(true)}>
          Delete the pictures
          <Glyph name="trash" />
        </Button>
        <span className="hint" role="status">
          {has && (size ? `They use ${size}. Each is kept for 30 days, 500 MB at most.` : "There are no pictures now.")}
        </span>
      </div>
      {asking && (
        <Sheet
          dialog
          title="Delete the pictures?"
          onClose={() => setAsking(false)}
          footer={
            <>
              <Button onClick={() => setAsking(false)}>Keep them</Button>
              <Button kind="danger" disabled={deleting} onClick={remove}>
                Delete the pictures
              </Button>
            </>
          }
        >
          <p>The pictures of every job go. What each comparison said stays.</p>
        </Sheet>
      )}
    </>
  );
}
