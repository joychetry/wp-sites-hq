// SPDX-License-Identifier: GPL-3.0-or-later
// Reports made each month: the ones to look at, the look before one is sent, and when they are made.
import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { api, useChannels, type Channel, type ReportMail, type ReportRun, type ReportSchedule, type RunLook } from "../api";
import { Menu, Select, TagInput, type MenuItem } from "../components/controls";
import { Empty, Skeleton, toast } from "../components/feedback";
import { Sheet } from "../components/Sheet";
import { SiteTile } from "../components/SiteTile";
import { Button, Glyph, Status } from "../components/ui";
import { day, dayTime, startsAt } from "../format";
import { againAt, filled, hourOf, isAddress, monthOf, monthWord, MOST, needsYou, ordinal, runWords, scheduleWords, unknownWord } from "../reportruns";
import { Preview } from "./ReportEditor";
import { lastMonth, picture } from "./Reports";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });
const about = (r: ReportRun) => `${r.client}, ${monthOf(r.month)}`;
const files = (path: string) => path.split(/[\\/]/).pop();

/** Make a month's report, or make it once more. */
const make = (client: number, name: string, month: string) => api.makeRun(client, month).then(() => toast(`Making ${monthWord(month)} for ${name}.`), fail);

type Live<T> = { data: T | null; error: string | null; reload: () => void };

/** The "To review" tab. */
export function ToReview({ runs, schedules, onLook, onChange, onSchedule }: { runs: Live<ReportRun[]>; schedules: Live<ReportSchedule[]>; onLook: (r: ReportRun) => void; onChange: (r: ReportRun) => void; onSchedule: (client: number | null) => void }) {
  const body = useRef<HTMLTableSectionElement>(null);
  // When the row you are on leaves, focus goes to the one that takes its place.
  const at = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (at.current === null || document.activeElement !== document.body) return;
    const rows = body.current?.children ?? [];
    rows[Math.min(at.current, rows.length - 1)]?.querySelector<HTMLElement>("button")?.focus();
  }, [runs.data]);
  const error = runs.error ?? schedules.error;
  if (!runs.data || !schedules.data) {
    if (error)
      return (
        <section className="card">
          <Empty
            alert
            title="The reports didn't load"
            action={
              <Button
                onClick={() => {
                  runs.reload();
                  schedules.reload();
                }}
              >
                Try again
                <Glyph name="refresh" />
              </Button>
            }
          >
            <p>{error}</p>
          </Empty>
        </section>
      );
    return <Skeleton label="Loading the reports" rows={4} />;
  }
  const saved = schedules.data.filter((s) => s.saved);
  // What a person has to do comes first.
  const list = [...runs.data.filter(needsYou), ...runs.data.filter((r) => !needsYou(r))];
  if (!saved.length && !list.length)
    return (
      <section className="card">
        <Empty
          title="Reports can be made for you each month."
          action={
            <Button kind="primary" arrow onClick={() => onSchedule(null)}>
              Set one up
            </Button>
          }
        >
          <p>Pick a client and a day. The report about the month before is made then, and waits here until you have looked at it.</p>
        </Empty>
      </section>
    );
  return (
    <>
      <section className="card tablewrap" aria-labelledby="rr-t">
        <div className="card-head">
          <h2 id="rr-t">To review</h2>
        </div>
        {list.length === 0 ? (
          <p className="quiet">No report waits for you.</p>
        ) : (
          <table className="t rp-list rr-list" aria-labelledby="rr-t" aria-describedby="rr-note">
            <colgroup>
              <col className="c-wide" />
              <col className="c-fill" />
              <col className="c-act-lg" />
            </colgroup>
            <thead>
              <tr>
                <th>Client</th>
                <th>Report</th>
                <th>
                  <span className="sr-only">Actions</span>
                </th>
              </tr>
            </thead>
            <tbody ref={body} onFocus={(e) => (at.current = [...body.current!.children].findIndex((tr) => tr.contains(e.target)))} onBlur={(e) => e.relatedTarget && !body.current?.contains(e.relatedTarget) && (at.current = null)}>
              {list.map((r) => (
                <Row key={r.id} r={r} onLook={onLook} onChange={onChange} />
              ))}
            </tbody>
          </table>
        )}
        <div className="card-foot">
          <span className="rp-kept" id="rr-note">
            You see the file before it goes. It is sent from your own email account.
          </span>
        </div>
      </section>
      <section className="card tablewrap" aria-labelledby="rs-t">
        <div className="card-head">
          <h2 id="rs-t">Made each month</h2>
          <Button small onClick={() => onSchedule(null)}>
            Set up another
            <Glyph name="plus" />
          </Button>
        </div>
        <table className="t rp-list rr-list" aria-labelledby="rs-t">
          <colgroup>
            <col className="c-wide" />
            <col className="c-fill" />
            <col className="c-act-lg" />
          </colgroup>
          <thead>
            <tr>
              <th>Client</th>
              <th>When</th>
              <th>
                <span className="sr-only">Actions</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {saved.map((s) => (
              <Plan key={s.client_id} s={s} busy={runs.data!.some((r) => r.client_id === s.client_id && r.month === lastMonth())} onEdit={() => onSchedule(s.client_id)} />
            ))}
          </tbody>
        </table>
      </section>
    </>
  );
}

