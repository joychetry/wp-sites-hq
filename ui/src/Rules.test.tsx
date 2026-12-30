// SPDX-License-Identifier: GPL-3.0-or-later
// Update rules on every screen: what is held stays out of every count and every start button, and says why.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import { JobSheet, type PlanRow } from "./components/JobSheet";
import { draftOf, draftProblem, rulesWords } from "./components/RuleFields";
import { HeadSlot } from "./components/ui";
import { NO_RULES } from "./demo";
import { heldBy, heldOf, inWindow, updatesOf } from "./fleet";
import { startsAt } from "./format";
import { Matrix } from "./screens/Matrix";
import { Security } from "./screens/Security";
import { Settings } from "./screens/Settings";
import { Sites } from "./screens/Sites";
import { Updates } from "./screens/Updates";
import { site } from "./test-fixtures";
import type { Action, AppSettings, Held, Item, Job, JobItem, Rule, SecurityReport, SiteInventory } from "./api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
/** Answers by command; anything else is null. Gives the calls back. */
function core(answers: Record<string, unknown> = {}) {
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = answers[cmd];
    return typeof a === "function" ? a(args) : (a ?? null);
  });
  return (cmd: string) => mockInvoke.mock.calls.filter(([c]) => c === cmd).map(([, a]) => a as Record<string, unknown>);
}
beforeEach(() => void core());
afterEach(() => {
  mockInvoke.mockReset();
  localStorage.clear();
});

const TOOLS = ["update-plugin", "rollback-plugin", "list-plugin-versions", "deactivate-plugin", "uninstall-plugin", "set-plugin-auto-update", "update-theme", "update-core"];
const caps = { operator: true, abilities: TOOLS };
const A = site({ id: 1, name: "Alpha", capabilities: caps });
const B = site({ id: 2, name: "Beta", capabilities: caps });
const WOO = "woocommerce/woocommerce.php";
const SEO = "seo/seo.php";
const IGNORED: Held = { by: "ignored", reason: "Ignored by you", fixes: false, rules: [7] };
const WAITS: Held = { by: "waits", reason: "Waits until 30 December", until: "2026-12-30", fixes: false };
const woo = (over: Partial<Item> = {}): Item => ({ id: WOO, name: "WooCommerce", version: "9.1", active: true, auto_update: false, update: "9.1.2", ...over });
const seo = (over: Partial<Item> = {}): Item => ({ id: SEO, name: "SEO", version: "1.0", active: true, auto_update: false, update: "1.1", ...over });
const inv = (site_id: number, over: Partial<SiteInventory["inventory"]> = {}): SiteInventory => ({
  site_id,
  fetched_at: Math.floor(Date.now() / 1000) - 60,
  inventory: { wordpress: "7.1.3", wordpress_update: null, plugins: [], themes: [], translations: 0, updates_known: true, needs_credentials: false, ...over },
});
const map = (...list: SiteInventory[]) => new Map(list.map((i) => [i.site_id, i]));
/** Alpha: WooCommerce ignored, SEO ready, WordPress ready. Beta: WooCommerce ready, SEO waits. */
const MIXED = map(inv(1, { wordpress_update: "7.1.4", plugins: [woo({ held: IGNORED }), seo()] }), inv(2, { plugins: [woo(), seo({ held: WAITS })] }));
const vulnReport = (site_id: number): SecurityReport => ({
  site_id, checked_at: 0, abandoned: [], checksums: null, notes: [],
  vulnerabilities: [{ kind: "plugin", id: WOO, name: "WooCommerce", installed: "9.1", title: "WooCommerce < 9.1.2 - Stored XSS", severity: "high", fixed_in: "9.1.2", link: null }],
});
const withHead = (ui: React.ReactNode) => render(<HeadSlot.Provider value={document.body}>{ui}</HeadSlot.Provider>);
const press = (name: string | RegExp, within_: HTMLElement = document.body) => fireEvent.click(within(within_).getByRole("button", { name }));
const menu = (label: string, item: string) => {
  press(label);
  fireEvent.click(screen.getByRole("menuitem", { name: item }));
};
const actions = (rows: PlanRow[]) => rows.map((r) => `${r.change.site_id}:${r.change.action.do}`);

