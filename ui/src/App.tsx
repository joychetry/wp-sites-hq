// SPDX-License-Identifier: GPL-3.0-or-later
// The shell: sidebar, top bar, page head, Ctrl K palette, theme.
import { Empty, PageError, Skeleton, Toaster, Tooltips, dismissAll, toast } from "./components/feedback";
import { Suspense, useEffect, useMemo, useRef, useState } from "react";
import { api, contentBlocked, hasTool, neverSignedIn, useAlerts, useAppUpdate, useInventory, useMonitors, usePlans, useSecurity, useSites, useRuns, type Alert, type Change, type CheckAsk, type ContentHit, type CoreStatus, type Site } from "./api";
import { useDensity, useTheme, type ThemeChoice } from "./theme";
import { ago, dayTime, time } from "./format";
import { needsYou } from "./reportruns";
import { AddSiteButton, Button, CmLogo, Glyph, HeadSlot, Kbd } from "./components/ui";
import { NAV_ICONS, Rail, SECTIONS, type Counts, type Section } from "./components/Rail";
import { Palette, PALETTE_KEYS, type Command } from "./components/Palette";
import { Select } from "./components/controls";
import { Page } from "./components/page";
import { AddSite, ANY_PLUGIN } from "./screens/AddSite";
import { Install, type InstallStart } from "./screens/Install";
import { attention, endings, heldOf, leaveGuard, nowOffline, OFFLINE, planTitle, securityFixes, summary, toFix, updatesOf, withMonitors } from "./fleet";
import { preload, prefetchIdle, SCREENS as S } from "./preload";
import { JobSheet, type PlanRow, type SheetState } from "./components/JobSheet";
import { ConnectionCheck, type CheckUse } from "./components/ConnectionCheck";
import { RestoreStrip } from "./components/Restore";
import { AlertsSheet } from "./components/AlertsSheet";
import { added, ImportSites } from "./components/ImportSites";
import { FirstVisit } from "./components/Setup";
import { DEMO_SAYS, useStart, type Open } from "./start";
import type { View } from "./screens/Matrix";
import type { ReportHead } from "./screens/Reports";

export type { CoreStatus };

/** What a palette find or another page opens a page on: a plugin or theme by name, a client, a post or page, a site's backups. */
type Pick = { name?: string; client?: number; post?: { siteId: number; type: string; postId: number }; backups?: number };

export { SECTIONS };

// The line under each page title.
const ABOUT: Record<Section, string> = {
  Overview: "What needs you across your sites, right now.",
  Sites: "See every site, open it, and keep its notes.",
  Updates: "Every pending update across your sites. Pick what to run, review exactly what changes, then run it.",
  Plugins: "Every plugin on every site in one grid. Open a cell to manage that plugin on that site.",
  Themes: "Every theme on every site in one grid. Open a cell to manage that theme on that site.",
  Content: "Posts, pages and anything else your sites publish, one site at a time.",
  Media: "Upload, describe and replace the files in a site's media library.",
  Users: "Every user on every site. Add people, change roles and remove them.",
  Comments: "Moderate every site's comments in one queue.",
  "Classic Monks": "Turn Classic Monks features on or off, site by site, change their settings and undo what changed.",
  "Site tools": "Broken links, emails, scheduled tasks and code snippets from Classic Monks Pro.",
  Monitoring: "Uptime and speed of every home page.",
  Security: "Known vulnerabilities across your sites, fixed in one place.",
  Backups: "Every site's files and database, kept encrypted on this computer.",
  Clients: "Who owns which sites, and what each one costs you and earns you.",
  Store: "WooCommerce sales and stock, site by site.",
  Reports: "A monthly report for each client, with your branding.",
  AI: "Confirm what AI agents plan, and choose which sites they may change.",
  Settings: "How the app looks and runs, its rules for updates and backups, and where alerts go.",
};
/** What a person may type for a page that is called something else. */
const PAGE_WORDS: Partial<Record<Section, string>> = {
  Overview: "home dashboard start to do",
  Sites: "websites list notes tags",
  Updates: "upgrade version new",
  Plugins: "extensions turn off activate deactivate delete roll back older version",
  Themes: "design template",
  Content: "posts pages articles write edit blog",
  Media: "images photos files pictures upload",
  Users: "people accounts password roles administrator",
  Comments: "spam approve reply",
  "Site tools": "broken links emails sent scheduled tasks cron snippets code",
  Monitoring: "uptime down speed certificate ssl domain expiry",
  Security: "vulnerabilities hacked scan safe",
  Backups: "restore copy save schedule undo exclude leave out",
  Clients: "customers costs charges hosting price renew invoice",
  Store: "woocommerce shop orders sales stock products",
  Reports: "pdf monthly client send email",
  AI: "agents claude cursor mcp chatgpt plans activity log",
  Settings: "options preferences",
};
/** The cards of Settings, by their id there. */
const CARDS: [string, string, string][] = [
  ["set-look", "Look: theme, density and text size", "dark light mode font bigger smaller appearance colours"],
  ["set-computer", "This computer: start with it", "autostart login tray background open"],
  ["set-backups", "Backup folder, recovery key, what is left out and how many are kept", "disk move restore encryption password delete old exclude leave zip file types folders"],
  ["set-data", "Your data", "export import file folder"],
  ["set-app", "Updates for WP Sites HQ", "new version upgrade app about"],
  ["set-rules", "Update rules", "ignore wait hours window schedule night automatic hold"],
  ["set-pictures", "Pictures of updates", "screenshots before after compare"],
  ["set-sources", "Data sources", "google search console seo agentedseo clicks reports"],
  ["set-notices", "Notices on your desktop", "notifications popup sound mute alerts"],
  ["set-channels", "Alerts by email, Slack, Discord or Telegram", "notifications elsewhere mail smtp webhook bot"],
  ["set-help", "Check this computer", "help problem broken support report bug"],
];
// Plugins and Themes read differently when grouped; the grid keeps ABOUT's line.
const GROUPED_ABOUT = (noun: string, view: Exclude<View, "grid">) =>
  view === "item"
    ? `Every ${noun} on every site, one at a time. Open a site to manage that ${noun} there.`
    : `Every site and its ${noun}s. Open a ${noun} to manage it on that site.`;