const Who = ({ id, name, small }: { id: number; name: string; small: string }) => (
  <div className="rp-who">
    <SiteTile site={{ id: id - 1, name }} />
    <span>
      <b data-tip={name}>{name}</b>
      <small>{small}</small>
    </span>
  </div>
);

function Row({ r, onLook, onChange }: { r: ReportRun; onLook: (r: ReportRun) => void; onChange: (r: ReportRun) => void }) {
  const [busy, setBusy] = useState(false);
  const run = (what: Promise<unknown>) => {
    setBusy(true);
    return what.catch(fail).finally(() => setBusy(false));
  };
  const again = () => run(api.makeRunAgain(r.id).then(() => toast(`Making ${monthWord(r.month)} for ${r.client} again.`)));
  const dismiss = () => run(api.dismissRun(r.id, false).then(() => toast(`${about(r)}: it isn't sent.`, { undo: () => api.dismissRun(r.id, true).catch(fail) })));
  const save = () => run(api.saveRun(r.id).then((p) => toast(`Saved ${files(p)} in Downloads.`, { action: { label: "Show in folder", run: () => api.showFile(p).catch(fail) } })));
  const made = r.report_id !== null;
  const busyNow = r.state === "making" || r.state === "sending";
  const items: MenuItem[] = [
    ...(made ? [{ label: "Change the report", run: () => onChange(r) }] : []),
    ...(made ? [{ label: "Make again", run: again }] : []),
    ...(made ? [{ label: "Save the PDF", run: save }] : []),
    { label: "Don't send", run: dismiss },
  ];
  const words = runWords(r);
  // The reason by itself: the status before it says the rest.
  const more = [
    ...r.holes.slice(r.state === "ready" && !r.goes ? 1 : 0),
    ...(r.message && !words.includes(r.message) ? [r.message] : []),
    againAt(r),
    r.sent_at ? `Sent before, on ${day(r.sent_at)}${r.sent_to ? ` to ${r.sent_to}` : ""}.` : r.maybe_at && r.state !== "unsure" ? `May have been sent on ${dayTime(r.maybe_at)}.` : "",
  ].filter(Boolean);
  const tone = r.state === "failed" ? "danger" : r.state === "unsure" || (r.holes.length && !r.goes) ? "warning" : r.state === "ready" && !r.goes ? "ok" : "unknown";
  return (
    <tr>
      <td>
        <Who id={r.client_id} name={r.client} small={monthOf(r.month)} />
      </td>
      <td>
        <div className="rr-what">
          <Status tone={tone}>{words}</Status>
          {more.map((m) => (
            <small key={m}>{m}</small>
          ))}
        </div>
      </td>
      <td className="act">
        <div className="rowacts">
          {r.state === "unsure" ? (
            <>
              <Button small className="ghost" disabled={busy} aria-label={`Mark as sent: ${about(r)}`} onClick={() => run(api.markRunSent(r.id).then(() => toast("Marked as sent.")))}>
                Mark as sent
              </Button>
              <Button small arrow aria-label={`Send again: ${about(r)}`} onClick={() => onLook(r)}>
                Send again
              </Button>
            </>
          ) : made && !busyNow ? (
            <Button small kind={r.goes ? undefined : "primary"} arrow aria-label={`Review and send: ${about(r)}`} onClick={() => onLook(r)}>
              Review and send
            </Button>
          ) : (
            r.state === "failed" && (
              <Button small disabled={busy} aria-label={`Make again: ${about(r)}`} onClick={again}>
                Make again
              </Button>
            )
          )}
          {r.state !== "sending" && <Menu small className="icon-btn" label={`More for: ${about(r)}`} items={items} />}
        </div>
      </td>
    </tr>
  );
}