test("held updates are apart from the ones that count, and everything that changes a version has a window", () => {
  expect(updatesOf(A, MIXED.get(1)).map((r) => r.name)).toEqual(["WordPress", "SEO"]);
  expect(heldOf(A, MIXED.get(1)).map((r) => r.name)).toEqual(["WooCommerce"]);
  expect(heldBy({ site_id: 1, action: { do: "update_plugin", plugin: WOO } }, MIXED)).toBe(IGNORED);
  expect(heldBy({ site_id: 1, action: { do: "deactivate_plugin", plugin: WOO } }, MIXED)).toBeNull();
  const core = map(inv(1, { wordpress_update: "7.1.4", wordpress_held: WAITS, themes: [{ ...woo({ id: "t", held: IGNORED }) }] }));
  expect(heldBy({ site_id: 1, action: { do: "update_core" } }, core)).toBe(WAITS);
  expect(heldBy({ site_id: 1, action: { do: "update_theme", theme: "t" } }, core)).toBe(IGNORED);
  expect(updatesOf(A, core.get(1))).toEqual([]);
  const zip = (overwrite: boolean): Action => ({ do: "install_zip", file: "f", name: "n", kind: "plugin", activate: false, overwrite });
  expect([zip(true), { do: "update_translations" }, { do: "rollback_theme", theme: "t", version: "1" }].every((a) => inWindow(a as Action))).toBe(true);
  expect([zip(false), { do: "deactivate_plugin", plugin: WOO }].some((a) => inWindow(a as Action))).toBe(false);
});

test("times are said the way a person would", () => {
  const at = (s: string) => new Date(s).getTime() / 1000;
  const evening = new Date("2026-12-28T21:00:00"); // a Monday
  expect(startsAt(at("2026-12-29T02:00:00"), evening)).toBe("tonight at 02:00");
  expect(startsAt(at("2026-12-28T23:00:00"), evening)).toBe("tonight at 23:00");
  expect(startsAt(at("2026-12-29T14:00:00"), evening)).toBe("tomorrow at 14:00");
  expect(startsAt(at("2026-12-30T02:00:00"), evening)).toBe("Wednesday 02:00");
  expect(startsAt(at("2027-01-05T02:00:00"), evening)).toBe("5 Jan 2027, 02:00");
  const night = new Date("2026-12-28T01:00:00");
  expect(startsAt(at("2026-12-28T02:00:00"), night)).toBe("tonight at 02:00");
  expect(startsAt(at("2026-12-29T02:00:00"), night)).toBe("tomorrow at 02:00");
  expect(startsAt(at("2026-12-28T14:00:00"), night)).toBe("today at 14:00");
});

test("Updates: held ones are out of the count, on hold with their reason, and can be let through", async () => {
  const rule: Rule = { id: 7, site_id: null, kind: "plugin", package: WOO, rule: "ignore", version: null, name: "WooCommerce", created_at: 0 };
  const calls = core({ rules_list: { rules: [rule], opens: {} }, rule_remove: { rules: [], opens: {} }, rule_add: (a: { rule: Rule }) => ({ rules: [{ ...a.rule, id: 9 }], opens: {} }) });
  const onPlan = vi.fn();
  withHead(<Updates sites={[A, B]} inventory={MIXED} onPlan={onPlan} />);
  expect(within(screen.getByRole("table", { name: "Updates waiting" })).getAllByRole("checkbox", { name: /^Select Update/ })).toHaveLength(3);
  const hold = screen.getByRole("region", { name: "2 updates are on hold" });
  expect(hold).not.toHaveTextContent("Ignored by you");
  press("Show the updates on hold");
  expect(hold).toHaveTextContent("WooCommerce 9.1.2On Alpha, now 9.1Ignored by you");
  expect(hold).toHaveTextContent("SEO 1.1On Beta, now 1.0Waits until 30 December");
  // The main button runs the three; the review gets the held ones too, to say why they stay.
  press("Update all 3");
  expect(onPlan.mock.lastCall![0]).toBe("3 updates on 2 sites");
  expect(onPlan.mock.lastCall![1]).toHaveLength(5);

  press("Stop ignoring WooCommerce");
  expect(await screen.findByText("WooCommerce is no longer ignored on any site.")).toBeInTheDocument();
  expect(calls("rule_remove")).toEqual([{ id: 7 }]);
  press("Undo");
  await waitFor(() => expect(calls("rule_add")).toEqual([{ rule: { site_id: null, kind: "plugin", package: WOO, rule: "ignore", version: null, name: "WooCommerce" } }]));
  press("Don't wait for 1.1");
  await waitFor(() => expect(calls("rule_add").at(-1)).toEqual({ rule: { site_id: null, kind: "plugin", package: SEO, rule: "no_wait", version: "1.1", name: "SEO" } }));
});