const CHECK_EVERY = 15 * 60;

const THEME_NEXT: Record<ThemeChoice, ThemeChoice> = { system: "light", light: "dark", dark: "system" };

// Pages that only make sense with a site that answers; the demo says so instead of showing an error.
const LIVE_ONLY: Section[] = ["Content", "Media", "Users", "Comments", "Classic Monks", "Site tools", "Backups", "Store", "Reports", "Settings"];

export default function App({ open: opened }: { open?: Open }) {
  const [section, setSectionNow] = useState<Section>(opened?.section ?? "Overview");
  const { at, save, demo, openDemo, leaveDemo } = useStart();
  // For people who come from an earlier version, until they go on to any page.
  const whatsNew = at.news && !demo;
  // The Plugins or Themes view, told by the screen, for the line under the title.
  const [mxView, setMxView] = useState<View>("grid");
  // A report being made takes over the page head: whose it is, and the way back to the list.
  const [report, setReport] = useState<ReportHead | null>(null);
  const reporting = !!report;
  useEffect(() => {
    // The page changed under the button that opened it: start at the new title.
    if (reporting) document.querySelector<HTMLElement>(".phead h1")?.focus();
  }, [reporting]);
  // Anything that would close the editor asks first while it has unsaved changes.
  const guarded = (go: () => void) => (leaveGuard.ask ? leaveGuard.ask(go) : go());
  // What a palette find opens its page on; any other way onto a page clears it.
  const [pick, setPick] = useState<Pick>({});
  const setSection = (s: Section, p: Pick = {}) =>
    guarded(() => {
      if (whatsNew) save({ news: false });
      setSectionNow(s);
      setPick(p);
    });
  const sectionRef = useRef(section);
  sectionRef.current = section;
  // Messages belong to the screen they came from; on another screen they would only cover it.
  useEffect(() => dismissAll(), [section]);
  const [status, setStatus] = useState<CoreStatus | null>(null);
  const [coreError, setCoreError] = useState<string | null>(null);
  // The card Settings opens at.
  const toCard = useRef<string | null>(null);
  const { sites, error, reload } = useSites();
  const { inventory } = useInventory();
  const { plans } = usePlans();
  const livePlans = (plans ?? []).filter((p) => !p.expired).length;
  const { reports } = useSecurity();
  const monitors = useMonitors();
  const { data: alerts, error: alertsError, reload: reloadAlerts } = useAlerts();
  const news = (alerts ?? []).filter((a) => !a.seen && !a.hidden).length;
  const toReview = (useRuns().data ?? []).filter(needsYou);
  const [alerting, setAlerting] = useState(false);
  const [sheet, setSheet] = useState<SheetState | null>(null);
  const [installing, setInstalling] = useState<boolean | InstallStart>(false);
  // Errors float as toasts, so the screen under them doesn't move.
  const setJobError = (text: string) => toast(text, { tone: "danger" });
  const [scopeChoice, setScope] = useState("");
  // The top bar's attention chip opens Sites on its Needs attention tab; any other way in opens All.
  const [sitesShow, setSitesShow] = useState<"any" | "attention" | "old">("any");
  // Overview's See all activity opens AI on its Activity tab.
  const [aiTab, setAiTab] = useState<"plans" | "activity">("plans");
  useEffect(() => {
    if (section !== "Sites") setSitesShow("any");
    if (section !== "AI") setAiTab("plans");
  }, [section]);
  const [focusId, setFocusId] = useState<number | null>(opened?.site ?? null);
  const [focusPlan, setFocusPlan] = useState<number | null>(null);
  const [palette, setPalette] = useState(false);
  const [adding, setAddingNow] = useState<{ again?: Site; first?: Site; use?: CheckUse } | null>(null);
  // A real site can't join the made-up ones: adding one leaves the demo first.
  const setAdding = (a: typeof adding) => (demo && a ? (a.again ? toast(DEMO_SAYS, { tone: "info" }) : leaveDemo("site")) : setAddingNow(a));
  const [importing, setImporting] = useState(false);
  // The connection check: what to check, or "ask" for an address first.
  const [connecting, setConnecting] = useState<CheckAsk | "ask" | null>(null);
  const [checking, setChecking] = useState(false);
  const [headSlot, setHeadSlot] = useState<HTMLDivElement | null>(null);
  const { choice, setChoice } = useTheme();
  const { density, setDensity } = useDensity();

  useEffect(() => {
    api.status().then(setStatus, (e) => setCoreError(String(e)));
  }, []);

  // The app checks at start and every six hours; one note per new version, however often it checks.
  const update = useAppUpdate().data;
  const told = useRef<string | null>(null);
  useEffect(() => {
    const v = update?.found?.version;
    if (!v || told.current === v) return;
    told.current = v;
    toast(`WP Sites HQ ${v} is out.`, {
      tone: "info",
      stay: true,
      action: {
        label: "See what's new",
        run: () => {
          toCard.current = "set-app";
          setSection("Settings");
        },
      },
    });
  }, [update?.found?.version]);
  // A job the app closed in the middle of: said until someone looks, as nobody watched how it ended.
  useEffect(() => {
    const SEEN = "mc-closed-job";
    api.jobs().then(
      (jobs) => {
        const job = (jobs ?? []).find((j) => j.id > Number(localStorage.getItem(SEEN) ?? 0) && j.items.some((i) => i.message.includes("WP Sites HQ closed")));
        if (!job) return;
        toast(`WP Sites HQ closed before “${job.title}” finished.`, {
          tone: "warning",
          stay: true,
          action: {
            label: "See what happened",
            run: () => {
              localStorage.setItem(SEEN, String(job.id));
              setSheet({ title: job.title, jobId: job.id });
            },
          },
        });
      },
      () => {},
    );
  }, []);
  // Installing by itself: once downloaded, try now and each minute after. Never over unsaved edits; the core
  // also says no while the setting is off or a job or site change runs.
  useEffect(() => {
    if (!update?.ready) return;
    const go = () => !leaveGuard.ask && api.updateInstall(true).catch(() => {});
    go();
    const t = setInterval(go, 60_000);
    return () => clearInterval(t);
  }, [update?.ready]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((p) => !p);
      }
      const t = e.target as HTMLElement;
      // A adds a site from the Overview too (Sites has its own keys).
      if (
        e.key === "a" &&
        sectionRef.current === "Overview" &&
        !e.ctrlKey && !e.metaKey && !e.altKey && !e.defaultPrevented &&
        !["INPUT", "TEXTAREA", "SELECT"].includes(t.tagName) &&
        !document.querySelector('[aria-modal="true"]')
      ) {
        e.preventDefault();
        if (demo) leaveDemo("site");
        else setAdding({});
      }
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [demo]);

  // Once the sites are in, the likely next pages load while the app is idle, so a click opens them at once.
  const sitesIn = sites !== null;
  useEffect(() => {
    if (sitesIn) return prefetchIdle(section);
  }, [sitesIn]);

  const all = useMemo(() => withMonitors(sites ?? [], monitors ?? []), [sites, monitors]);
  const offline = (monitors ?? []).some((m) => m.offline);
  const groups = useMemo(() => [...new Set(all.flatMap((s) => (s.group ? [s.group] : [])))].sort(), [all]);
  // A group that no longer has sites falls back to all sites instead of an empty app.
  const scope = groups.includes(scopeChoice) ? scopeChoice : "";
  const scoped = scope ? all.filter((s) => s.group === scope) : all;
  const lastCheck = Math.max(0, ...all.map((s) => s.checked_at ?? 0)) || null;
  // A check that is already due shows the next round, never a time in the past.
  const nextCheck = lastCheck
    ? time(Math.max(lastCheck + CHECK_EVERY, Date.now() / 1000 + 60))
    : null;
  const nextAt = `${nextCheck ? `Next check at ${nextCheck}.` : "Checks every 15 minutes."} Checks run only while WP Sites HQ is open or in the tray.`;
  const checkedTip = `${lastCheck ? `Last checked: ${dayTime(lastCheck)}. ` : ""}${offline ? "Checks start again when this computer is online." : nextAt}`;
  const needs = scoped.filter((s) => attention(s)).length;
  const { lead, rest } = summary(scoped, offline);
  const inv = inventory ?? new Map();
  const waiting = scoped.flatMap((s) => updatesOf(s, inv.get(s.id)));
  const down = scoped.filter((s) => s.monitor?.up === false).length;
  const inScope = new Set(scoped.map((s) => s.id));
  const scopedReports = (reports ?? []).filter((r) => inScope.has(r.site_id));
  const vulnerable = securityFixes(scopedReports);
  const advisories = scopedReports.reduce((n, r) => n + r.vulnerabilities.length, 0);
  const ending = endings(scoped, monitors ?? []).length;
  const approvals = scoped.reduce((n, s) => n + (Number(s.capabilities.pending_approvals) || 0), 0);
  // The summary looks at uptime; open problems join it, so it never calls a site healthy next to a known vulnerability.
  const open = [
    ending && `${ending === 1 ? "One certificate or domain ends" : `${ending} certificates and domains end`} soon.`,
    vulnerable && `${vulnerable === 1 ? "One security fix is" : `${vulnerable} security fixes are`} needed.`,
    approvals + livePlans && `${approvals + livePlans === 1 ? "One decision waits" : `${approvals + livePlans} decisions wait`} on you.`,
  ].filter(Boolean);
  const sentence = [open.length ? lead.replace(/ healthy\.$/, " up.") : lead, rest, ...open].filter(Boolean).join(" ");
  const ofKind = (k: string) => new Set(waiting.filter((w) => w.kind === k).map((w) => w.name)).size;
  // The design's sidebar counts: what waits on each page, amber where something is wrong.
  const counts: Counts = Object.fromEntries(
    (
      [
        ["Overview", toFix(needs, ending, vulnerable, livePlans, waiting.length, toReview.length), "to do", true],
        ["Sites", needs, needs === 1 ? "site needs attention" : "sites need attention", true],
        ["Updates", waiting.length, "waiting"],
        ["Plugins", ofKind("Plugin"), "with an update waiting"],
        ["Themes", ofKind("Theme"), "with an update waiting"],
        ["Classic Monks", approvals, "waiting for approval"],
        ["Monitoring", down, "down", true],
        ["Security", advisories, advisories === 1 ? "security problem" : "security problems", true],
        ["AI", livePlans, livePlans === 1 ? "plan to confirm" : "plans to confirm"],
        ["Reports", toReview.length, toReview.length === 1 ? "report waits for you" : "reports wait for you"],
      ] as const
    )
      .filter(([, n]) => n > 0)
      .map(([s, n, say, alert]) => [s, { n, say, alert }]),
  );

  const plan = (title: string, rows: PlanRow[], start: "plan" | "confirm" | "run" = "plan", danger?: boolean, onBack?: () => void, backLabel?: string, intro?: string) =>
    setSheet({ title, rows, start, danger, onBack, backLabel, intro });
  const runNow = async (title: string, changes: Change[]) => {
    try {
      const job = await api.startJob(title, changes);
      setSheet({ title, jobId: job.id });
    } catch (e) {
      setJobError(`${title}: ${e}`);
    }
  };

  const openSite = (id: number) => {
    setFocusId(id);
    setSection("Sites");
  };
  const checkAll = async () => {
    setChecking(true);
    await api.check().then(
      async () => ((await nowOffline()) ? toast(OFFLINE, { tone: "info" }) : toast(`Checked ${all.length === 1 ? "your site" : `all ${all.length} sites`}.`)),
      (e) => setJobError(`Check all sites: ${e}`),
    );
    setChecking(false);
  };
  const checkOne = (s: Site) =>
    api.check(s.id).then(async () => void ((await nowOffline()) && toast(OFFLINE, { tone: "info" })), (e) => void setJobError(`Check ${s.name}: ${e}`));
  // A post or page found in the palette opens in the editor on Content, as Content would open it.
  const openPost = async (h: ContentHit) => {
    const s = all.find((x) => x.id === h.site_id);
    if (!s) return toast("That site is no longer in WP Sites HQ.", { tone: "danger" });
    if (!scoped.includes(s)) setScope("");
    const post = { siteId: s.id, type: h.post_type, postId: h.id };
    // A site that can't be edited now still opens on Content, which says why and how to fix it.
    if (contentBlocked(s)) return setSection("Content", { post });
    const type = (await api.postTypes(s.id).catch(() => [])).find((t) => t.name === h.post_type);
    if (type) setSection("Content", { post });
    else toast(`Couldn't open it here. Open it on Content for ${s.name}.`, { tone: "danger" });
  };
  const login = (s: Site) => api.login(s.id).catch((e) => setJobError(`Log in to ${s.name}: ${e}`));
  // An alert may be about a site outside the group shown: the page it opens must have it.
  const openCard = (id: string) => {
    const there = document.getElementById(id);
    if (there) return there.scrollIntoView?.({ block: "start" });
    toCard.current = id;
    setSection("Settings");
  };
  const actOn = (a: Alert) => {
    setAlerting(false);
    if (a.kind === "sign_in") return signInAgain(a.site_id!);
    if (a.kind === "channel") return openCard("set-channels");
    if (a.kind === "report") return setSection("Reports");
    if (a.kind === "looks" && a.job != null)
      return void api.job(a.job).then((j) => setSheet({ title: j.title, jobId: j.id }), (e) => setJobError(`${a.title}: ${e}`));
    if (!scoped.some((s) => s.id === a.site_id)) guarded(() => setScope(""));
    if (a.kind === "broke") return openSite(a.site_id!);
    if (a.kind === "missed") return setSection("Updates");
    if (a.kind === "backup") return setSection("Backups");
    setSection(a.kind === "vulnerability" ? "Security" : "Monitoring");
  };
  // A site from a list has nothing to renew yet: it is added for real by its first sign-in.
  const signIn = (s: Site) => setAdding(neverSignedIn(s) ? { first: s } : { again: s });
  const signInAgain = (id: number) => {
    const site = all.find((s) => s.id === id);
    if (site) signIn(site);
  };

  // Any screen can ask for these (components/feedback.tsx Blocked).
  useEffect(() => {
    const again = (e: Event) => signInAgain((e as CustomEvent<number>).detail);
    const open = (e: Event) => openSite((e as CustomEvent<number>).detail);
    window.addEventListener("wpshq:sign-in-again", again);
    window.addEventListener("wpshq:open-site", open);
    return () => {
      window.removeEventListener("wpshq:sign-in-again", again);
      window.removeEventListener("wpshq:open-site", open);
    };
  });

  const commands: Command[] = [
    { id: "add", group: "Actions", label: "Add a site", words: "connect new website", keys: "A", icon: "plus", run: () => setAdding({}) },
    { id: "check", group: "Actions", label: "Check all sites", words: "refresh uptime", icon: "refresh", run: checkAll },
    ...(demo
      ? []
      : [
          { id: "import-sites", group: "Actions", label: "Import a list of sites", words: "csv mainwp file", icon: "upload" as const, run: () => setImporting(true) },
          {
            id: "setup-list",
            group: "Actions",
            label: "Show the setup list on Overview",
            icon: "check-circle" as const,
            run: () => {
              save({ hidden: false });
              setSection("Overview");
            },
          },
          { id: "first-steps", group: "Actions", label: "Go through the first steps again", hint: "Setup", icon: "history" as const, run: () => guarded(() => save({ step: "welcome", url: "", site_id: null, hidden: false })) },
        ]),
    { id: "check-connection", group: "Actions", label: "Check a connection", words: "test problem error can't connect why", icon: "plug", run: () => setConnecting("ask") },
    {
      id: "update-all",
      group: "Actions",
      label: waiting.length ? `Update everything waiting (${waiting.length})` : "Update everything waiting (nothing now)",
      icon: "download",
      run: () => (waiting.length ? plan(planTitle(waiting), [...waiting, ...scoped.flatMap((s) => heldOf(s, inv.get(s.id)))]) : setSection("Updates")),
    },
    { id: "install", group: "Actions", label: "Install a plugin", words: "add zip", icon: "plug", run: () => setInstalling(true) },
    {
      id: "scan",
      group: "Actions",
      label: "Scan all sites for security problems", words: "vulnerability check safe",
      icon: "shield",
      run: () =>
        api.scanSecurity().then(
          () => toast("Scanned your sites. Security shows what it found.", { action: { label: "Open Security", run: () => setSection("Security") } }),
          (e) => setJobError(`Security scan: ${e}`),
        ),
    },
    {
      id: "read",
      group: "Actions",
      label: "Refresh plugin and theme lists",
      icon: "package",
      run: () => api.refreshInventory().then(() => toast("Refreshed the plugin and theme lists."), (e) => setJobError(`Refresh plugin and theme lists: ${e}`)),
    },
    {
      id: "theme",
      group: "Actions",
      label: `Switch theme (now ${choice === "system" ? "the same as your computer" : choice})`,
      icon: choice === "dark" ? "moon" : choice === "light" ? "sun" : "monitor",
      run: () => setChoice(THEME_NEXT[choice]),
    },
    {
      id: "density",
      group: "Actions",
      label: density === "compact" ? "Use comfortable rows" : "Use compact rows",
      icon: "sliders",
      run: () => setDensity(density === "compact" ? "comfortable" : "compact"),
    },
    ...(plans ?? []).filter((p) => !p.expired).map((p) => ({
      id: `plan-${p.id}`,
      group: "Actions",
      label: `Review the AI agent's plan: ${p.title}`,
      icon: "sparkle" as const,
      run: () => {
        setFocusPlan(p.id);
        setSection("AI");
      },
    })),
    ...all.map((s) => ({
      id: `site-${s.id}`,
      group: "Sites",
      label: s.name,
      hint: s.url.replace(/^https?:\/\//, ""),
      site: s,
      run: () => openSite(s.id),
    })),
    ...all
      .filter((s) => hasTool(s, "create-login-link") && !s.sign_in_again)
      .map((s) => ({ id: `login-${s.id}`, group: "Sites", label: `Log in to ${s.name}'s dashboard`, icon: "dashboard" as const, run: () => login(s) })),
    ...all
      .filter((s) => s.sign_in_again)
      .map((s) => ({ id: `again-${s.id}`, group: "Sites", label: `Sign in to ${s.name}${neverSignedIn(s) ? "" : " again"}`, icon: "login" as const, run: () => signInAgain(s.id) })),
    ...SECTIONS.map((s) => ({ id: `go-${s}`, group: "Pages", label: `Go to ${s}`, words: PAGE_WORDS[s], icon: NAV_ICONS[s] ?? undefined, run: () => setSection(s) })),
    ...CARDS.map(([id, label, words]) => ({ id, group: "Settings", label, words, icon: "gear" as const, run: () => openCard(id) })),
  ];

  // Counts, status pills and the generated summary only once the sites have loaded and the core is up.
  const live = !!sites && !coreError && !error;
  let body;
  if (coreError) {
    body = (
      <div className="empty" role="alert">
        <span className="danger-disc" aria-hidden="true">
          <Glyph name="alert" />
        </span>
        <h2>WP Sites HQ couldn't start</h2>
        <p>{coreError}</p>
        <p>
          <b>Nothing was changed.</b> If that doesn't help you on, close WP Sites HQ and open it again, or restart the computer.
        </p>
        <Button onClick={() => location.reload()}>
          Try again
          <Glyph name="refresh" />
        </Button>
      </div>
    );
  } else if (error) {
    body = (
      <div className="empty" role="alert">
        <span className="danger-disc" aria-hidden="true">
          <Glyph name="alert" />
        </span>
        <h2>Your sites didn't load</h2>
        <p>
          <b>Nothing was changed.</b> Try again; if it keeps happening, close WP Sites HQ and open it again.
        </p>
        <Button onClick={reload}>
          Try again
          <Glyph name="refresh" />
        </Button>
        <p className="dim detail">Details: {error}</p>
      </div>
    );
  } else if (!sites) {
    body = (
      <Skeleton label="Loading your sites" />
    );
  } else if (whatsNew) {
    body = <S.News onOpen={setSection} />;
  } else if (demo && LIVE_ONLY.includes(section)) {
    body = (
      <Page>
        <section className="card">
          <Empty
            picture="sites"
            title={`The demo has no ${section} page`}
            action={
              <Button kind="primary" arrow onClick={() => leaveDemo("site")}>
                Add your first site
              </Button>
            }
          >
            <p>The demo sites don&rsquo;t exist, so there is nothing to show here. This page fills in with a site of your own.</p>
          </Empty>
        </section>
      </Page>
    );
  } else if (all.length === 0 && !["Overview", "Sites", "Settings", "AI", "Clients", "Reports", "Backups"].includes(section)) {
    body = (
      <Page>
        <section className="card">
          <Empty
            picture="sites"
            title="No sites yet"
            action={<AddSiteButton onClick={() => setAdding({})} />}
          >
            <p>This page fills in once you add one. {ANY_PLUGIN} Or use Basic mode on any WordPress 7.1 site.</p>
          </Empty>
        </section>
      </Page>
    );
  } else if (section === "Overview") {
    body = (
      <S.Overview
        sites={scoped}
        waiting={waiting}
        plans={plans ?? []}
        reports={reports ?? []}
        monitors={monitors ?? []}
        toReview={toReview}
        onOpen={openSite}
        onCheck={checkOne}
        onSignInAgain={signInAgain}
        onAdd={() => save({ step: "site" })}
        onDemo={openDemo}
        onSetup={(to) => (to === "add" ? save({ step: "site" }) : to === "import" ? setImporting(true) : setSection(to))}
        onGo={(s) => (s === "Activity" ? (setAiTab("activity"), setSection("AI")) : setSection(s))}
      />
    );
  } else if (section === "Sites") {
    body = (
      <S.Sites
        key={sitesShow}
        show={sitesShow}
        sites={scoped}
        groups={groups}
        focusId={focusId}
        setFocusId={setFocusId}
        onAdd={() => setAdding({})}
        onSignInAgain={signIn}
        onFindOut={(s) => setConnecting({ siteId: s.id })}
        onUpdates={() => setSection("Updates")}
        onBackups={(s) => setSection("Backups", { backups: s.id })}
      />
    );
  } else if (section === "Updates") {
    body = <S.Updates sites={scoped} inventory={inv} reports={reports ?? []} onPlan={(t, r) => plan(t, r)} onJob={(j) => setSheet({ title: j.title, jobId: j.id })} />;
  } else if (section === "Plugins" || section === "Themes") {
    body = (
      <S.Matrix
        key={section + (pick.name ?? "")}
        filter={pick.name}
        kind={section === "Plugins" ? "plugins" : "themes"}
        sites={scoped}
        inventory={inv}
        onPlan={plan}
        onRun={runNow}
        onInstall={() => setInstalling(section === "Themes" ? { theme: true } : true)}
        onView={setMxView}
      />
    );
  } else if (section === "Content") {
    body = <S.Content key={pick.post ? `${pick.post.siteId}-${pick.post.postId}` : ""} sites={scoped} start={pick.post} onPlan={plan} />;
  } else if (section === "Media") {
    body = <S.Media sites={scoped} />;
  } else if (section === "Users") {
    body = <S.Users sites={scoped} />;
  } else if (section === "Comments") {
    body = <S.Comments sites={scoped} />;
  } else if (section === "Classic Monks") {
    body = <S.ClassicMonks sites={scoped} onAi={() => setSection("AI")} />;
  } else if (section === "Site tools") {
    body = <S.SiteTools sites={scoped} offline={offline} onSettings={() => setSection("Classic Monks")} />;
  } else if (section === "Monitoring") {
    body = <S.Monitoring sites={scoped} monitors={monitors ?? []} />;
  } else if (section === "Security") {
    body = <S.Security sites={scoped} reports={reports ?? []} inventory={inv} onPlan={(t, r) => plan(t, r)} />;
  } else if (section === "Backups") {
    body = <S.Backups key={pick.backups} sites={scoped} everySite={scoped.length === all.length} open={pick.backups} onAdd={() => setAdding({})} />;
  } else if (section === "Clients") {
    body = <S.Clients key={pick.client} sites={all} focus={pick.client} onSettings={() => openCard("set-channels")} />;
  } else if (section === "Store") {
    body = <S.Store sites={scoped} onPlan={plan} />;
  } else if (section === "Reports") {
    // Every site, whatever the bar shows: a client's report with a site left out would mislead.
    body = <S.Reports sites={all} onHead={setReport} onAdd={() => setAdding({})} onClients={() => setSection("Clients")} onSecurity={() => setSection("Security")} onSettings={() => openCard("set-channels")} />;
  } else if (section === "AI") {
    body = <S.Ai tab={aiTab} sites={all} plans={plans ?? []} focusPlan={focusPlan} onWatch={(job) => setSheet({ title: job.title, jobId: job.id })} onApprovals={() => setSection("Classic Monks")} />;
  } else {
    body = <S.Settings toCard={toCard} theme={choice} setTheme={setChoice} density={density} setDensity={setDensity} onReports={() => setSection("Reports")} onCheck={() => setConnecting({})} sites={all} inventory={inv} onPlan={(t, r) => plan(t, r, "confirm")} />;
  }

  return (
    <div className="app">
      <a className="skip" href="#content">
        Skip to content
      </a>
      <Rail section={section} onGo={setSection} onPoint={(s) => preload(s, scoped)} counts={live ? counts : {}} version={status?.version} choice={choice} setChoice={setChoice} />
      <div className="main">
        <header className="top">
          {live && (
            <div className="scope-field">
              <Select className="scope sm" value={scope} onChange={(e) => guarded(() => setScope(e.target.value))} aria-label="Sites to show">
                <option value="">All sites ({all.length})</option>
                {groups.map((g) => (
                  <option key={g} value={g}>
                    {g} ({all.filter((s) => s.group === g).length})
                  </option>
                ))}
              </Select>
            </div>
          )}
          {live && sites.length > 0 && (
            <p className="fresh" role="status">
              {checking ? (
                <span className="pill">
                  <span className="pulse on" aria-hidden="true" />
                  Checking
                </span>
              ) : offline ? (
                <span className="pill" tabIndex={0} data-tip={checkedTip}>
                  <Glyph name="unplug" />
                  Offline, checks paused
                  <span className="sr-only">. {checkedTip}</span>
                </span>
              ) : lastCheck ? (
                <span className="pill" tabIndex={0} data-tip={checkedTip}>
                  <span className="pulse" aria-hidden="true" />
                  <span aria-hidden="true">Checked {ago(lastCheck)}</span>
                  <span className="sr-only">{checkedTip}</span>
                </span>
              ) : (
                <span className="pill" tabIndex={0} data-tip={checkedTip}>
                  <span className="pulse" aria-hidden="true" />
                  Not checked yet
                  <span className="sr-only">. {checkedTip}</span>
                </span>
              )}
              {needs > 0 && (
                <button
                  type="button"
                  className="pill warning"
                  onClick={() => {
                    setSitesShow("attention");
                    setSection("Sites");
                  }}
                >
                  {needs} {needs === 1 ? "site needs" : "sites need"} attention
                  <span className="sr-only">, show on Sites</span>
                  <Glyph name="alert" />
                </button>
              )}
            </p>
          )}
          <div className="top-end">
            <button type="button" className="kbar" aria-keyshortcuts={PALETTE_KEYS === "⌘K" ? "Meta+K" : "Control+K"} data-tip={`Search or run a command (${PALETTE_KEYS})`} onClick={() => setPalette(true)}>
              <Glyph name="search" />
              <span>Search or run a command</span>
              <Kbd>{PALETTE_KEYS}</Kbd>
            </button>
            <button type="button" className="icon-btn bell" aria-label={news ? `Alerts, ${news} new` : "Alerts"} aria-haspopup="dialog" data-tip="Alerts" onClick={() => setAlerting(true)}>
              {news > 0 && (
                <span className="n" aria-hidden="true">
                  {news > 99 ? "99+" : news}
                </span>
              )}
              <Glyph name="bell" />
            </button>
            {live && sites.length > 0 && (
              // The page head holds each page's main action, so this is the same plain button on every page.
              <Button disabled={checking} data-tip={checking ? undefined : "Check all sites"} onClick={checkAll}>
                <span>{checking ? "Checking" : "Check all sites"}</span>
                <Glyph name="refresh" />
              </Button>
            )}
          </div>
        </header>
        {demo && (
          <div className="demo" role="region" aria-label="Demo sites">
            <b>Demo sites</b>
            <span>These sites are made up. Nothing is sent anywhere, and nothing stays when you leave.</span>
            <Button small onClick={() => leaveDemo()}>
              Leave the demo
            </Button>
            <Button small kind="primary" arrow onClick={() => leaveDemo("site")}>
              Add your first site
            </Button>
          </div>
        )}
        {live && <RestoreStrip />}
        <main className="body" id="content" tabIndex={-1}>
          <header className="phead">
            <div className={section === "Classic Monks" ? "marked" : undefined}>
              {section === "Classic Monks" && <CmLogo />}
              {report && (
                <Button small back className="ghost crumb" onClick={report.back}>
                  Back to all reports
                </Button>
              )}
              <h1 tabIndex={report ? -1 : undefined}>{whatsNew ? "What's new in version 1" : (report?.title ?? section)}</h1>
              <p>
                {whatsNew ? "You updated from an earlier version. Your sites, sign-ins and settings are as you left them." : report?.about ?? (section === "Overview" && all.length > 0 && live
                  ? sentence
                  : (section === "Plugins" || section === "Themes") && mxView !== "grid"
                    ? GROUPED_ABOUT(section === "Plugins" ? "plugin" : "theme", mxView)
                    : section === "Overview" && live
                      ? "Add a site and this page shows what needs you."
                      : ABOUT[section])}
              </p>
            </div>
            <div className="phead-acts" ref={setHeadSlot}>
              {whatsNew && live && (
                <Button kind="primary" arrow onClick={() => setSection("Overview")}>
                  Go to Overview
                </Button>
              )}
              {!whatsNew && section === "Overview" && all.length > 0 && live && <AddSiteButton onClick={() => setAdding({})} />}
            </div>
          </header>
          <HeadSlot.Provider value={headSlot}>
            <Suspense
              fallback={
                <div className="page-loading">
                  <Skeleton label={`Loading ${section}`} />
                </div>
              }
            >
              {live && all.length > 0 && !whatsNew && !report && <FirstVisit page={section} />}
              <PageError key={whatsNew ? "news" : section}>{body}</PageError>
            </Suspense>
          </HeadSlot.Provider>
        </main>
      </div>
      {palette && (
        <Palette
          commands={commands}
          onClose={() => setPalette(false)}
          sites={all}
          inventory={inv}
          onLocal={(h) => (h.siteId ? openSite(h.siteId) : h.clientId ? setSection("Clients", { client: h.clientId }) : setSection(h.kind, { name: h.label }))}
          onPost={openPost}
        />
      )}
      {alerting && <AlertsSheet alerts={alerts} error={alertsError} reload={reloadAlerts} offline={offline} onAct={actOn} onClose={() => setAlerting(false)} />}
      {sheet && (
        <JobSheet
          key={"jobId" in sheet ? sheet.jobId : sheet.title} state={sheet}
          sites={all}
          inventory={inv}
          onShowOld={() => {
            setSheet(null);
            setSitesShow("old");
            setSection("Sites");
          }}
          onClose={() => setSheet(null)}
        />
      )}
      {installing && (
        <Install
          sites={scoped}
          inventory={inv}
          start={typeof installing === "object" ? installing : undefined}
          onClose={() => setInstalling(false)}
          onPlan={(t, r, back) => {
            setInstalling(false);
            plan(t, r, "confirm", false, () => setInstalling(back), "Back to the sites");
          }}
        />
      )}
      <Toaster />
      <Tooltips />
      {connecting && (
        <ConnectionCheck
          start={connecting === "ask" ? null : connecting}
          onUse={(use, asked) => setAdding({ use: { url: asked.url, ...use } })}
          onClose={() => setConnecting(null)}
        />
      )}
      {importing && (
        <ImportSites
          onClose={() => setImporting(false)}
          onAdded={(n) => {
            setImporting(false);
            toast(added(n), { action: { label: "Open Sites", run: () => setSection("Sites") } });
          }}
        />
      )}
      {adding && (
        <AddSite
          key={(adding.again ?? adding.first)?.id}
          again={adding.again}
          first={adding.first}
          use={adding.use}
          onClose={() => setAdding(null)}
          onDone={(site) => {
            // Sites from a list are signed in to one after the other, until the person closes the form.
            const next = adding.first && all.find((s) => neverSignedIn(s) && s.id !== site.id);
            if (next) toast(`${site.name} is signed in.`);
            if (next) return setAdding({ first: next });
            setAdding(null);
            openSite(site.id);
          }}
        />
      )}
    </div>
  );
}
