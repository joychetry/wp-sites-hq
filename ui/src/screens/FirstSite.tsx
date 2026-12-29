// SPDX-License-Identifier: GPL-3.0-or-later
// First steps, "Your site": an address, what the connection check (crates/core/src/check.rs) finds there, and the one
// way in that fits. What to do about a problem is the check's own words.
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { api, useSites, type Check, type CheckAsk, type CheckStep, type Folder, type PluginZip, type Site } from "../api";
import { Button, Glyph, Status } from "../components/ui";
import { LostPage } from "../components/blocked";
import { toast } from "../components/feedback";
import { useStart } from "../start";
import { addressProblem, FolderFields } from "./AddSite";

const fail = (e: unknown) => void toast(String(e), { tone: "danger" });
const bare = (url: string) => url.trim().replace(/^https?:\/\//i, "").replace(/\/+$/, "").toLowerCase();
const full = (url: string) => (/^https?:\/\//i.test(url.trim()) ? url.trim() : `https://${url.trim()}`).replace(/\/+$/, "");

/** One connection check at a time. A quiet one leaves what is shown until it has something new to say. */
function useLook() {
  // By id: the first steps can arrive before the answer that says which check they belong to.
  const [checks, setChecks] = useState<Record<number, Check>>({});
  const [run, setRun] = useState<{ id: number | null; quiet: boolean } | null>(null);
  const [shown, setShown] = useState<Check | null>(null);
  const [error, setError] = useState<string | null>(null);
  const turn = useRef(0);
  const running = useRef<number | null>(null);
  const heard = useRef<Promise<unknown>>(Promise.resolve());
  const stop = useCallback(() => {
    turn.current++;
    if (running.current !== null) api.checkStop(running.current).catch(() => {});
    running.current = null;
    setRun(null);
  }, []);
  useEffect(() => {
    const off = api.onCheckStep((c) => setChecks((all) => ({ ...all, [c.id]: c })));
    heard.current = off.catch(() => {});
    return () => {
      stop();
      off.then((f) => f()).catch(() => {});
    };
  }, [stop]);
  const look = useCallback(
    async (ask: CheckAsk, quiet = false) => {
      stop();
      const mine = turn.current;
      setError(null);
      if (!quiet) setShown(null);
      setRun({ id: null, quiet });
      try {
        await heard.current;
        const id = await api.checkStart(ask);
        if (mine !== turn.current) return void api.checkStop(id).catch(() => {});
        running.current = id;
        setRun({ id, quiet });
      } catch (e) {
        if (mine !== turn.current) return;
        setRun(null);
        setError(String(e));
      }
    },
    [stop],
  );
  const now = run?.id == null ? null : (checks[run.id] ?? null);
  useEffect(() => {
    if (now?.state !== "done") return;
    running.current = null;
    setShown(now);
    setRun(null);
  }, [now]);
  const looking = !!run && !run.quiet;
  return { look, stop, looking, busy: !!run, check: looking ? now : shown, shown, error };
}

/* ---- What the app found ---- */

const GROUPS = {
  site: ["address", "name", "secure", "home"],
  wordpress: ["wordpress", "version"],
  plugin: ["rest", "plugin", "switch"],
  way: ["folder", "redirect", "page", "posting"],
} as const;
const ROWS = [
  ["site", "Home page", "Opening the home page"],
  ["wordpress", "WordPress", "Asking WordPress its version"],
  ["plugin", "Plugin", "Looking for the plugin"],
  ["way", "In the way", "Checking for a firewall"],
] as const;
type Fact = [keyof typeof TONES, string];
const TONES = { ok: "ok", note: "info", warning: "warning", danger: "danger", none: "unknown" } as const;
const undot = (s: string) => s.replace(/\.$/, "");

function factOf(key: (typeof ROWS)[number][0], c: Check, basic: boolean): Fact {
  const f = c.found;
  const steps = GROUPS[key].flatMap((id) => c.steps.find((s) => s.id === id) ?? []);
  const problem = steps.find((s) => s.level === "problem");
  const offline = c.steps.some((s) => s.id === "internet" && s.level === "problem");
  const none: Fact = ["none", c.state === "running" || offline ? "Not looked at yet" : "Couldn't look"];
  const locked = f.folder === "needed" || f.folder === "wrong";
  if (key === "site") {
    if (offline) return ["none", "Waiting for a connection"];
    if (locked) return ["warning", "Asks for a folder password"];
    if (problem) return ["danger", undot(problem.detail)];
    const home = steps.find((s) => s.id === "home");
    if (!home?.level || home.level === "skipped") return none;
    return home.level === "note" ? ["warning", undot(home.detail)] : ["ok", undot(home.detail)];
  }
  if (key === "wordpress") {
    if (problem) return [problem.id === "version" ? "warning" : "danger", undot(problem.detail)];
    if (!f.wordpress) return none;
    return ["ok", f.version ? `Version ${f.version}` : "Yes, version hidden"];
  }
  if (key === "plugin") {
    if (f.way === "switch_on") return ["warning", "There, but its connection is off"];
    if (f.plugin) return basic ? ["none", "Not used, Basic mode"] : ["ok", [f.plugin, f.plugin_version].filter(Boolean).join(" ")];
    if (f.way === "install_plugin" || f.way === "basic") return ["none", "Not on this site"];
    return none;
  }
  if (f.firewall) return ["warning", "Something refuses the app (403)"];
  if (locked) return ["warning", "A folder password"];
  if (problem) return ["warning", undot(problem.detail)];
  if (f.folder === "accepted") return ["note", "Folder password, accepted"];
  if (f.folder === "none") return ["ok", f.plugin || f.way ? "No firewall, no folder password" : "No folder password"];
  return none;
}

function Facts({ check, looking, basic }: { check: Check | null; looking: boolean; basic: boolean }) {
  const at = check?.state === "running" && check.now !== null ? check.steps[check.now]?.id : null;
  return (
    <section className="facts" aria-label="What the app found">
      <h2>{check && !looking ? "What the app found" : "What the app looks at"}</h2>
      <dl>
        {ROWS.map(([key, label, doing]) => {
          const [tone, words] = check ? factOf(key, check, basic) : (["none", "Not looked at yet"] as Fact);
          const now = looking && (at ? (GROUPS[key] as readonly string[]).includes(at) : key === "site");
          return (
            <div key={key}>
              <dt>{label}</dt>
              <dd>
                {now ? (
                  <span className="busy">
                    <Glyph name="loader" />
                    {doing}
                  </span>
                ) : (
                  <Status tone={TONES[tone]}>
                    <span>{words}</span>
                  </Status>
                )}
              </dd>
            </div>
          );
        })}
      </dl>
    </section>
  );
}

/* ---- The one way in ---- */

/** A step of a fix: what to do in bold, and the rest of it under that. */
function split(step: string): [string, string] {
  const at = step.search(/[.?] /);
  return at < 0 ? [undot(step), ""] : [undot(step.slice(0, at + 1)), step.slice(at + 2)];
}

function Steps({ steps, under }: { steps: string[]; under?: Record<number, ReactNode> }) {
  if (steps.length === 1 && !under) return <p>{steps[0]}</p>;
  const parts = steps.map(split);
  const bold = parts.some(([, rest]) => rest);
  return (
    <ol className="how">
      {parts.map(([head, rest], i) => (
        <li key={steps[i]}>
          <div>
            {/* With something under it, a step of two short sentences reads as one line. */}
            {!bold ? steps[i] : <b>{under?.[i] && steps[i].length < 60 ? undot(steps[i]) : head}</b>}
            {rest && !(under?.[i] && steps[i].length < 60) && <small>{rest}</small>}
            {under?.[i]}
          </div>
        </li>
      ))}
    </ol>
  );
}

const Lock = ({ children }: { children: ReactNode }) => (
  <p className="lockline">
    <Glyph name="lock" />
    <span>{children}</span>
  </p>
);
const Alert = ({ children }: { children: ReactNode }) => (
  <p className="callout danger" role="alert">
    <Glyph name="alert" />
    <span>{children}</span>
  </p>
);

/** What opens the check again by itself: often enough to notice, rare enough to cost nothing. */
const RETRY = 15_000;

type Props = {
  /** The site already added in these steps, when the person comes back to this one. */
  site?: Site;
  onConnected: (site: Site) => void;
};

export function FirstSite({ site: earlier, onConnected }: Props) {
  const { at, save, openDemo } = useStart();
  const { sites } = useSites();
  const { look, stop, looking, busy, check, shown, error } = useLook();
  const [url, setUrl] = useState(at.url || earlier?.url || "");
  // The address the check is about, whatever is in the box now.
  const [asked, setAsked] = useState(url);
  const [wrong, setWrong] = useState("");
  const [folder, setFolder] = useState<Folder>({ username: "", password: "" });
  const [folderNote, setFolderNote] = useState("");
  const [basic, setBasic] = useState(false);
  const [user, setUser] = useState({ name: "", password: "" });
  const [waiting, setWaiting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [note, setNote] = useState<ReactNode>(null);
  const [zip, setZip] = useState<PluginZip | null>(null);
  // The step that stopped the last look, to say what changed after Check again.
  const [was, setWas] = useState<string | null>(null);
  const box = useRef<HTMLInputElement>(null);
  const head = useRef<HTMLHeadingElement>(null);
  const alive = useRef(true);
  const attempt = useRef(0);

  const here = sites?.find((s) => !s.sign_in_again && bare(s.url) === bare(asked)) ?? (earlier && bare(earlier.url) === bare(asked) ? earlier : undefined);
  const sent = folder.username.trim() && folder.password ? { username: folder.username.trim(), password: folder.password } : undefined;
  const problem = shown?.steps.find((s) => s.level === "problem");

  const start = (address: string, again: string | null = null) => {
    cancel(false);
    setNote(null);
    setFolderNote("");
    setBasic(false);
    setWas(again);
    setAsked(address);
    // Not when it is the one from last time: a late first look must not bring it back after Start again.
    if (address.trim() !== at.url) save({ url: address.trim() });
    const known = sites?.find((s) => !s.sign_in_again && bare(s.url) === bare(address));
    look(known ? { siteId: known.id } : { url: address, folder: sent });
  };
  const again = () => start(asked, problem?.id ?? null);
  const change = () => {
    stop();
    box.current?.focus();
    box.current?.select();
  };
  const submit = () => {
    const bad = url.trim() ? addressProblem(url) : "Write the site's address, like https://example.com.";
    setWrong(bad ?? "");
    if (bad) return box.current?.focus();
    // Another address is another host: its folder password is not this one's.
    if (bare(url) !== bare(asked)) setFolder({ username: "", password: "" });
    start(url);
  };

  // An address from last time is looked at again: it may have been fixed meanwhile.
  const opened = useRef(false);
  useEffect(() => {
    if (opened.current || sites === null) return;
    opened.current = true;
    if (url.trim() && !addressProblem(url)) start(url);
  }, [sites]);

  // Offline: looks again as soon as the computer has a connection, without touching what is on the screen.
  const offline = problem?.id === "internet";
  useEffect(() => {
    if (!offline) return;
    const retry = () => !busy && look({ url: asked, folder: sent }, true);
    window.addEventListener("online", retry);
    const timer = setInterval(retry, RETRY);
    return () => {
      window.removeEventListener("online", retry);
      clearInterval(timer);
    };
  }, [offline, busy, asked]);

  const signIn = async () => {
    const mine = ++attempt.current;
    setWaiting(true);
    setNote(null);
    try {
      const s = await api.addOAuth(asked, sent);
      // Finished in the browser, even if Cancel was pressed a moment before: the site is here now.
      if (alive.current) onConnected(s);
    } catch (e) {
      if (mine !== attempt.current || !alive.current) return;
      setWaiting(false);
      setNote(<Alert>{String(e)}</Alert>);
    }
  };
  /** Closes the sign-in that waits in the browser. */
  const cancel = (say = true) => {
    if (!waiting) return;
    attempt.current++;
    api.cancelSignIn().catch(() => {});
    setWaiting(false);
    if (say)
      setNote(
        <p className="callout" role="status">
          <Glyph name="info" />
          <span>The sign-in was cancelled. Nothing changed on the site.</span>
        </p>,
      );
  };
  const reopen = async () => {
    attempt.current++;
    await api.cancelSignIn().catch(() => {});
    if (alive.current) signIn();
  };
  const open = useRef(false);
  open.current = waiting;
  useEffect(() => {
    alive.current = true;
    return () => {
      alive.current = false;
      if (open.current) api.cancelSignIn().catch(() => {});
    };
  }, []);

  const connectBasic = async () => {
    if (!user.name.trim() || !user.password.trim()) return setNote(<Alert>Enter the WordPress user name and an application password.</Alert>);
    setSaving(true);
    setNote(null);
    try {
      const s = await api.addBasic(asked, user.name.trim(), user.password, sent);
      if (alive.current) onConnected(s);
    } catch (e) {
      if (!alive.current) return;
      setNote(<Alert>{String(e)}</Alert>);
      setSaving(false);
    }
  };
  const download = () => api.downloadPlugin().then(setZip, fail);
  const visit = (path: string) => api.openLink(`${full(asked)}${path}`).catch(fail);
  const copy = (text: string) => navigator.clipboard.writeText(text).then(() => toast("Copied the message."), () => fail("Couldn't copy it. Select the text and copy it yourself."));

  // Basic mode is a way past a missing plugin, not past anything else that is wrong.
  const canBasic = shown?.found.folder !== "accepted" && (!problem || problem.id === "plugin");
  const view = here && !waiting ? "connected" : looking ? "looking" : waiting ? "browser" : basic && canBasic ? "basic" : problem ? problem.id : error ? "error" : shown ? "ready" : "start";
  // Each view starts at its heading, so a screen reader says what happened.
  const last = useRef(view);
  useEffect(() => {
    if (last.current === view) return;
    last.current = view;
    if (view !== "start") head.current?.focus({ preventScroll: true });
  }, [view]);

  const basicLink = canBasic && (
    <button type="button" className="link" onClick={() => (setNote(null), setBasic(true))}>
      Use Basic mode instead
    </button>
  );
  const recheck = (kind?: "primary") => (
    <Button kind={kind} onClick={again}>
      Check again
      <Glyph name="refresh" />
    </Button>
  );
  const card = (title: string, body: ReactNode, quiet?: boolean) => (
    <section className={quiet ? "way quiet" : "way"} aria-labelledby="way-t" key={view}>
      <h2 id="way-t" ref={head} tabIndex={-1}>
        {title}
      </h2>
      {body}
    </section>
  );

  const way = () => {
    if (view === "looking") return card("Looking at the site", <p>The app opens the home page as a visitor would and asks WordPress what it runs. The right way to connect shows here.</p>, true);
    if (view === "connected")
      return card(
        `${here!.name} is connected`,
        <>
          <p>There is nothing more to do here. To connect a different site instead, write its address above and look again.</p>
          <div className="go-row">
            <Button kind="primary" arrow onClick={() => onConnected(here!)}>
              Go to the first check
            </Button>
          </div>
        </>,
      );
    if (view === "browser")
      return card(
        "Finish in your browser",
        <>
          <p>The sign-in page of {bare(asked)} is open. This window carries on by itself when you press Connect there.</p>
          <p className="waiting" role="status">
            Waiting for you in the browser
          </p>
          <LostPage key={attempt.current} />
          <div className="go-row">
            <Button onClick={reopen}>
              Open the page again
              <Glyph name="external" />
            </Button>
            <Button className="ghost" onClick={() => cancel()}>
              Cancel the sign-in
            </Button>
          </div>
        </>,
      );
    if (view === "basic")
      return card(
        "Connect in Basic mode",
        <form
          className="bare"
          noValidate
          onSubmit={(e) => {
            e.preventDefault();
            if (!saving) connectBasic();
          }}
        >
          <p>Basic mode needs nothing installed. It signs in with an application password, and does less.</p>
          <div className="versus">
            <div>
              <h3>What it does</h3>
              <ul>
                {["Checks if the site is up and how fast", "Edits posts, pages, users and comments"].map((t) => (
                  <li key={t}>
                    <Status tone="ok">{t}</Status>
                  </li>
                ))}
              </ul>
            </div>
            <div>
              <h3>What needs the plugin</h3>
              <ul>
                {["Seeing and running updates", "Putting an old plugin or theme version back", "Opening the dashboard in one click"].map((t) => (
                  <li key={t}>
                    <Status tone="unknown">{t}</Status>
                  </li>
                ))}
              </ul>
            </div>
          </div>
          {note}
          <div className="fields-in">
            <label className="field">
              <span>WordPress user name</span>
              <input className="input" value={user.name} onChange={(e) => setUser({ ...user, name: e.target.value })} autoComplete="off" spellCheck={false} />
            </label>
            <label className="field">
              <span>Application password</span>
              <input className="input" type="password" value={user.password} onChange={(e) => setUser({ ...user, password: e.target.value })} autoComplete="off" />
            </label>
          </div>
          <Lock>
            Kept encrypted on this computer.{" "}
            <button type="button" className="link" onClick={() => visit("/wp-admin/profile.php#application-passwords-section")}>
              Where do I make one?
            </button>
          </Lock>
          <div className="go-row">
            <Button type="submit" kind="primary" arrow disabled={saving}>
              {saving ? "Checking the password…" : "Connect in Basic mode"}
            </Button>
            <button type="button" className="link" onClick={() => (setNote(null), setBasic(false))}>
              Use the plugin instead
            </button>
          </div>
        </form>,
      );
    if (view === "ready")
      return card(
        "Connect through the plugin",
        <>
          <p>The site already has the plugin this app talks to. You sign in on your own site, in your browser.</p>
          {note ??
            (was === "plugin" && (
              <p className="callout ok">
                <Glyph name="check-circle" />
                <span>The plugin is there now.</span>
              </p>
            ))}
          <ol className="how">
            <li>
              <div>Sign in to the site as an administrator.</div>
            </li>
            <li>
              <div>
                Choose what this app may do, and check <b>This is my WP Sites HQ app</b>.
              </div>
            </li>
            <li>
              <div>
                Press <b>Connect</b>, then come back here.
              </div>
            </li>
          </ol>
          <div className="go-row">
            <Button kind="primary" arrow onClick={signIn}>
              Open the sign-in page
            </Button>
            {basicLink}
          </div>
          <Lock>Your password goes to your site. This app never sees it.{sent && " Your browser will ask for the folder password too."}</Lock>
        </>,
      );
    if (problem) return card(problem.fix?.title ?? problem.title, trouble(problem));
    if (view === "error")
      return card(
        "The check didn't start",
        <>
          <p>{error}</p>
          <div className="go-row">{recheck("primary")}</div>
        </>,
      );
    return card(
      "What you need",
      <>
        <p>The address, and a sign-in for an administrator of the site. Looking at the address changes nothing on the site.</p>
        <p>
          No site to hand?{" "}
          <button type="button" className="link" onClick={openDemo}>
            Look around with demo sites
          </button>
        </p>
      </>,
      true,
    );
  };

  /** The check stopped at this step: its own words, with the button that fits. */
  const trouble = (s: CheckStep) => {
    const fix = s.fix;
    const why = <p>{fix?.why ?? s.detail}</p>;
    if (s.id === "internet")
      return (
        <>
          <p>Nothing is wrong with the address. The app looks again by itself as soon as the connection is back.</p>
          <div className="go-row">
            <Button kind="primary" onClick={again}>
              Try now
              <Glyph name="refresh" />
            </Button>
            <Button onClick={openDemo}>Look around with demo sites</Button>
          </div>
          <p className="lockline">
            <Glyph name="info" />
            <span>The demo sites work without a connection.</span>
          </p>
        </>
      );
    const locked = shown!.found.folder === "needed" || shown!.found.folder === "wrong";
    if (locked)
      return (
        <form
          className="bare"
          noValidate
          onSubmit={(e) => {
            e.preventDefault();
            if (!sent) return setFolderNote("Enter both the username and the password.");
            start(asked);
          }}
        >
          {why}
          {(folderNote || shown!.found.folder === "wrong") && <Alert>{folderNote || s.detail}</Alert>}
          <div className="fields-in">
            <FolderFields value={folder} onChange={setFolder} />
          </div>
          <div className="go-row">
            <Button type="submit" kind="primary" arrow>
              Unlock and look again
            </Button>
          </div>
          <Lock>Kept encrypted on this computer. Your browser will ask for it once too.</Lock>
        </form>
      );
    if (s.id === "plugin" && fix?.acts.some((a) => a.do === "download_plugin"))
      return (
        <>
          {why}
          {was === "plugin" && (
            <p className="callout warning" role="status">
              <Glyph name="alert" />
              <span>
                <b>Still no answer from the plugin.</b> Is it activated? If you use a caching plugin, empty its cache, then check again.
              </span>
            </p>
          )}
          <Steps
            // The cache is the note above, once it can be the reason.
            steps={fix.steps.filter((t) => !t.startsWith("Already there?"))}
            under={{
              0: (
                <div className="row">
                  <Button small onClick={download}>
                    Download the plugin
                    <Glyph name="download" />
                  </Button>
                  <span role="status">
                    {zip && (
                      <button type="button" className="link" onClick={() => api.showFile(zip.path).catch(fail)}>
                        Saved. Show it in its folder
                      </button>
                    )}
                  </span>
                </div>
              ),
              1: (
                <Button small onClick={() => visit("/wp-admin/plugin-install.php?tab=upload")}>
                  Open that page on your site
                  <Glyph name="external" />
                </Button>
              ),
            }}
          />
          <div className="go-row">
            {recheck("primary")}
            {fix.acts.some((a) => a.do === "basic") && basicLink}
          </div>
        </>
      );
    const use = fix?.acts.find((a) => a.do === "use_address")?.value;
    // Nothing there to connect to: the address is the thing to change.
    const elsewhere = ["address", "name", "wordpress"].includes(s.id);
    const steps = fix?.steps ?? [];
    return (
      <>
        {why}
        {steps.length > 0 && (
          <Steps
            steps={steps}
            under={
              fix!.message
                ? {
                    [steps.length - 1]: (
                      <>
                        <div className="say-it">{fix!.message}</div>
                        <Button small onClick={() => copy(fix!.message!)}>
                          Copy the message
                          <Glyph name="copy" />
                        </Button>
                      </>
                    ),
                  }
                : undefined
            }
          />
        )}
        <div className="go-row">
          {use ? (
            <Button
              kind="primary"
              arrow
              onClick={() => {
                setUrl(use);
                start(use);
              }}
            >
              Use {bare(use)}
            </Button>
          ) : elsewhere ? (
            <Button kind="primary" onClick={change}>
              Change the address
            </Button>
          ) : (
            recheck("primary")
          )}
          {(use || elsewhere) && recheck()}
          {s.id === "version" && (
            <Button onClick={() => visit("/wp-admin/update-core.php")}>
              Open the site&rsquo;s updates page
              <Glyph name="external" />
            </Button>
          )}
          {s.id === "switch" && (
            <Button onClick={() => visit("/wp-admin/")}>
              Open the site&rsquo;s dashboard
              <Glyph name="external" />
            </Button>
          )}
          {["home", "secure", "redirect"].includes(s.id) && !use && <Button onClick={change}>Use another address</Button>}
        </div>
      </>
    );
  };

  return (
    <div className="ad">
      <h1 id="ob-h" tabIndex={-1}>
        Add your site
      </h1>
      <form
        noValidate
        onSubmit={(e) => {
          e.preventDefault();
          if (!looking) submit();
        }}
      >
        <label htmlFor="ob-url">Site address</label>
        <input
          ref={box}
          className="input"
          id="ob-url"
          value={url}
          onChange={(e) => {
            setUrl(e.target.value);
            setWrong("");
          }}
          placeholder="https://example.com"
          autoComplete="url"
          spellCheck={false}
          aria-invalid={!!wrong || undefined}
          aria-describedby="ob-url-err"
        />
        <Button type="submit" kind={view === "start" ? "primary" : undefined} aria-disabled={looking || undefined}>
          {looking ? "Looking" : view === "start" ? "Look at the site" : "Look again"}
        </Button>
        <span className="err" id="ob-url-err" role="alert">
          {wrong}
        </span>
      </form>
      <div className="ad-grid">
        <Facts check={check} looking={looking} basic={view === "basic" || (view === "connected" && here!.mode === "basic")} />
        {way()}
      </div>
    </div>
  );
}