test("Updates: the row menu ignores a version, a site or every site; WordPress only by version", async () => {
  const calls = core({ rule_add: (a: { rule: Rule }) => ({ rules: [{ ...a.rule, id: 9 }], opens: {} }) });
  withHead(<Updates sites={[A, B]} inventory={MIXED} onPlan={vi.fn()} />);
  const made = () => { const { rule: r } = calls("rule_add").at(-1) as { rule: Rule }; return [r.kind, r.package, r.site_id, r.version]; };
  menu("More for WooCommerce on Beta", "Ignore version 9.1.2");
  await waitFor(() => expect(made()).toEqual(["plugin", WOO, null, "9.1.2"]));
  menu("More for WooCommerce on Beta", "Ignore on Beta");
  await waitFor(() => expect(made()).toEqual(["plugin", WOO, 2, null]));
  menu("More for WooCommerce on Beta", "Ignore on every site");
  await waitFor(() => expect(made()).toEqual(["plugin", WOO, null, null]));
  expect(await screen.findByText("Updates of WooCommerce are ignored on every site.")).toBeInTheDocument();
  press("More for WordPress on Alpha");
  expect(screen.getAllByRole("menuitem").map((m) => m.textContent)).toEqual(["What's new", "Ignore version 7.1.4", "Ignore 7.1.4 on Alpha"]);
});

test("Updates: ignoring a fix for a known vulnerability asks first, and keeping the update does nothing", async () => {
  const calls = core({ rule_add: { rules: [], opens: {} } });
  withHead(<Updates sites={[B]} inventory={MIXED} reports={[vulnReport(2)]} onPlan={vi.fn()} />);
  menu("More for WooCommerce on Beta", "Ignore on Beta");
  const ask = screen.getByRole("dialog", { name: "Ignore WooCommerce 9.1.2?" });
  expect(ask).toHaveTextContent("WooCommerce 9.1 has a known vulnerability that 9.1.2 fixes. Ignore it anyway?");
  press("Keep the update", ask);
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(calls("rule_add")).toEqual([]);
  menu("More for WooCommerce on Beta", "Ignore on Beta");
  press("Ignore it");
  await waitFor(() => expect(calls("rule_add")).toHaveLength(1));
});

test("a rule WordPress' own automatic updates go around says so, with the way to turn them off", () => {
  const onPlan = vi.fn();
  const auto = map(...[1, 2, 3].map((id) => inv(id, { plugins: [woo({ held: IGNORED, auto_update: true })] })));
  const C = site({ id: 3, name: "Gamma", capabilities: caps });
  withHead(<Updates sites={[A, B, C]} inventory={auto} onPlan={onPlan} />);
  // Nothing else waits: the page doesn't call the sites up to date.
  expect(screen.getByText("Everything a site offers is on hold by your update rules. See why below.")).toBeInTheDocument();
  press("Show the updates on hold");
  expect(screen.getByText(/WordPress updates WooCommerce by itself on 3 sites\. Ignoring it here doesn.t stop that\./)).toBeInTheDocument();
  press("Turn off automatic updates");
  expect(onPlan.mock.lastCall![1].map((r: PlanRow) => r.change)).toEqual([1, 2, 3].map((site_id) => ({ site_id, action: { do: "auto_update_plugin", plugin: WOO, on: false } })));
});

