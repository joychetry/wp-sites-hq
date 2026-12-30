// SPDX-License-Identifier: GPL-3.0-or-later
// Import sites from a CSV file or a MainWP export. The core reads the file (crates/core/src/onboarding.rs) and
// gives back only addresses, names, tags and clients: such files can hold passwords, so nothing else is shown.
import "../styles/screens/import.css";
import { useState } from "react";
import { api, type ListLine } from "../api";
import { FilePicker } from "./controls";
import { Sheet } from "./Sheet";
import { Button, Status } from "./ui";

const FIT = {
  ready: ["ok", "Ready"],
  here: ["info", "Already here"],
  twice: ["info", "In the file twice"],
  not_address: ["warning", "Not an address"],
} as const;

export const added = (n: number) => `Added ${n === 1 ? "1 site. Sign in to it" : `${n} sites. Sign in to them`} from Sites.`;

export function ImportSites({ onClose, onAdded }: { onClose: () => void; onAdded: (n: number) => void }) {
  const [file, setFile] = useState<{ name: string; list: ListLine[] } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const read = async (f?: File) => {
    if (!f) return;
    setBusy(true);
    setError(null);
    try {
      const list = await api.readSiteList(await f.text());
      if (list.length) setFile({ name: f.name, list });
      else setError(`There are no site addresses in ${f.name}. The app looks for a column with addresses like https://example.com.`);
    } catch (e) {
      setError(String(e));
    }
    setBusy(false);
  };
  const ready = file?.list.filter((l) => l.fit === "ready") ?? [];
  const add = async () => {
    setBusy(true);
    try {
      onAdded(await api.addSiteList(ready));
    } catch (e) {
      setError(String(e));
      setBusy(false);
    }
  };
  const problem = (
    <div role="alert">{error && <p className="alert danger">{error}</p>}</div>
  );
  if (!file)
    return (
      <Sheet dialog title="Import a list of sites" onClose={onClose} footer={<><span className="sum" /><Button onClick={onClose}>Close</Button></>}>
        <div className="import">
          {problem}
          {!error && <p>Use a CSV file with one site on each line, or the file MainWP makes under Export Sites. Only addresses, names, tags and clients are read.</p>}
          <FilePicker label={error ? "Choose another file" : "Choose a file"} accept=".csv,.txt,.tsv,.json,text/csv,text/plain" hint="or drop it here" disabled={busy} busy={busy ? "Reading" : undefined} onFile={read} />
        </div>
      </Sheet>
    );
  const n = ready.length;
  return (
    <Sheet
      dialog
      title={`${file.list.length} ${file.list.length === 1 ? "line" : "lines"} in ${file.name}`}
      onClose={onClose}
      footer={
        <>
          <span className="sum" />
          <Button disabled={busy} onClick={() => setFile(null)}>
            Choose another file
          </Button>
          <Button kind="primary" arrow disabled={busy || !n} onClick={add}>
            {n === 1 ? "Add 1 site" : n ? `Add ${n} sites` : "Nothing to add"}
          </Button>
        </>
      }
    >
      <div className="import">
        {problem}
        <p>
          {n === 0
            ? "None of these can be added."
            : `${n === file.list.length ? (n === 1 ? "It can" : "All of them can") : `${n} can`} be added now. You then sign in to ${n === 1 ? "it" : "each one"} from Sites.`}
        </p>
        <table aria-label="Sites in the file">
          <thead className="sr-only">
            <tr>
              <th scope="col">Site</th>
              <th scope="col">What happens</th>
            </tr>
          </thead>
          <tbody>
            {file.list.map((l) => {
              const [tone, word] = FIT[l.fit];
              const host = l.url.replace(/^https?:\/\//, "");
              return (
                <tr key={l.line}>
                  <td>
                    {l.name || host || `Line ${l.line}`}
                    {l.name && host && <small>{host}</small>}
                  </td>
                  <td>
                    <Status tone={tone}>{word}</Status>
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </Sheet>
  );
}
