// SPDX-License-Identifier: GPL-3.0-or-later
// A page's "not on this site" state, and connecting a Basic mode site through the plugin on it.
// Kept apart from feedback.tsx, which the tests load before the core is mocked.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button, Glyph } from "./ui";
import { Empty, askOpenSite, askSignIn, toast } from "./feedback";
import { api } from "../api";
import { reopen, signIn, useSignIns } from "../signins";

/**
 * A sign-in that waits only as long as its dialog is open, and can be opened again (others: signins.ts). `begin` says
 * whether an attempt is still the one that counts: what an older one ends with is nobody's.
 */
export function useAttempts() {
  const last = useRef(0);
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true;
    return () => void (alive.current = false);
  }, []);
  const begin = () => {
    const mine = ++last.current;
    return () => mine === last.current;
  };
  const reopen = async (open: () => void) => {
    const counts = begin();
    await api.cancelSignIn().catch(() => {});
    if (counts() && alive.current) open();
  };
  return { begin, reopen };
}

/** Said after a while, in a place that is there from the start: some sites show another page after the login, and the one that asks to connect is lost. */
export function LostPage({ since }: { since?: number }) {
  const [late, setLate] = useState(false);
  useEffect(() => {
    const t = setTimeout(() => setLate(true), 30_000 - (since ? Date.now() - since : 0));
    return () => clearTimeout(t);
  }, []);
  return (
    <span className="lost-page" role="status">
      {late && "Did your site show another page after you signed in? Open the page again."}
    </span>
  );
}

/**
 * Switch a Basic mode site to the plugin on it, through the browser sign-in. While the browser is open,
 * `waiting` is what to show instead of the button. The core's error is shown as it is: it names the cause.
 */
export function useConnectPlugin(siteId: number) {
  const key = `connect-${siteId}`;
  const wait = useSignIns()[key];
  const connect = () =>
    signIn(
      key,
      () => api.connectPlugin(siteId),
      (site) => toast(`${site.name} is connected through its plugin.`),
      (e) => toast(e, { tone: "danger" }),
    );
  const waiting = wait ? (
    <div className="row">
      <span className="sum waiting" role="status">
        Waiting for you in the browser
      </span>
      <Button small onClick={() => reopen(key, api.cancelSignIn, connect)}>
        Open the page again
        <Glyph name="external" />
      </Button>
      <Button small onClick={() => api.cancelSignIn()}>
        Cancel the sign-in
      </Button>
      <LostPage since={wait.since} />
    </div>
  ) : null;
  return { connect, waiting };
}

/**
 * A site this page can't work with yet, and the one step that fixes it: never a sentence alone.
 * Sign in again when the sign-in expired or allows too little; connect through the plugin when a Basic mode
 * site already has one; otherwise open the site in Sites (Basic mode, where the WP Sites HQ plugin is got,
 * or an older plugin to update). `extra` is a second action.
 */
export function Blocked({ site, reason, title, extra, small }: { site: { id: number; sign_in_again?: boolean; mode: string; api_url?: string }; reason: string; title?: string; extra?: ReactNode; small?: boolean }) {
  const first = !!site.sign_in_again && site.api_url === "";
  const signIn = site.sign_in_again || /sign in again/i.test(reason);
  const { connect, waiting } = useConnectPlugin(site.id);
  const action = waiting ?? (signIn ? (
    <Button arrow kind="primary" onClick={() => askSignIn(site.id)}>
      {first ? "Sign in" : "Sign in again"}
    </Button>
  ) : site.mode === "basic" && /connect through the plugin/i.test(reason) ? (
    <Button arrow kind="primary" onClick={connect}>
      Connect through the plugin
    </Button>
  ) : (
    <Button arrow kind="primary" onClick={() => askOpenSite(site.id)}>
      {site.mode === "basic" ? "Get the WP Sites HQ plugin" : "Open in Sites"}
    </Button>
  ));
  return (
    <Empty picture="lock" title={title ?? (first ? "Not signed in yet" : site.sign_in_again ? "Sign-in expired" : "Not available on this site")} small={small} action={<>{action}{extra}</>}>
      <p>{reason}</p>
    </Empty>
  );
}