test("a held theme WordPress updates by itself says where to turn that off, with no button that can't work", () => {
  withHead(<Updates sites={[A]} inventory={map(inv(1, { themes: [woo({ id: "bricks", name: "Bricks", held: WAITS, auto_update: true })] }))} onPlan={vi.fn()} />);
  press("Show the updates on hold");
  expect(screen.getByText(/WordPress updates Bricks by itself on Alpha\. Waiting here doesn.t stop that\. Turn it off in the site.s WordPress dashboard, under Appearance > Themes\./)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Turn off automatic updates" })).toBeNull();
});

test("What's new: loading, the versions newest first as plain text, the maker who shares nothing, and a failure with Try again", async () => {
  let answer: () => unknown = () => new Promise(() => {});
  const calls = core({ package_changes: () => answer() });
  withHead(<Updates sites={[B]} inventory={MIXED} onPlan={vi.fn()} />);
  const open = () => menu("More for WooCommerce on Beta", "What's new");
  open();
  expect(screen.getByRole("dialog", { name: "WooCommerce 9.1 to 9.1.2" })).toHaveTextContent("Reading what's new in WooCommerce");
  expect(calls("package_changes")).toEqual([{ kind: "plugin", package: WOO, from: "9.1", to: "9.1.2" }]);
  const shut = () => fireEvent.keyDown(screen.getByRole("dialog"), { key: "Escape" });
  shut();
  answer = () => ({ releases: [{ version: "9.1.2", date: "2026-12-14", text: "Fixes\n• <img src=x onerror=alert(1)> stays words\n• Two" }, { version: "9.1.1", date: "", text: "" }], note: "", link: "https://wordpress.org/plugins/woocommerce/#developers" });
  open();
  expect((await screen.findAllByRole("heading", { level: 3 })).map((h) => h.textContent)).toEqual(["9.1.2 14 Dec 2026", "9.1.1 "]);
  const first = screen.getByRole("region", { name: "Version 9.1.2" });
  expect(within(first).getAllByRole("listitem")[0]).toHaveTextContent("<img src=x onerror=alert(1)> stays words");
  expect(first.querySelector("img")).toBeNull();
  expect(screen.getByRole("region", { name: "Version 9.1.1" })).toHaveTextContent("The maker wrote nothing about this version.");
  press("Open on WordPress.org");
  expect(calls("link_open")[0].url).toBe("https://wordpress.org/plugins/woocommerce/#developers");
  shut();
  answer = () => ({ releases: [], note: "This maker doesn't share its changes with WordPress.", link: null });
  open();
  expect(await screen.findByText("This maker doesn't share its changes with WordPress.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Open on WordPress.org" })).toBeNull();
  shut();
  answer = () => Promise.reject("WordPress.org didn't answer.");
  open();
  expect(await screen.findByRole("alert")).toHaveTextContent("WordPress.org didn't answer.");
  answer = () => ({ releases: [], note: "Back again.", link: null });
  press("Try again");
  expect(await screen.findByText("Back again.")).toBeInTheDocument();
});

const ALL = (m = MIXED) => [A, B].flatMap((s) => [...updatesOf(s, m.get(s.id)), ...heldOf(s, m.get(s.id))]);
const tonight = () => {
  const d = new Date();
  d.setDate(d.getDate() + 2);
  d.setHours(2, 0, 0, 0);
  return d.getTime() / 1000;
};
const jobOf = (items: Partial<JobItem>[], over: Partial<Job> = {}): Job => ({
  id: 5, title: "Updates", created_at: 0, finished_at: null, proposed_by: "human", agent_app: null, confirmed_at: 0, declined_at: null, expired: false,
  items: items.map((i, n) => ({ id: n + 1, site_id: n + 1, site_name: `Site ${n + 1}`, action: { do: "update_plugin", plugin: WOO }, label: "Update WooCommerce", from_version: "9.1", to_version: "9.1.2", state: "waiting", message: "", ...i })),
  ...over,
});

test("the review shows held updates apart, can't pick them and never sends them", async () => {
  const calls = core({ rules_list: { rules: [], opens: {} }, job_start: jobOf([]), job_get: jobOf([{ state: "running" }]) });
  render(<JobSheet state={{ title: "Updates", rows: ALL(), start: "plan" }} sites={[A, B]} inventory={MIXED} onClose={vi.fn()} />);
  const held = screen.getByRole("region", { name: "On hold" });
  expect(held).toHaveTextContent("Update WooCommerce on AlphaIgnored by you");
  expect(held).toHaveTextContent("Update SEO on BetaWaits until 30 December");
  expect(within(held).queryAllByRole("checkbox")).toHaveLength(0);
  expect(screen.getByText("3 selected")).toBeInTheDocument();
  press("Review 3 changes");
  await act(async () => press("Update 3 now"));
  expect((calls("job_start")[0].changes as { site_id: number; action: Action }[]).map((c) => `${c.site_id}:${c.action.do}`)).toEqual(["1:update_core", "1:update_plugin", "2:update_plugin"]);
});

test("a rule made while the review is open takes its update out; with all of them held there is nothing to run", () => {
  const state = { title: "Updates", rows: updatesOf(B, map(inv(2, { plugins: [woo(), seo()] })).get(2)), start: "confirm" as const };
  const { rerender } = render(<JobSheet state={state} inventory={map(inv(2, { plugins: [woo(), seo()] }))} onClose={vi.fn()} />);
  expect(screen.getByRole("button", { name: "Update 2 now" })).toBeEnabled();
  rerender(<JobSheet state={state} inventory={map(inv(2, { plugins: [woo({ held: IGNORED }), seo()] }))} onClose={vi.fn()} />);
  expect(screen.getByRole("button", { name: "Update SEO" })).toBeEnabled();
  rerender(<JobSheet state={state} inventory={map(inv(2, { plugins: [woo({ held: IGNORED }), seo({ held: WAITS })] }))} onClose={vi.fn()} />);
  expect(screen.getByText("Nothing to run. All 2 changes are on hold.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Nothing to run" })).toBeDisabled();
});