function Plan({ s, busy, onEdit }: { s: ReportSchedule; busy: boolean; onEdit: () => void }) {
  const last = lastMonth();
  const missed = s.missed[0];
  return (
    <tr>
      <td>
        <Who id={s.client_id} name={s.client} small={s.sites === 1 ? "1 site" : s.sites ? `${s.sites} sites` : "No sites yet"} />
      </td>
      <td>
        <div className="rr-what">
          <span>
            {s.on ? `E${scheduleWords(s).slice(1)}` : "Off"}
          </span>
          {s.next && (
            <small>
              {monthWord(s.next.month)} is made {startsAt(s.next.at)}{s.send ? " and sent by itself." : ", and waits for you."}
            </small>
          )}
          {missed && (
            <Status tone="warning">
              {monthWord(missed)} was missed.{s.missed.length > 1 ? ` So were ${s.missed.length - 1} before it.` : ""}
            </Status>
          )}
        </div>
      </td>
      <td className="act">
        <div className="rowacts">
          {missed && (
            <Button small aria-label={`Make it now: ${s.client}, ${monthOf(missed)}`} onClick={() => make(s.client_id, s.client, missed)}>
              Make it now
            </Button>
          )}
          <Button small className="ghost" aria-label={`Schedule: ${s.client}`} onClick={onEdit}>
            Schedule
          </Button>
          <Menu small className="icon-btn" label={`More for: ${s.client}`} items={[{ label: s.last_month ? `Make ${monthWord(last)} now` : `Make ${monthWord(last)} again`, disabled: busy || !s.sites, run: () => make(s.client_id, s.client, last) }]} />
        </div>
      </td>
    </tr>
  );
}

const sendTo = (to: string[]) => (to.length > 1 ? `${to[0]} and ${to.length - 1} more` : to[0]);

function MailFields({ mail, from, onChange, once }: { mail: ReportMail; from: string | null; onChange: (m: ReportMail) => void; /** The words of one email: nothing in braces is filled in any more. */ once?: boolean }) {
  const id = useId();
  const bad = mail.to.find((a) => !isAddress(a));
  const wrong = (t: string) => (once ? null : unknownWord(t));
  const word = (w: string) => `${w} means nothing here. Use {client}, {month} or {business}.`;
  const [subject, message] = [wrong(mail.subject), wrong(mail.message)];
  return (
    <>
      <div className="field">
        <span id={`${id}-to`}>To</span>
        <TagInput label="To" noun="address" placeholder={mail.to.length ? "Add another" : "anna@example.com"} describedBy={`${id}-toe`} value={mail.to} onChange={(to) => onChange({ ...mail, to })} />
        <span className="err" id={`${id}-toe`} role="status">
          {bad ? `${bad} isn't an email address.` : mail.to.length > MOST ? `${MOST} addresses at most.` : ""}
        </span>
      </div>
      <label className="row check">
        <input type="checkbox" checked={mail.copy} onChange={(e) => onChange({ ...mail, copy: e.target.checked })} />
        <span>A copy to me{from ? ` at ${from}` : ""}. The client doesn&rsquo;t see that.</span>
      </label>
      <label className="field">
        <span>Subject</span>
        <input className="input" aria-label="Subject" maxLength={200} value={mail.subject} aria-invalid={!!subject || undefined} aria-describedby={`${id}-se`} onChange={(e) => onChange({ ...mail, subject: e.target.value })} />
        <span className="err" id={`${id}-se`} role="status">
          {subject ? word(subject) : ""}
        </span>
      </label>
      <label className="field">
        <span>Message</span>
        <textarea className="input" aria-label="Message" rows={7} maxLength={5000} value={mail.message} aria-invalid={!!message || undefined} aria-describedby={`${id}-me`} onChange={(e) => onChange({ ...mail, message: e.target.value })} />
        <span className="err" id={`${id}-me`} role="status">
          {message ? word(message) : ""}
        </span>
      </label>
    </>
  );
}
const mailOk = (m: ReportMail) => m.to.length <= MOST && m.to.every(isAddress) && !!m.subject.trim();

