// SPDX-License-Identifier: GPL-3.0-or-later
// The recovery key: the one way into the backups without this computer. Copied only by a click.
import "../styles/screens/backups.css";
import { useEffect, useState } from "react";
import { api } from "../api";
import { Skeleton, toast } from "./feedback";
import { Sheet } from "./Sheet";
import { Button, Glyph } from "./ui";

/** The key itself, with what it is for. `saved` is the box under it, which only an unsaved key has. */
export function RecoveryKey({ saved, onSaved }: { saved: boolean; onSaved?: (on: boolean) => void }) {
  const [key, setKey] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () => {
    setError(null);
    api.recoveryKey().then(setKey, (e) => setError(String(e)));
  };
  useEffect(load, []);
  return (
    <div className="bk-key">
      <p>
        Your backups are encrypted. This computer opens them by itself. If it is lost or broken, <b>only this key opens them</b>, and nobody
        can make it again, not even us.
      </p>
      {error ? (
        <div className="callout danger with-act" role="alert">
          <Glyph name="alert" />
          <span>{error}</span>
          <Button small onClick={load}>
            Try again
          </Button>
        </div>
      ) : key ? (
        <>
          <p className="bk-code" role="group" aria-label="Recovery key">
            {key.split("-").map((g, i) => (
              <span key={i}>{g}</span>
            ))}
          </p>
          <div className="row">
            <Button
              small
              onClick={() =>
                navigator.clipboard.writeText(key).then(
                  () => toast("Copied. Paste it somewhere outside this computer, then copy something else."),
                  () => toast("Couldn't copy it. Select the key and copy it yourself.", { tone: "danger" }),
                )
              }
            >
              Copy the key
              <Glyph name="copy" />
            </Button>
          </div>
        </>
      ) : (
        <Skeleton label="Reading the recovery key…" rows={2} />
      )}
      <p className="dim-2">Write it down, or put it in a password manager you can open on another device. Whoever has it can read your backups.</p>
      {onSaved && (
        <label className="bk-tick">
          <input type="checkbox" checked={saved} disabled={!key} onChange={(e) => onSaved(e.target.checked)} />
          <span>I saved it somewhere outside this computer</span>
        </label>
      )}
    </div>
  );
}

export function RecoveryKeySheet({ saved, onClose }: { saved: boolean; onClose: () => void }) {
  const [ok, setOk] = useState(false);
  const done = async () => {
    try {
      await api.recoveryKeySaved();
      onClose();
    } catch (e) {
      toast(String(e), { tone: "danger" });
    }
  };
  return (
    <Sheet
      dialog
      title="Recovery key"
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Close</Button>
          {!saved && (
            <Button kind="primary" disabled={!ok} onClick={done}>
              Done
            </Button>
          )}
        </>
      }
    >
      <RecoveryKey saved={ok} onSaved={saved ? undefined : setOk} />
    </Sheet>
  );
}