test("outside the update window the button says what is queued and for when", async () => {
  const at = tonight();
  core({ rules_list: { rules: [], opens: { 1: at, 2: at } } });
  const state = { title: "Updates", rows: ALL(), start: "confirm" as const };
  const { unmount } = render(<JobSheet state={state} inventory={MIXED} onClose={vi.fn()} />);
  expect(await screen.findByRole("button", { name: `Queue 3 for ${startsAt(at)}` })).toBeEnabled();
  expect(screen.getByText(/Queued changes start by themselves when it opens, if this computer is on/)).toBeInTheDocument();
  unmount();
  // Beta can start now; Alpha waits, with its other change so their order stays.
  core({ rules_list: { rules: [], opens: { 1: at } } });
  render(<JobSheet state={state} inventory={MIXED} onClose={vi.fn()} />);
  expect(await screen.findByRole("button", { name: "Update 1 now, queue 2" })).toBeEnabled();
  expect(screen.getByRole("region", { name: "On Alpha" })).toHaveTextContent(`Starts ${startsAt(at)}`);
  expect(screen.getByRole("region", { name: "On Beta" })).not.toHaveTextContent("Starts");
});

test("a queued job says when it starts, asks before Run now, and can be cancelled", async () => {
  const at = tonight();
  const offline = "This computer is offline. It starts when it's back, if the update window is still open.";
  const calls = core({ job_get: jobOf([{ queued_for: at, message: offline }, { queued_for: at, held: IGNORED }]) });
  render(<JobSheet state={{ title: "Updates", jobId: 5 }} onClose={vi.fn()} />);
  expect(await screen.findByRole("dialog", { name: "Updates: queued" })).toHaveTextContent(`Queued for ${startsAt(at)}. It starts by itself if this computer is on`);
  expect(screen.getAllByText(`Queued for ${startsAt(at)}`)).toHaveLength(2);
  expect(screen.getByText(offline)).toBeInTheDocument();
  expect(screen.getByText("Won't run: Ignored by you")).toBeInTheDocument();
  press("Run now");
  const ask = screen.getByRole("dialog", { name: "Run now?" });
  expect(ask).toHaveTextContent("Run on 2 sites now, outside your update window?");
  press("Keep it queued", ask);
  expect(calls("job_run_now")).toEqual([]);
  press("Run now");
  await act(async () => press("Run now", screen.getByRole("dialog", { name: "Run now?" })));
  expect(calls("job_run_now")).toEqual([{ id: 5 }]);
  await act(async () => press("Cancel"));
  expect(calls("job_cancel")).toEqual([{ id: 5 }]);
});

test("Updates lists what waits for the window and marks the rows already queued", async () => {
  const at = tonight();
  const job = jobOf([{ site_id: 2, queued_for: at }], { title: "Update WooCommerce on Beta" });
  core({ jobs_list: [job, jobOf([{ state: "done" }], { id: 4, finished_at: 1 })] });
  const onJob = vi.fn();
  withHead(<Updates sites={[A, B]} inventory={MIXED} onPlan={vi.fn()} onJob={onJob} />);
  const card = await screen.findByRole("region", { name: "Waiting for the update window" });
  expect(within(card).getAllByRole("listitem")).toHaveLength(1);
  expect(card).toHaveTextContent(`Queued for ${startsAt(at)}, 1 change on 1 site.`);
  expect(within(screen.getByRole("table", { name: "Updates waiting" })).getAllByText(`Queued for ${startsAt(at)}`)).toHaveLength(1);
  press("Open: Update WooCommerce on Beta");
  expect(onJob).toHaveBeenCalledWith(job);
});

