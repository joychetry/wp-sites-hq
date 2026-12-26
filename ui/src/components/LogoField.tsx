// SPDX-License-Identifier: GPL-3.0-or-later
// The logo for reports: checked and kept by the core as soon as it is chosen.
import { useRef, useState } from "react";
import { api, fileBase64, type ReportLogo } from "../api";
import { FilePicker } from "./controls";
import { Button } from "./ui";

const LOGO_MAX = 1024 * 1024;
const MIME = { svg: "image/svg+xml", png: "image/png", jpg: "image/jpeg" };

/** `client`: whose logo it is; null for every client's report. */
export function LogoField({ client, logo, onChange }: { client: number | null; logo: ReportLogo | null; onChange: (logo: ReportLogo | null) => void }) {
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const choose = async (file?: File) => {
    setError(null);
    if (file && file.size > LOGO_MAX) return setError("This file is over 1 MB. Use a smaller one.");
    setBusy(true);
    try {
      onChange(await api.setReportLogo(client, file ? await fileBase64(file) : null));
      requestAnimationFrame(() => box.current?.querySelector<HTMLElement>("button")?.focus());
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy(false);
    }
  };
  return (
    <div className="field" ref={box}>
      <span>Logo</span>
      {logo ? (
        <div className="rp-logo">
          <img src={`data:${MIME[logo.ext]};base64,${logo.data}`} alt="Your logo" />
          <Button small disabled={busy} aria-label="Remove the logo" onClick={() => choose()}>
            Remove
          </Button>
        </div>
      ) : (
        <FilePicker label="Choose a logo" accept=".png,.jpg,.jpeg,.svg,image/png,image/jpeg,image/svg+xml" hint="or drop it here" disabled={busy} busy={busy ? "Checking…" : undefined} onFile={(f) => f && choose(f)} />
      )}
      {error && (
        <span className="err" role="alert">
          {error}
        </span>
      )}
      <small>PNG, JPG or SVG, up to 1 MB. It stays on this computer.</small>
    </div>
  );
}
