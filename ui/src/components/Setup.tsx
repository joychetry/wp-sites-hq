// SPDX-License-Identifier: GPL-3.0-or-later
// After the first steps: the setup list on Overview, and one short note on a first visit to a page.
import "../styles/screens/setup.css";
import { useEffect, useState } from "react";
import { api, useBackups, type Site } from "../api";
import { useStart } from "../start";
import { toast } from "./feedback";
import { Button, Glyph, Status } from "./ui";

export type SetupGo = "add" | "import" | "Clients" | "Reports" | "AI" | "Backups";

/** Each line is ticked by what is really there, not by a press here. */
export function SetupList({ sites, onGo }: { sites: Site[]; onGo: (to: SetupGo) => void }) {
  const { at, save } = useStart();
  const [reported, setReported] = useState(false);
  useEffect(() => {
    api.pastReports().then((r) => setReported(!!r?.length), () => {});
  }, []);
  const { data: backups } = useBackups();
  // Add a line here when its feature is in: [what, done, button, where it goes].
  const lines: [string, boolean, string, SetupGo][] = [
    ["Add your first site", sites.length > 0, "Add a site", "add"],
    ["Add your other sites", sites.length > 1, "Import a list", "import"],
    ["Make a client and choose their sites", sites.some((s) => s.client_id !== null), "Add a client", "Clients"],
    ["Make a first client report", reported, "Open Reports", "Reports"],
    ["Back up a site on a schedule", !!backups?.plans?.length, "Open Backups", "Backups"],
    ["Connect an AI app that plans work for you to confirm", at.agent, "Connect", "AI"],
  ];
  const done = lines.filter(([, d]) => d).length;
  const hide = () => {
    save({ hidden: true });
    document.getElementById("content")?.focus();
    toast("Hidden. Settings and search bring it back.", { undo: () => save({ hidden: false }) });
  };
  return (
    <section className="card setup" aria-labelledby="setup-t">
      <div className="card-head">
        <h2 id="setup-t">
          Set up the rest when you like{" "}
          <span className="count">
            {done} of {lines.length} done
          </span>
        </h2>
        <Button small className="ghost" onClick={hide}>
          Hide this list
        </Button>
      </div>
      <ul>
        {lines.map(([what, d, label, to]) => (
          <li key={what} className={d ? "done" : undefined}>
            <Status tone={d ? "ok" : "unknown"}>
              <span>
                {what}
                <span className="sr-only">{d ? ": done" : ": not done yet"}</span>
              </span>
            </Status>
            {!d && (
              <Button small onClick={() => onGo(to)}>
                {label}
              </Button>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

const NOTES = {
  Updates: "Nothing is updated until you have reviewed it. Run it at once, or set Update rules in Settings and it waits for your hours. If a plugin or theme update breaks the site, the app puts the old version back. WordPress updates are checked too, but can't be undone.",
  Reports: "A report covers one month, for a client or for sites you pick. You see the real pages before you save, and change what goes in.",
  AI: "An AI app can read your sites and suggest work. Updates and changes on several sites wait here until you confirm them.",
};

/** One short explanation the first time a page is opened. */
export function FirstVisit({ page }: { page: string }) {
  const { at, save, demo } = useStart();
  const words = NOTES[page as keyof typeof NOTES];
  if (!words || demo || at.seen.includes(page)) return null;
  return (
    <div className="first" role="note">
      <Glyph name="info" />
      <p>{words}</p>
      <Button
        small
        onClick={() => {
          save({ seen: [...at.seen, page] });
          document.getElementById("content")?.focus();
        }}
      >
        Got it
      </Button>
    </div>
  );
}