test("Plugins: no button updates a held one, and the cell and the panel say it is on hold", async () => {
  const onPlan = vi.fn();
  const onRun = vi.fn();
  withHead(<Matrix kind="plugins" sites={[A, B]} inventory={MIXED} onPlan={onPlan} onRun={onRun} />);
  // SEO on Alpha and WooCommerce on Beta; the two held go along for the review to name.
  press("Update 2 plugins");
  expect(actions(onPlan.mock.lastCall![1])).toHaveLength(4);
  fireEvent.click(screen.getByRole("button", { name: /WooCommerce on Alpha: 9\.1, Active\u00a0· update on hold/ }));
  const panel = screen.getByRole("complementary", { name: "WooCommerce on Alpha" });
  expect(panel).toHaveTextContent("9.1.2 is on hold. Ignored by you");
  expect(within(panel).queryByRole("button", { name: "Update to 9.1.2" })).toBeNull();
  expect(within(panel).getByRole("button", { name: "Stop ignoring WooCommerce" })).toBeInTheDocument();
  press(/^Update on Beta/, panel);
  expect(onPlan.mock.lastCall![1]).toHaveLength(2);
  expect(onRun).not.toHaveBeenCalled();
  // One that is ready keeps its button, and can be ignored from here.
  fireEvent.click(screen.getByRole("button", { name: /WooCommerce on Beta:/ }));
  press("Update to 9.1.2");
  expect(onRun).toHaveBeenCalledWith("Update WooCommerce on Beta", [{ site_id: 2, action: { do: "update_plugin", plugin: WOO } }]);
  press("More for the update of WooCommerce");
  expect(screen.getByRole("menuitem", { name: "Ignore on Beta" })).toBeInTheDocument();
});

test("Themes: the same, for a theme on hold", () => {
  const theme = { ...woo({ id: "shop", name: "Shop", held: WAITS, auto_update: null }) };
  withHead(<Matrix kind="themes" sites={[A]} inventory={map(inv(1, { themes: [theme] }))} onPlan={vi.fn()} onRun={vi.fn()} />);
  expect(screen.getByRole("button", { name: "No theme updates" })).toBeDisabled();
  expect(screen.getByRole("complementary")).toHaveTextContent("Waits until 30 December");
});

test("Security: an ignored fix is in the warning tone, isn't in the fix button, and can be brought back", () => {
  const onPlan = vi.fn();
  const fix = { ...IGNORED, fixes: true };
  const m = map(inv(1, { plugins: [woo({ held: fix })] }), inv(2, { plugins: [woo()] }));
  withHead(<Security sites={[A, B]} reports={[vulnReport(1), vulnReport(2)]} inventory={m} onPlan={onPlan} />);
  const held = screen.getByRole("list", { name: "Fixes on hold" });
  expect(held).toHaveTextContent("Ignored by you9.1.2 on Alpha");
  expect(within(held).getByText("Ignored by you")).toHaveClass("warning");
  expect(screen.queryByRole("button", { name: "Update to 9.1.2 on Alpha" })).toBeNull();
  expect(screen.getByRole("button", { name: "Update to 9.1.2 on Beta" })).toBeInTheDocument();
  expect(within(held).getByRole("button", { name: "Stop ignoring WooCommerce" })).toBeInTheDocument();
  press("Update 1 vulnerable plugin");
  expect(onPlan.mock.lastCall![1]).toHaveLength(2);
});

test("Security: WordPress itself on hold has no update button on its card", () => {
  const report: SecurityReport = { ...vulnReport(1), vulnerabilities: [{ kind: "wordpress", id: "", name: "WordPress", installed: "7.1.3", title: "x", severity: null, fixed_in: null, link: null, count: 3, urgent: true, offer: { version: "7.1.4", left: 0 }, todo: "Update to 7.1.4." }] };
  withHead(<Security sites={[A]} reports={[report]} inventory={map(inv(1, { wordpress_update: "7.1.4", wordpress_held: { ...IGNORED, fixes: true } }))} onPlan={vi.fn()} />);
  expect(screen.getByRole("list", { name: "Fixes on hold" })).toHaveTextContent("7.1.4 on Alpha");
  expect(screen.queryByRole("button", { name: /^Update to 7\.1\.4/ })).toBeNull();
  expect(screen.queryByRole("button", { name: /security update/ })).toBeNull();
});

const SETTINGS: AppSettings = { report_name: "", report_footer: "", report_accent: "", white_label: false, search_console: false, agentedseo: false, auto_update: false, notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true }, ...NO_RULES };
const settings = (over: Partial<React.ComponentProps<typeof Settings>> = {}) => render(<Settings theme="system" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={() => {}} onCheck={() => {}} {...over} />);

