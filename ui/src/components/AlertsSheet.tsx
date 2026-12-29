// SPDX-License-Identifier: GPL-3.0-or-later
// The Alerts sheet behind the top bar's bell: what needs you, once each, and what is over.
import "../styles/screens/alerts.css";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, usePastAlerts, type Alert } from "../api";
import { ago, dayTime } from "../format";
import { OFFLINE } from "../fleet";
import { Menu, Tabs } from "./controls";
import { Empty, Skeleton, toast } from "./feedback";
import { Sheet } from "./Sheet";
import { Button, Glyph, Status } from "./ui";

const WORD: Record<Alert["severity"], string> = { danger: "Urgent", warning: "Soon", info: "Note" };
/** Where each kind is dealt with. A kind this version doesn't know has no button. */
const ACT: Record<string, string> = {
  down: "Open Monitoring",
  certificate: "Open Monitoring",
  domain: "Open Monitoring",
  vulnerability: "Open Security",
  sign_in: "Sign in again",
  broke: "Open in Sites",
  missed: "Open Updates",
  backup: "Open Backups",
  report: "Open Reports",
  looks: "Look at the pictures",
  channel: "Open Settings",
};
/** 300 sites can have more alerts than anyone reads at once. */
const PAGE = 50;

const hide = (a: Alert, on: boolean): Promise<unknown> =>
  api.hideAlert(a.id, on).then(
    () => (on ? toast("Hidden until it's fixed.", { undo: () => hide(a, false) }) : toast("You will be reminded again.")),
    (e) => toast(String(e), { tone: "danger" }),
  );

function Rows({ list, label, past, onAct }: { list: Alert[]; label: string; past?: boolean; onAct?: (a: Alert) => void }) {
  const [shown, setShown] = useState(PAGE);
  const ul = useRef<HTMLUListElement>(null);
  // When the row you are on leaves, focus goes to the one that takes its place.
  const at = useRef<number | null>(null);
  useLayoutEffect(() => {
    if (at.current === null || document.activeElement !== document.body) return;
    const rows = ul.current?.children ?? [];
    rows[Math.min(at.current, rows.length - 1)]?.querySelector<HTMLElement>("button:last-of-type")?.focus();
  }, [list]);
  return (
    <>
      <ul
        ref={ul}
        className="alerts"
        aria-label={label}
        onFocus={(e) => (at.current = [...ul.current!.children].findIndex((li) => li.contains(e.target)))}
        onBlur={(e) => e.relatedTarget && !ul.current?.contains(e.relatedTarget) && (at.current = null)}
      >
        {list.slice(0, shown).map((a) => {
          const when = a.resolved_at ?? a.opened_at;
          return (
            <li key={a.id}>
              <div className="al-top">
                <Status pill tone={past ? "ok" : a.severity}>
                  {past ? "Fixed" : WORD[a.severity]}
                </Status>
                <span className="al-site" data-tip={a.site ?? undefined}>
                  {a.site}
                </span>
                <time dateTime={new Date(when * 1000).toISOString()} data-tip={dayTime(when)}>
                  {ago(when)}
                </time>
              </div>
              <div className="al-words">
                <b>{a.title}</b>
                <p>{a.body}</p>
              </div>
              {onAct && (
                <div className="al-acts">
                  {ACT[a.kind] && (
                    <Button small arrow aria-label={`${ACT[a.kind]}: ${a.title}`} onClick={() => onAct(a)}>
                      {ACT[a.kind]}
                    </Button>
                  )}
                  <Menu
                    small
                    className="icon-btn"
                    label={`More for: ${a.title}`}
                    items={[{ label: a.hidden ? "Remind me again" : "Don't remind me", run: () => hide(a, !a.hidden) }]}
                  />
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {list.length > shown && (
        <p className="al-foot">
          <span>
            {shown} of {list.length} shown
          </span>
          <Button small onClick={() => setShown(shown + PAGE)}>
            Show more
          </Button>
        </p>
      )}
    </>
  );
}

const Failed = ({ reload }: { reload: () => void }) => (
  <Empty
    alert
    title="The alerts didn't load."
    action={
      <Button onClick={reload}>
        Try again
        <Glyph name="refresh" />
      </Button>
    }
  />
);

function Past() {
  const { data, error, reload } = usePastAlerts();
  if (data) return data.length ? <Rows past label="Past alerts" list={data} /> : <Empty small picture="done" title="Nothing yet." />;
  return error ? <Failed reload={reload} /> : <Skeleton label="Loading the past alerts…" rows={4} />;
}

type Props = {
  /** The open alerts, or null until they are read. */
  alerts: Alert[] | null;
  error: string | null;
  reload: () => void;
  offline: boolean;
  onAct: (a: Alert) => void;
  onClose: () => void;
};

export function AlertsSheet({ alerts, error, reload, offline, onAct, onClose }: Props) {
  const [tab, setTab] = useState<"open" | "past">("open");
  const [all, setAll] = useState(false);
  const live = (alerts ?? []).filter((a) => !a.hidden);
  const hidden = (alerts ?? []).filter((a) => a.hidden);
  // Seen once the list is on screen, and so is one that comes in while it is.
  const unseen = tab === "open" && !!alerts?.some((a) => !a.seen);
  useEffect(() => {
    if (unseen) api.alertsSeen().catch(() => {});
  }, [unseen, alerts]);
  return (
    <Sheet title="Alerts" onClose={onClose}>
      <Tabs
        label="Alerts"
        idBase="alerts"
        value={tab}
        onChange={setTab}
        tabs={[
          { id: "open", label: "Open", count: live.length },
          { id: "past", label: "Past" },
        ]}
      />
      <div role="tabpanel" id="alerts-panel" aria-labelledby={`alerts-tab-${tab}`} className="al-panel">
        {tab === "past" ? (
          <Past />
        ) : (
          <>
            {offline && (
              <p className="callout">
                <Glyph name="unplug" />
                <span role="status">
                  <b>{OFFLINE}</b> The list shows what was last known.
                </span>
              </p>
            )}
            {!alerts ? (
              error ? <Failed reload={reload} /> : <Skeleton label="Loading the alerts…" rows={4} />
            ) : (
              <>
                {live.length ? (
                  <Rows label="Open alerts" list={live} onAct={onAct} />
                ) : (
                  <Empty small picture="done" title="Nothing needs you.">
                    <p>Problems show up here once, and stay until they are fixed.</p>
                  </Empty>
                )}
                {hidden.length > 0 && (
                  <>
                    <p className="al-foot">
                      <span>{hidden.length} hidden</span>
                      <Button small aria-expanded={all} onClick={() => setAll(!all)}>
                        {all ? "Hide" : "Show"}
                      </Button>
                    </p>
                    {all && <Rows label="Hidden alerts" list={hidden} onAct={onAct} />}
                  </>
                )}
              </>
            )}
          </>
        )}
      </div>
    </Sheet>
  );
}