/** The very pages that will be sent, beside the email they go with. */
export function ReviewSheet({ run, onClose, onChange, onSettings }: { run: ReportRun; onClose: () => void; onChange: (r: ReportRun) => void; onSettings: () => void }) {
  const [look, setLook] = useState<RunLook | null>(null);
  const [mail, setMail] = useState<ReportMail | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const load = () => {
    setError(null);
    api.lookAtRun(run.id).then(
      (l) => {
        setLook({ ...l, pages: l.pages.map(picture) });
        setMail(l.mail);
      },
      (e) => setError(String(e)),
    );
  };
  useEffect(load, [run.id]);
  const r = look?.run ?? run;
  const before = r.sent_at ? `You sent this month's report on ${dayTime(r.sent_at)}${r.sent_to ? ` to ${r.sent_to}` : ""}. Sending it again gives them a second one.` : r.maybe_at ? `This month's report may have been sent on ${dayTime(r.maybe_at)}. Look in your Sent folder or ask the client first.` : null;
  const again = () => {
    setBusy(true);
    api.makeRunAgain(run.id).then(() => {
      toast(`Making ${monthWord(run.month)} for ${run.client} again.`);
      onClose();
    }, (e) => (fail(e), setBusy(false)));
  };
  const send = () => {
    if (!look || !mail) return;
    setBusy(true);
    api
      .sendRun(run.id, { mail, sha: look.sha, again: !!before })
      .then(
        (now) => {
          if (now.state === "sent") toast(`Sent to ${run.client}.${now.message ? ` ${now.message}` : ""}`, now.message ? { tone: "warning", stay: true } : {});
          else toast(`${about(run)}: ${now.message}`, { tone: now.state === "ready" ? "info" : "danger" });
          onClose();
        },
        (e) => (fail(e), load()),
      )
      .finally(() => setBusy(false));
  };
  const word = before ? "Send again to" : "Send to";
  return (
    <Sheet
      asks
      title={`${run.client}, ${monthOf(run.month)}`}
      intro="These are the pages of the file that is sent."
      onClose={onClose}
      footer={
        <>
          {look && !error && (
            <Button className="push" disabled={busy} onClick={() => onChange(r)}>
              Change the report
              <Glyph name="edit" />
            </Button>
          )}
          <Button className="ghost" onClick={onClose}>
            Close without sending
          </Button>
          {look && mail && !error && (
            <Button kind="primary" disc="send" className="rr-send" disabled={!mail.to.length || !mailOk(mail) || !!look.stops || busy} data-tip={mail.to.length > 1 ? mail.to.join(", ") : undefined} onClick={send}>
              {busy ? "Sending" : mail.to.length ? `${word} ${sendTo(mail.to)}` : "Say who gets it"}
            </Button>
          )}
        </>
      }
    >
      {error ? (
        <Empty
          alert
          title="This report can't be shown"
          action={
            <Button disabled={busy} onClick={again}>
              Make it again
              <Glyph name="refresh" />
            </Button>
          }
        >
          <p>{error}</p>
        </Empty>
      ) : !look || !mail ? (
        <Skeleton label="Opening the report" rows={8} />
      ) : (
        <div className="rr-review">
          <Preview month={monthOf(run.month)} letter={isLetter(look.pages[0])} pages={look.pages} drawn={look} />
          <div className="rr-mail">
            {before && (
              <p className="callout warning">
                <Glyph name="alert" />
                <span>{before}</span>
              </p>
            )}
            {look.stops && (
              <div className="callout warning">
                <Glyph name="alert" />
                <div>
                  {look.stops}{" "}
                  {/[Ee]mail/.test(look.stops) ? (
                    <button type="button" className="link" onClick={onSettings}>
                      Open Settings
                    </button>
                  ) : (
                    <button type="button" className="link" disabled={busy} onClick={again}>
                      Make it again
                    </button>
                  )}
                </div>
              </div>
            )}
            {r.holes.length > 0 && (
              <div className="callout warning">
                <Glyph name="alert" />
                <div>
                  <b>Something is missing</b>
                  <ul>
                    {r.holes.map((h) => (
                      <li key={h}>{h}</li>
                    ))}
                  </ul>
                </div>
              </div>
            )}
            <MailFields once mail={mail} from={look.from} onChange={setMail} />
            <p className="rp-kept">What you change here is for this time. The schedule keeps its own words.</p>
          </div>
        </div>
      )}
    </Sheet>
  );
}
/** US Letter is wider for its height than A4. */
const isLetter = (page: string | undefined) => {
  const [, w, h] = /viewBox="0 0 ([\d.]+) ([\d.]+)"/.exec(decodeURIComponent(page ?? "")) ?? [];
  return Number(w) / Number(h) > 0.74;
};