test("Settings: the rules are saved together, and only when they make sense", async () => {
  const calls = core({ app_settings_get: SETTINGS, app_settings_save: (a: { settings: AppSettings }) => a.settings, rules_list: { rules: [], opens: {} } });
  settings();
  const card = await screen.findByRole("region", { name: "Update rules" });
  const save = within(card).getByRole("button", { name: "Save the update rules" });
  expect(save).toBeDisabled();
  expect(await within(card).findByText("You aren't ignoring anything.")).toBeInTheDocument();
  expect(card).toHaveTextContent(`Times are this computer’s: ${Intl.DateTimeFormat().resolvedOptions().timeZone}. It must be on, with WP Sites HQ running.`);
  const wait = within(card).getByRole("spinbutton", { name: "Wait before updating" });
  fireEvent.change(wait, { target: { value: "31" } });
  expect(card).toHaveTextContent("The wait is 0 to 30 days.");
  expect(save).toBeDisabled();
  fireEvent.change(wait, { target: { value: "7" } });
  fireEvent.click(within(card).getByRole("checkbox", { name: "Don’t wait when it fixes a known vulnerability" }));
  expect(within(card).getByRole("checkbox", { name: "Saturday" })).toBeDisabled();
  fireEvent.click(within(card).getByRole("checkbox", { name: "Only update between" }));
  fireEvent.click(within(card).getByRole("checkbox", { name: "Saturday" }));
  fireEvent.click(within(card).getByRole("checkbox", { name: "Sunday" }));
  const to = within(card).getByRole("textbox", { name: "To" });
  fireEvent.change(to, { target: { value: "nope" } });
  fireEvent.blur(to);
  expect(card).toHaveTextContent("Write the time as 02:00.");
  expect(save).toBeDisabled();
  fireEvent.change(to, { target: { value: "4:30" } });
  fireEvent.blur(to);
  await act(async () => fireEvent.click(save));
  expect(calls("app_settings_save")).toEqual([{ settings: { ...SETTINGS, update_wait: 7, update_wait_fixes: true, update_window: { on: true, days: [1, 2, 3, 4, 5], from: "02:00", to: "04:30" } } }]);
  expect(save).toBeDisabled();
});

test("Settings: what is ignored, where, and the automatic updates that go around it", async () => {
  const rules: Rule[] = [
    { id: 3, site_id: null, kind: "plugin", package: WOO, rule: "ignore", version: null, name: "WooCommerce", created_at: 0 },
    { id: 4, site_id: 2, kind: "core", package: "wordpress", rule: "ignore", version: "7.2", name: "WordPress", created_at: 0 },
    { id: 5, site_id: null, kind: "plugin", package: SEO, rule: "no_wait", version: "1.1", name: "SEO", created_at: 0 },
  ];
  const calls = core({ app_settings_get: SETTINGS, rules_list: { rules, opens: {} }, rule_remove: { rules: [], opens: {} } });
  const onPlan = vi.fn();
  settings({ sites: [A, B], inventory: map(inv(1, { plugins: [woo({ auto_update: true })] }), inv(2, { plugins: [woo()] })), onPlan });
  const list = await screen.findByRole("region", { name: "Ignored" });
  await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(2));
  expect(list).toHaveTextContent("WooCommerce On every site, every version");
  expect(list).toHaveTextContent("WordPress 7.2On Beta, only this version");
  expect(list).toHaveTextContent("WordPress updates WooCommerce by itself on Alpha.");
  press("Turn off automatic updates");
  expect(onPlan.mock.lastCall![1]).toHaveLength(1);
  press("Stop ignoring WordPress 7.2: On Beta");
  await waitFor(() => expect(calls("rule_remove")).toEqual([{ id: 4 }]));
});

test("a site follows Settings until it has rules of its own; Basic mode shows none", async () => {
  const calls = core({ app_settings_get: { ...SETTINGS, update_wait: 3 }, site_set_rules: A, inventory_list: [] });
  const show = (s: typeof A) => <Sites sites={[s]} groups={[]} focusId={s.id} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />;
  const { rerender } = render(show(A));
  expect(await screen.findByText("As in Settings. New versions wait 3 days. Updates run at any time.")).toBeInTheDocument();
  press("Change for this site");
  fireEvent.change(screen.getByRole("spinbutton", { name: "Wait before updating" }), { target: { value: "0" } });
  fireEvent.click(screen.getByRole("checkbox", { name: "Only update between" }));
  await act(async () => press("Save for this site"));
  expect(calls("site_set_rules")).toEqual([{ id: 1, wait: 0, window: { on: true, days: [1, 2, 3, 4, 5, 6, 7], from: "02:00", to: "05:00" } }]);
  rerender(show({ ...A, update_wait: 0, update_window: { on: true, days: [1, 2, 3, 4, 5], from: "22:00", to: "02:00" } }));
  expect(screen.getByText("Only for this site. New versions don't wait. Updates run only Monday to Friday, 22:00 to 02:00.")).toBeInTheDocument();
  await act(async () => press("Use the rules in Settings"));
  expect(calls("site_set_rules").at(-1)).toEqual({ id: 1, wait: null, window: null });
  rerender(show(site({ id: 8, name: "Basic", mode: "basic", capabilities: {} })));
  expect(screen.queryByRole("heading", { name: "Update rules" })).toBeNull();
});

