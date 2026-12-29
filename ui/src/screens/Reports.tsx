// SPDX-License-Identifier: GPL-3.0-or-later
// Client reports: whose report to make, the reports made before, and the report being made
// (screens/ReportEditor.tsx).
import "../styles/screens/reports.css";
import { useEffect, useState } from "react";
import { api, useRuns, useSchedules, type Client, type PastReport, type ReportAsk, type ReportRun, type Site } from "../api";
import { DateInput, Tabs } from "../components/controls";
import { AddSiteButton, Button, Status } from "../components/ui";
import { SiteTile } from "../components/SiteTile";
import { Empty, Skeleton, toast } from "../components/feedback";
import { Page } from "../components/page";
import { Sheet } from "../components/Sheet";
import { day, dayTime, month as monthName } from "../format";
import { needsYou } from "../reportruns";
import { ReportEditor } from "./ReportEditor";
import { ReviewSheet, ScheduleSheet, ToReview } from "./ReportRuns";

/** What the page head says while a report is open (App.tsx). */
export type ReportHead = { title: string; about: string; back: () => void };

const ym = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`;
/** Last month, "2026-09", from a date in this one. */
export const lastMonth = (now = new Date()) => ym(new Date(now.getFullYear(), now.getMonth() - 1, 1));
const plural = (n: number, one: string) => `${n} ${n === 1 ? one : `${one}s`}`;
const fail = (e: unknown) => toast(String(e), { tone: "danger" });

type Making = { ask: ReportAsk; again: number | null; name: string; from: string; run?: ReportRun };

export function Reports({ sites, onHead, onAdd, onClients, onSecurity, onSettings }: { sites: Site[]; onHead: (h: ReportHead | null) => void; onAdd: () => void; onClients: () => void; onSecurity: () => void; onSettings: () => void }) {
  const [clients, setClients] = useState<Client[] | null>(null);
  const [past, setPast] = useState<PastReport[]>([]);
  const runs = useRuns();
  const schedules = useSchedules();
  const waits = (runs.data ?? []).filter(needsYou).length;
  // Opens where something waits; from then on the person chooses.
  const [picked, setTab] = useState<"review" | "make" | "past" | null>(null);
  const [first, setFirst] = useState<"review" | "make" | null>(null);
  if (!first && (runs.data || runs.error)) setFirst(waits ? "review" : "make");
  const tab = picked ?? first ?? "make";
  const [looking, setLooking] = useState<ReportRun | null>(null);
  const [planning, setPlanning] = useState<{ client: number | null } | null>(null);
  const [month, setMonth] = useState(lastMonth());
  const [picking, setPicking] = useState(false);
  const [making, setMaking] = useState<Making | null>(null);
  const reload = () => api.pastReports().then(setPast, fail);
  useEffect(() => {
    api.clients().then(setClients, (e) => (setClients([]), fail(e)));
    reload();
  }, []);

  const ofMonth = (m: string) => monthName(`${m}-01`);
  const start = (ask: Partial<ReportAsk>, name: string, from: string, again: number | null = null) =>
    setMaking({ ask: { client_id: null, site_ids: [], month, zone: Intl.DateTimeFormat().resolvedOptions().timeZone ?? "", ...ask }, name, from, again });
  if (making)
    return (
      <ReportEditor
        {...making}
        sites={sites}
        onHead={onHead}
        onSaved={reload}
        onSecurity={onSecurity}
        run={
          making.run && {
            id: making.run.id,
            // Changed, so it is another file: it is shown before it can be sent.
            onUsed: () => {
              setMaking(null);
              setLooking(making.run!);
            },
          }
        }
        onBack={() => {
          setMaking(null);
          // Back to the button that opened it.
          requestAnimationFrame(() => document.getElementById(making.from)?.focus());
        }}
      />
    );

  if (sites.length === 0)
    return (
      <Page>
        <section className="card">
          <Empty picture="sites" title="No sites yet" action={<AddSiteButton onClick={onAdd} />}>
            <p>Add a site first. Its report can be made from the next day on.</p>
          </Empty>
        </section>
      </Page>
    );
  if (!clients) return <Skeleton label="Loading your clients…" />;

  const picker = picking && (
    <PickSites
      sites={sites}
      onClose={() => setPicking(false)}
      onPick={(ids) => {
        setPicking(false);
        start({ site_ids: ids }, ids.length === 1 ? (sites.find((s) => s.id === ids[0])?.name ?? "") : "Website report", "rp-pick");
      }}
    />
  );
  const open = (p: PastReport) => api.openFile(p.pdf).catch(fail);
  const tabs = (
    <Tabs
      label="Reports"
      idBase="rp"
      value={tab}
      onChange={setTab}
      tabs={[
        { id: "review", label: "To review", count: waits || undefined },
        { id: "make", label: "Make reports" },
        { id: "past", label: "Past reports" },
      ]}
    />
  );
  const change = (r: ReportRun) => {
    setLooking(null);
    setMaking({ ask: { client_id: r.client_id, site_ids: [], month: r.month, zone: Intl.DateTimeFormat().resolvedOptions().timeZone ?? "" }, name: r.client, from: "rp-tab-review", again: null, run: r });
  };
  if (tab === "review" && clients.length > 0)
    return (
      <Page>
        {tabs}
        <div className="stack" role="tabpanel" id="rp-panel" aria-labelledby="rp-tab-review">
          <ToReview runs={runs} schedules={schedules} onLook={setLooking} onChange={change} onSchedule={(client) => setPlanning({ client })} />
        </div>
        {looking && <ReviewSheet run={looking} onClose={() => setLooking(null)} onChange={change} onSettings={onSettings} />}
        {planning && schedules.data && <ScheduleSheet schedules={schedules.data} client={planning.client} onClose={() => setPlanning(null)} onSettings={onSettings} />}
      </Page>
    );
  if (tab === "past")
    return (
      <Page>
        {tabs}
        <div className="stack" role="tabpanel" id="rp-panel" aria-labelledby="rp-tab-past">
          {past.length === 0 ? (
            <section className="card">
              <Empty
                title="No past reports"
                action={
                  <Button arrow onClick={() => setTab("make")}>
                    Make a report
                  </Button>
                }
              >
                <p>Each report you save is listed here, so you can open it or make it again.</p>
              </Empty>
            </section>
          ) : (
            <>
              <section className="card tablewrap">
                <table className="t rp-list rp-past" aria-label="Past reports" aria-describedby="rp-past-note">
                  <colgroup>
                    <col className="c-fill" />
                    <col className="c-text" />
                    <col className="c-num" />
                    <col className="c-wide" />
                    <col className="c-act-lg" />
                  </colgroup>
                  <thead>
                    <tr>
                      <th>Client</th>
                      <th>Month</th>
                      <th className="r">Sites</th>
                      <th>Saved</th>
                      <th>
                        <span className="sr-only">Actions</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {past.map((p) => {
                      const name = p.client || "Picked sites";
                      return (
                        <tr key={p.id}>
                          <td>
                            <b className="name cut" data-tip={name}>
                              {name}
                            </b>
                          </td>
                          <td>{ofMonth(p.month)}</td>
                          <td className="r">{p.sites}</td>
                          <td>
                            {p.here ? dayTime(p.made_at) : <Status tone="warning">File moved or deleted</Status>}
                            {p.sent_at && (
                              <small className="rp-sent" data-tip={p.sent_to || undefined}>
                                Sent {day(p.sent_at)}
                              </small>
                            )}
                          </td>
                          <td className="act">
                            <div className="rowacts">
                              {p.here && (
                                <Button small className="ghost" aria-label={`Open: ${name}, ${ofMonth(p.month)}`} onClick={() => open(p)}>
                                  Open
                                </Button>
                              )}
                              <Button small id={`rp-again-${p.id}`} aria-label={`Make again: ${name}, ${ofMonth(p.month)}`} onClick={() => start({ client_id: p.client_id, month: p.month }, p.client || "Website report", `rp-again-${p.id}`, p.id)}>
                                Make again
                              </Button>
                            </div>
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </section>
              <p className="rp-kept" id="rp-past-note">
                Make again reads the month from your sites once more and keeps the sections and words you chose. The old file stays where it is.
              </p>
            </>
          )}
        </div>
      </Page>
    );

  if (clients.length === 0)
    return (
      <Page>
        {past.length > 0 && tabs}
        <section className="rp-first">
          <div>
            <h2>Send clients a report they will read</h2>
            <p>One short document a month: whether the site stayed up, what you updated, what you fixed and what you suggest next. The numbers come from your sites. The words are yours.</p>
            <p>Reports are made for a client, so add one and choose their sites.</p>
            <div className="row">
              <Button kind="primary" disc="plus" onClick={onClients}>
                Add a client
              </Button>
              <Button id="rp-pick" onClick={() => setPicking(true)}>
                Pick sites instead
              </Button>
            </div>
          </div>
          <Example />
        </section>
        {picker}
      </Page>
    );


  const word = ofMonth(month).split(" ")[0];
  return (
    <Page>
      {tabs}
      <section className="card tablewrap" role="tabpanel" id="rp-panel" aria-labelledby="rp-tab-make">
        <div className="card-head">
          <h2 id="rp-clients">Clients</h2>
          <div className="rp-month">
            <DateInput type="month" aria-label="Month" value={month} max={ym(new Date())} note={`${monthName(new Date()).split(" ")[0]} runs to today`} onChange={(e) => setMonth(e.target.value)} />
          </div>
        </div>
        <table className="t rp-list" aria-labelledby="rp-clients">
          <colgroup>
            <col className="c-fill" />
            <col className="c-text" />
            <col className="c-act-lg" />
          </colgroup>
          <thead>
            <tr>
              <th>Client</th>
              <th>{word} report</th>
              <th>
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {clients.map((c) => {
              const own = sites.filter((s) => s.client_id === c.id);
              const made = past.find((p) => p.client_id === c.id && p.month === month);
              const names = own.map((s) => s.name).join(", ");
              const make = () => start({ client_id: c.id }, c.name, `rp-make-${c.id}`);
              return (
                <tr key={c.id}>
                  <td>
                    <div className="rp-who">
                      <SiteTile site={{ id: c.id - 1, name: c.name }} />
                      <span>
                        <b data-tip={c.name}>{c.name}</b>
                        <small data-tip={own.length > 1 ? names : undefined}>{own.length === 0 ? "Choose their sites on Clients" : own.length === 1 ? "1 site" : `${own.length} sites: ${names}`}</small>
                      </span>
                    </div>
                  </td>
                  <td>
                    {made ? (
                      <Status pill tone={made.here ? "ok" : "warning"}>
                        {made.here ? `Saved ${day(made.made_at)}` : "File moved or deleted"}
                      </Status>
                    ) : own.length === 0 ? (
                      <Status pill tone="info">
                        No sites yet
                      </Status>
                    ) : (
                      <Status pill tone="unknown">
                        Not made yet
                      </Status>
                    )}
                  </td>
                  <td className="act">
                    <div className="rowacts">
                      {made?.here && (
                        <Button small className="ghost" aria-label={`Open the PDF: ${c.name}`} onClick={() => open(made)}>
                          Open the PDF
                        </Button>
                      )}
                      {own.length === 0 ? (
                        <Button small arrow aria-label={`Open Clients to choose sites for ${c.name}`} onClick={onClients}>
                          Open Clients
                        </Button>
                      ) : (
                        <Button small arrow={!made} id={`rp-make-${c.id}`} aria-label={`${made ? "Make again" : "Make the report"}: ${c.name}`} onClick={make}>
                          {made ? "Make again" : "Make the report"}
                        </Button>
                      )}
                    </div>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
        <div className="card-foot">
          <span className="rp-kept">Want a report on sites from different clients, or on none?</span>
          <button type="button" className="link" id="rp-pick" onClick={() => setPicking(true)}>
            Pick sites
          </button>
        </div>
      </section>
      {picker}
    </Page>
  );
}

function PickSites({ sites, onClose, onPick }: { sites: Site[]; onClose: () => void; onPick: (ids: number[]) => void }) {
  const [picked, setPicked] = useState<number[]>([]);
  return (
    <Sheet
      dialog
      title="Pick sites"
      intro="For a report that isn't one client's sites."
      onClose={onClose}
      footer={
        <>
          <span className="sum" role="status">
            {picked.length ? plural(picked.length, "site") : "No sites picked"}
          </span>
          <Button onClick={onClose}>Cancel</Button>
          <Button kind="primary" arrow disabled={!picked.length} onClick={() => onPick(picked)}>
            Make the report
          </Button>
        </>
      }
    >
      <fieldset className="field rp-pick">
        <legend className="sr-only">Sites</legend>
        <ul className="plain">
          {sites.map((s) => (
            <li key={s.id}>
              <label className="row check">
                <input type="checkbox" checked={picked.includes(s.id)} onChange={(e) => setPicked(e.target.checked ? [...picked, s.id] : picked.filter((id) => id !== s.id))} />
                <SiteTile site={s} size="sm" />
                <span className="grow">{s.name}</span>
                <small className="dim">{s.client || "No client"}</small>
              </label>
            </li>
          ))}
        </ul>
      </fieldset>
    </Sheet>
  );
}

/** The first page of a made-up report, drawn by the same code as a real one. */
function Example() {
  const [page, setPage] = useState<string | null>(null);
  useEffect(() => {
    api.reportExample().then(setPage, () => {});
  }, []);
  return (
    <div className="ex">
      <span className="tag">Example</span>
      {page && <img className="paper" src={picture(page)} alt="The first page of an example report: a summary in a few sentences, then the month in figures." />}
    </div>
  );
}

/** An SVG for an <img>: nothing in it runs or loads anything there. */
export const picture = (svg: string) => `data:image/svg+xml,${encodeURIComponent(svg)}`;