/** When a client's report is made, and to whom it goes. `client`: null lets a person pick one. */
export function ScheduleSheet({ schedules, client, onClose, onSettings }: { schedules: ReportSchedule[]; client: number | null; onClose: () => void; onSettings: () => void }) {
  const channels = useChannels();
  const [id, setId] = useState(client);
  const s = schedules.find((x) => x.client_id === id);
  return !s ? (
    <Sheet title="A report every month" onClose={onClose} footer={<Button onClick={onClose}>Close</Button>}>
      <label className="field">
        <span>Client</span>
        <Select className="input" aria-label="Client" value="" onChange={(e) => setId(Number(e.target.value))}>
          <option value="" disabled>
            Pick a client
          </option>
          {schedules
            .filter((x) => !x.saved)
            .map((x) => (
              <option key={x.client_id} value={x.client_id}>
                {x.client}
              </option>
            ))}
        </Select>
        {!schedules.some((x) => !x.saved) && <small>Every client has a schedule already.</small>}
      </label>
    </Sheet>
  ) : (
    <ScheduleForm key={s.client_id} s={s} channels={channels.data} failed={channels.error} onRetry={channels.reload} onClose={onClose} onSettings={onSettings} />
  );
}

function ScheduleForm({ s, channels, failed, onRetry, onClose, onSettings }: { s: ReportSchedule; channels: Channel[] | null; failed: string | null; onRetry: () => void; onClose: () => void; onSettings: () => void }) {
  // A new one starts switched on: that is why it was opened.
  const [on, setOn] = useState(s.on || !s.saved);
  const [when, setWhen] = useState({ day: s.day, hour: s.hour });
  const [mail, setMail] = useState(s.mail);
  const [send, setSend] = useState(s.send);
  const [picked, setPicked] = useState<number | null>(s.channel_id);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const accounts = (channels ?? []).filter((c) => c.kind === "email");
  // With one account there is nothing to choose.
  const channel = picked ?? (accounts.length === 1 ? accounts[0].id : null);
  const from = accounts.find((c) => c.id === channel);
  // A review is good for the same people from the same account; the core checks this too.
  const people = (m: ReportMail) => JSON.stringify([m.to.map((a) => a.toLowerCase()).sort(), m.copy]);
  const alone = s.reviewed && channel === s.channel_id && people(mail) === people(s.mail);
  const example = s.next?.month ?? s.last_month;
  const save = async () => {
    setBusy(true);
    setError(null);
    try {
      const now = await api.saveSchedule({ client_id: s.client_id, on, ...when, send: send && alone, channel_id: channel, mail });
      onClose();
      const last = now.last_month;
      toast(
        now.next ? `Saved. ${monthWord(now.next.month)} is made ${startsAt(now.next.at)}.` : "Saved. No report is made by itself.",
        now.next && last && now.sites ? { stay: true, action: { label: `Make ${monthWord(last)} now`, run: () => make(s.client_id, s.client, last) } } : {},
      );
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  const ok = mailOk(mail) && !unknownWord(mail.subject) && !unknownWord(mail.message);
  return (
    <Sheet
      asks
      title={`Report for ${s.client}`}
      intro={scheduleWords(s) && `Now: ${scheduleWords(s)}.`}
      onClose={onClose}
      footer={
        <>
          <Button className="ghost" onClick={onClose}>
            Close without saving
          </Button>
          <Button kind="primary" arrow disabled={busy || !ok} onClick={save}>
            {busy ? "Saving" : "Save the schedule"}
          </Button>
        </>
      }
    >
      <div className="rr-form">
        {error && (
          <p className="alert danger" role="alert">
            {error}
          </p>
        )}
        <label className="row check rr-on">
          <input type="checkbox" role="switch" checked={on} onChange={(e) => setOn(e.target.checked)} />
          <b>Make this report every month</b>
        </label>
        {s.sites === 0 && <p className="rp-kept">This client has no sites yet, so nothing is made until they have one.</p>}
        <div className="g2 pair">
          <label className="field">
            <span>Day</span>
            <Select className="input" aria-label="Day" value={String(when.day)} onChange={(e) => setWhen({ day: Number(e.target.value), hour: e.target.value === "1" ? Math.max(6, when.hour) : when.hour })}>
              {Array.from({ length: 28 }, (_, i) => (
                <option key={i} value={i + 1}>
                  {ordinal(i + 1)}
                </option>
              ))}
            </Select>
          </label>
          <label className="field">
            <span>Time</span>
            <Select className="input" aria-label="Time" value={String(when.hour)} onChange={(e) => setWhen({ ...when, hour: Number(e.target.value) })}>
              {Array.from({ length: 24 }, (_, h) => h)
                .filter((h) => when.day > 1 || h >= 6)
                .map((h) => (
                  <option key={h} value={h}>
                    {hourOf(h)}
                  </option>
                ))}
            </Select>
          </label>
        </div>
        <p className="callout">
          <Glyph name="info" />
          <span>WP Sites HQ must be running on that day. If it isn&rsquo;t, the report is made the next time it runs. It is about the month before.</span>
        </p>
        <fieldset className="radios">
          <legend>When it is made</legend>
          <label>
            <input type="radio" name="rr-send" checked={!(send && alone)} onChange={() => setSend(false)} />
            <span>
              Leave it for me to review <span className="tag">Recommended</span>
              <small>It waits under Reports until you have looked at it and pressed Send.</small>
            </span>
          </label>
          <label className={alone ? undefined : "rr-dim"}>
            <input type="radio" name="rr-send" disabled={!alone} checked={send && alone} onChange={() => setSend(true)} aria-describedby="rr-alone" />
            <span>
              Send it by itself
              <small id="rr-alone">
                {alone
                  ? "Only when nothing is missing in it. Otherwise it waits for you."
                  : s.reviewed
                    ? "Available after you have reviewed and sent one report to these people from this account."
                    : "Available after you have reviewed and sent one report to this client."}
              </small>
            </span>
          </label>
        </fieldset>
        {!channels ? (
          failed ? (
            <p className="callout warning with-act">
              <Glyph name="alert" />
              <span>Your email accounts didn&rsquo;t load. {failed}</span>
              <Button small onClick={onRetry}>
                Try again
              </Button>
            </p>
          ) : (
            <Skeleton label="Loading your email accounts" rows={1} />
          )
        ) : accounts.length === 0 ? (
          <p className="callout warning with-act">
            <Glyph name="mail" />
            <span>Add your email in Settings first.</span>
            <Button small arrow onClick={onSettings}>
              Open Settings
            </Button>
          </p>
        ) : (
          <label className="field">
            <span>Send from</span>
            <Select className="input" aria-label="Send from" value={from ? String(channel) : ""} onChange={(e) => setPicked(Number(e.target.value))}>
              <option value="" disabled>
                Pick an email account
              </option>
              {accounts.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.settings.from}
                  {c.on ? "" : " (off)"}
                </option>
              ))}
            </Select>
            {from && !from.on && <span className="err">Email is off. Turn it on in Settings.</span>}
          </label>
        )}
        <MailFields mail={mail} from={from?.settings.from ?? null} onChange={setMail} />
        <p className="rp-kept">
          {"{client}, {month} and {business} are filled in. "}
          {example && <>The subject reads &ldquo;{filled(mail.subject, s, example)}&rdquo;. </>}
          {!s.business && "Your business has no name yet, so {business} stays empty. Give it one under Reports: open a client’s report, then Branding."}
        </p>
      </div>
    </Sheet>
  );
}