test("the rules in words, and what can't be saved", () => {
  const w = { on: true, days: [1, 3, 5], from: "02:00", to: "05:00" };
  expect(rulesWords(1, w)).toBe("New versions wait 1 day. Updates run only Monday, Wednesday and Friday, 02:00 to 05:00.");
  expect(rulesWords(0, { ...w, days: [7, 6] })).toContain("Saturday and Sunday");
  expect(draftProblem(draftOf(3, w))).toBeNull();
  expect(draftProblem({ wait: "2.5", window: w })).toBe("The wait is 0 to 30 days.");
  expect(draftProblem(draftOf(3, { ...w, days: [] }))).toBe("Pick at least one day.");
  expect(draftProblem(draftOf(3, { ...w, to: "02:00" }))).toBe("The window has to end at another time than it starts.");
  expect(draftProblem(draftOf(3, { ...w, on: false, days: [] }))).toBeNull();
});

test("Overview, the sidebar, Updates and Update everything count the same, and a new rule changes all of them", async () => {
  let list = [...MIXED.values()];
  const calls = core({ core_status: { version: "1", pid: 1, role: "operator", headless: false, home: "" }, sites_list: [A, B], inventory_list: () => list, rules_list: { rules: [], opens: {} }, job_start: jobOf([]), job_get: jobOf([]) });
  render(<App />);
  const nav = screen.getByRole("navigation", { name: "Main" });
  const agree = async (n: number) => {
    await waitFor(() => expect(nav).toHaveTextContent(`Updates${n} waiting`), { timeout: 5000 });
    press(/^Overview/, nav);
    expect(await screen.findByText(new RegExp(`^${n} updates are waiting on 2 sites$`), undefined, { timeout: 5000 })).toBeInTheDocument();
    press(/^Updates/, nav);
    expect(await screen.findByRole("button", { name: `Update all ${n}` }, { timeout: 5000 })).toBeInTheDocument();
    fireEvent.keyDown(document, { key: "k", ctrlKey: true });
    const everything = screen.getByRole("option", { name: new RegExp(`Update everything waiting \\(${n}\\)`) });
    fireEvent.click(everything);
    const sheet = await screen.findByRole("dialog", { name: `${n} updates on 2 sites` });
    expect(within(sheet).getByText(`${n} selected`)).toBeInTheDocument();
    return sheet;
  };
  let sheet = await agree(3);
  // From the palette, as from anywhere: what a rule holds is not in what is sent.
  press("Review 3 changes", sheet);
  await act(async () => press(/^Update 3 now/, sheet));
  expect(calls("job_start")[0].changes).toHaveLength(3);
  press("Hide this panel", await screen.findByRole("dialog"));
  list = [inv(1, { wordpress_update: "7.1.4", wordpress_held: WAITS, plugins: [woo({ held: IGNORED }), seo()] }), MIXED.get(2)!];
  for (const [e, f] of vi.mocked(listen).mock.calls) if (e === "inventory-changed") await act(async () => (f as () => void)());
  sheet = await agree(2);
}, 20_000);

test("an alert about a night update opens the site; one about a missed window opens Updates", async () => {
  const alert = (id: number, kind: string, site_id: number | null) => ({ id, kind, site_id, site: site_id && "Alpha", severity: "danger", title: kind, body: "x", opened_at: 1, resolved_at: null, hidden: false, seen: true });
  core({ core_status: { version: "1", pid: 1, role: "operator", headless: false, home: "" }, sites_list: [A, B], inventory_list: [...MIXED.values()], alerts_list: [alert(1, "broke", 1), alert(2, "missed", null)], app_settings_get: SETTINGS });
  render(<App />);
  const nav = screen.getByRole("navigation", { name: "Main" });
  await within(nav).findByRole("button", { name: /^Updates ?\d/ }, { timeout: 5000 });
  press("Alerts");
  fireEvent.click(await screen.findByRole("button", { name: "Open Updates: missed" }));
  expect(within(nav).getByRole("button", { name: /^Updates/ })).toHaveAttribute("aria-current", "page");
  press("Alerts");
  fireEvent.click(await screen.findByRole("button", { name: "Open in Sites: broke" }));
  expect(within(nav).getByRole("button", { name: /^Sites/ })).toHaveAttribute("aria-current", "page");
});
