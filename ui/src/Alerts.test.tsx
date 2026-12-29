// SPDX-License-Identifier: GPL-3.0-or-later
// The bell and its sheet, and that Overview, Security, Monitoring and the list tell the same story.
import { NO_RULES } from "./demo";
import { act, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import App from "./App";
import type { Alert, AppSettings, Monitor, SecurityReport } from "./api";
import { site } from "./test-fixtures";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
configure({ asyncUtilTimeout: 5000 });
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  mockInvoke.mockReset();
  vi.mocked(listen).mockClear();
  localStorage.clear();
});

const NOW = Math.floor(Date.now() / 1000);
const DAY = 86400;
const mon = (site_id: number, over: Partial<Monitor> = {}): Monitor => ({
  site_id, public: true, checked_at: NOW - 60, up: true, status: 200, ms: 400, error: "", note: "", checking_since: null, offline: false,
  down_since: null, uptime_day: 100, uptime_month: 100, day: [], cert_expires: NOW + 60 * DAY, cert_seen: NOW - 60, domain: null, domain_expires: null, domain_seen: null,
  domain_note: "", pagespeed: null, ...over,
});

// One set of facts, and the alerts the core makes of them (alerts.rs has the words' own tests).
const SITES = [
  site({ id: 1, name: "Corner Bakery", group: "Shops", health: "down", health_detail: "The home page answered 503." }),
  site({ id: 2, name: "Flower Shop", group: "Shops" }),
  site({ id: 3, name: "Studio North", mode: "basic", cm_version: null, capabilities: {} }),
  site({ id: 4, name: "Book Club", sign_in_again: true }),
];
const MONITORS = [
  mon(1, { up: false, status: 503, error: "The home page answered 503.", down_since: NOW - 1500 }),
  mon(2, { cert_expires: NOW + 40 * DAY + 60 }),
  mon(3, { cert_expires: NOW + 12 * DAY + 60, domain: "studio-north.com", domain_expires: NOW + 5 * DAY + 60, domain_seen: NOW - 60 }),
  mon(4),
];
const REPORTS: SecurityReport[] = [
  {
    site_id: 2, checked_at: NOW - 3600, abandoned: [], checksums: null, notes: [],
    vulnerabilities: [
      { kind: "plugin", id: "woocommerce/woocommerce.php", name: "WooCommerce", installed: "9.1", title: "WooCommerce < 9.1.2 - Unauthenticated SQL Injection", severity: "critical", fixed_in: "9.1.2", link: null },
      { kind: "plugin", id: "form/form.php", name: "Form", installed: "2.0", title: "Form < 2.1 - Stored XSS", severity: "low", fixed_in: null, link: null },
      { kind: "wordpress", id: "", name: "WordPress", installed: "7.1.3", title: "Known vulnerabilities", severity: null, fixed_in: null, link: null, count: 46, urgent: true, offer: { version: "7.2", left: 0 }, todo: "Update to 7.2, which has none known." },
    ],
  },
];
const alert = (id: number, kind: string, site_id: number, severity: Alert["severity"], title: string, body: string, over: Partial<Alert> = {}): Alert => ({
  id, kind, site_id, site: SITES[site_id - 1].name, severity, title, body, opened_at: NOW - 2 * 3600 - 5, resolved_at: null, hidden: false, seen: false, ...over,
});
const ALERTS = [
  alert(1, "down", 1, "danger", "Corner Bakery is down", "The home page answered 503."),
  alert(2, "vulnerability", 2, "danger", "WooCommerce 9.1 has a known vulnerability", "On Flower Shop. Fixed in 9.1.2."),
  alert(3, "domain", 3, "danger", "studio-north.com ends in 5 days", "Renew it where the domain was bought."),
  alert(4, "certificate", 3, "warning", "The certificate ends in 12 days", "studio-north.com. Free certificates usually renew by themselves before this. Check it with the host.", { seen: true }),
  alert(5, "sign_in", 4, "warning", "Book Club needs you to sign in again", "Checks, updates and reports leave it out until then.", { seen: true }),
  alert(6, "vulnerability", 2, "info", "Form 2.0 has a known vulnerability", "On Flower Shop. No fix yet.", { seen: true }),
  alert(7, "vulnerability", 2, "danger", "WordPress 7.1.3 has 46 known vulnerabilities", "On Flower Shop. Update to 7.2, which has none known.", { seen: true }),
];
const SETTINGS: AppSettings = {
  report_name: "", report_footer: "", report_accent: "", white_label: false, search_console: false, agentedseo: false, auto_update: false,
  notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true }, ...NO_RULES,
};

type Answers = Record<string, (args: Record<string, unknown>) => unknown>;
/** A core that keeps its alerts, and says so when they change. */
function serve(list: Alert[] | null, over: Answers = {}) {
  const core = { list };
  const change = (f: (a: Alert) => Alert) => {
    core.list = (core.list ?? []).map(f);
    fire();
  };
  const answers: Answers = {
    core_status: () => ({ version: "1", pid: 1, role: "operator", headless: false, home: "" }),
    sites_list: () => SITES,
    monitors_list: () => MONITORS,
    security_list: () => REPORTS,
    app_settings_get: () => SETTINGS,
    alerts_list: (a) => (a.past ? [] : core.list),
    alerts_seen: () => change((a) => ({ ...a, seen: true })),
    alert_hide: (x) => change((a) => (a.id === x.id ? { ...a, hidden: x.on as boolean } : a)),
    ...over,
  };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => (await answers[cmd]?.((args ?? {}) as Record<string, unknown>)) ?? null);
  return core;
}
const fire = () => vi.mocked(listen).mock.calls.filter(([e]) => e === "alerts-changed").forEach(([, f]) => (f as () => void)());
const calls = (cmd: string) => mockInvoke.mock.calls.filter(([c]) => c === cmd);
const go = (name: string) => fireEvent.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: new RegExp(`^${name}`) }));
const open = async (name: string | RegExp = /^Alerts/) => {
  const bell = await screen.findByRole("button", { name });
  bell.focus();
  fireEvent.click(bell);
  return screen.findByRole("dialog", { name: "Alerts" });
};
const rows = (sheet: HTMLElement, list = "Open alerts") => within(within(sheet).getByRole("list", { name: list })).getAllByRole("listitem");

test("the bell, Overview, Monitoring and Security agree on one set of facts", async () => {
  serve(ALERTS);
  render(<App />);
  expect(await screen.findByRole("button", { name: "Alerts, 3 new" })).toBeInTheDocument();
  const todo = await screen.findByRole("region", { name: "To do" });
  await waitFor(() => expect(todo).toHaveTextContent("The certificate ends in 12 days"));
  expect(todo).toHaveTextContent("Corner Bakery: DownThe home page answered 503.");
  expect(todo).toHaveTextContent("Book Club: Sign-in expired");
  expect(todo).toHaveTextContent("3 security problemsOn 1 site.");
  // The dates are told in the same words here and in the list.
  for (const a of ALERTS.filter((a) => ["certificate", "domain"].includes(a.kind))) expect(within(todo).getByText(a.title)).toBeInTheDocument();
  // Two sites, two dates and one row for the vulnerabilities; the sidebar counts the same.
  expect(within(todo).getAllByRole("listitem")).toHaveLength(5);
  expect(screen.getByRole("button", { name: /^Overview ?5 ?to do$/ })).toBeInTheDocument();
  expect(screen.getByText(/2 certificates and domains end soon\./)).toBeInTheDocument();

  go("Monitoring");
  const table = await screen.findByRole("table", { name: "Monitoring" });
  const line = (name: string) => within(table).getByText(name).closest("tr")!;
  expect(within(line("Corner Bakery")).getByText("Down")).toBeInTheDocument();
  expect(within(line("Studio North")).getByText("Certificate: 12 days left").closest(".st")).toHaveClass("warning");
  expect(within(line("Studio North")).getByText("Domain: 5 days left").closest(".st")).toHaveClass("danger");
  // 40 days is nothing to say anywhere.
  expect(within(line("Flower Shop")).getByText("Certificate: 40 days left").closest(".st")).toHaveClass("ok");
  go("Security");
  expect(await screen.findByRole("button", { name: /^Security ?3 ?security problems$/ })).toBeInTheDocument();
  expect((await screen.findAllByText(/WooCommerce/)).length).toBeGreaterThan(0);
  // WordPress in the alert's own words, once, whatever its version has.
  expect(await screen.findByRole("heading", { name: ALERTS[6].title })).toBeInTheDocument();
  expect(screen.getByRole("region", { name: "Security at a glance" })).toHaveTextContent("Security problems3 on 1 site");
});

test("opening the sheet clears the count and keeps the list", async () => {
  const core = serve(ALERTS);
  render(<App />);
  const sheet = await open("Alerts, 3 new");
  await waitFor(() => expect(screen.getByRole("button", { name: "Alerts", hidden: true })).toBeInTheDocument());
  const list = rows(sheet);
  expect(list).toHaveLength(7);
  expect(list[0]).toHaveTextContent("UrgentCorner Bakery2 hours agoCorner Bakery is downThe home page answered 503.Open Monitoring");
  expect(list[3]).toHaveTextContent(/^Soon/);
  expect(list[5]).toHaveTextContent(/^Note/);
  expect(within(sheet).getByRole("tab", { name: /^Open ?7$/ })).toHaveAttribute("aria-selected", "true");
  // One that comes in while you look is seen too, and seeing nothing new asks nothing.
  expect(calls("alerts_seen")).toHaveLength(1);
  core.list = [alert(17, "down", 2, "danger", "Flower Shop is down", "No answer."), ...core.list!];
  await act(async () => fire());
  await waitFor(() => expect(rows(sheet)).toHaveLength(8));
  await waitFor(() => expect(calls("alerts_seen")).toHaveLength(2));
});

test("each kind goes where it is fixed, past the group shown", async () => {
  serve(ALERTS, { site_sign_in_again: () => new Promise(() => {}) });
  render(<App />);
  fireEvent.click(await screen.findByRole("combobox", { name: "Sites to show" }));
  fireEvent.click(screen.getByRole("option", { name: /^Shops/ }));
  let sheet = await open();
  fireEvent.click(within(sheet).getByRole("button", { name: /^Open Security: WooCommerce/ }));
  expect(await screen.findByRole("heading", { level: 1, name: "Security" })).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("combobox", { name: "Sites to show" })).toHaveTextContent("Shops");
  sheet = await open();
  fireEvent.click(within(sheet).getByRole("button", { name: /^Open Monitoring: The certificate/ }));
  const table = await screen.findByRole("table", { name: "Monitoring" });
  expect(table).toHaveTextContent("Studio North");
  sheet = await open();
  fireEvent.click(within(sheet).getByRole("button", { name: /^Sign in again: Book Club/ }));
  expect(await screen.findByRole("dialog", { name: "Book Club: sign-in expired" })).toBeInTheDocument();
});

test("another site's sign-in takes the place of the one that waits, which ends", async () => {
  const begun: unknown[] = [];
  serve([], { sites_list: () => [...SITES, site({ id: 5, name: "Choir", sign_in_again: true })], site_sign_in_again: (a) => (begun.push(a.id), new Promise(() => {})) });
  render(<App />);
  await screen.findByRole("button", { name: /^Alerts/ });
  const ask = (id: number) => act(async () => void window.dispatchEvent(new CustomEvent("wpshq:sign-in-again", { detail: id })));
  await waitFor(async () => {
    await ask(4);
    expect(screen.getByRole("dialog", { name: "Book Club: sign-in expired" })).toBeInTheDocument();
  });
  expect([begun, calls("sign_in_cancel").length]).toEqual([[4], 0]);
  await ask(5);
  expect(await screen.findByRole("dialog", { name: "Choir: sign-in expired" })).toBeInTheDocument();
  expect([begun, calls("sign_in_cancel").length]).toEqual([[4, 5], 1]);
});

test("the one about pictures opens the job they belong to, or says why not", async () => {
  const looks = alert(8, "looks", 1, "warning", "Corner Bakery looks different after its updates", "They ran by themselves. Look at the pictures and decide.", { site_id: null, site: null, job: 12 });
  let gone = false;
  serve([looks], {
    job_get: () => (gone ? Promise.reject("That job isn't there any more.") : { id: 12, title: "Updates that ran by themselves", actor: "rules", state: "done", created_at: NOW - 60, finished_at: NOW - 30, items: [], looks: {} }),
  });
  render(<App />);
  let sheet = await open();
  fireEvent.click(within(sheet).getByRole("button", { name: /^Look at the pictures: Corner Bakery/ }));
  expect(await screen.findByRole("dialog", { name: "Updates that ran by themselves" })).toBeInTheDocument();
  expect(calls("job_get")[0][1]).toEqual({ id: 12 });
  fireEvent.keyDown(document.activeElement!, { key: "Escape" });
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  gone = true;
  sheet = await open();
  fireEvent.click(within(sheet).getByRole("button", { name: /^Look at the pictures/ }));
  expect(await screen.findAllByText(/Corner Bakery looks different after its updates: That job isn't there any more\./)).not.toHaveLength(0);
});

test("the sheet works from the keyboard: hide, focus on the next row, undo, Esc", async () => {
  serve(ALERTS);
  render(<App />);
  const sheet = await open();
  const more = within(sheet).getByRole("button", { name: "More for: Corner Bakery is down" });
  more.focus();
  fireEvent.keyDown(more, { key: "ArrowDown" });
  fireEvent.click(await screen.findByRole("menuitem", { name: "Don't remind me" }));
  await waitFor(() => expect(rows(sheet)).toHaveLength(6));
  expect(calls("alert_hide")).toEqual([["alert_hide", { id: 1, on: true }]]);
  expect(within(sheet).getByRole("button", { name: "More for: WooCommerce 9.1 has a known vulnerability" })).toHaveFocus();
  expect(within(sheet).getByRole("tab", { name: /^Open ?6$/ })).toBeInTheDocument();
  expect(sheet).toHaveTextContent("1 hidden");
  fireEvent.click(screen.getAllByRole("button", { name: "Undo" })[0]);
  await waitFor(() => expect(rows(sheet)).toHaveLength(7));
  const tab = within(sheet).getByRole("tab", { name: /^Open/ });
  tab.focus();
  fireEvent.keyDown(tab, { key: "ArrowRight" });
  expect(await within(sheet).findByText("Nothing yet")).toBeInTheDocument();
  fireEvent.keyDown(sheet, { key: "Escape" });
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(screen.getByRole("button", { name: /^Alerts/ })).toHaveFocus();
});

test("hidden alerts are out of the count, one click away, and can come back", async () => {
  serve(ALERTS.map((a) => ({ ...a, hidden: a.id !== 2 })));
  render(<App />);
  const sheet = await open("Alerts, 1 new");
  expect(rows(sheet)).toHaveLength(1);
  expect(sheet).toHaveTextContent("6 hidden");
  fireEvent.click(within(sheet).getByRole("button", { name: "Show" }));
  expect(rows(sheet, "Hidden alerts")).toHaveLength(6);
  fireEvent.click(within(sheet).getByRole("button", { name: "More for: Corner Bakery is down" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Remind me again" }));
  await waitFor(() => expect(rows(sheet)).toHaveLength(2));
});

test("loading, a failed read, nothing open, and offline each say so", async () => {
  let answer: () => unknown = () => new Promise(() => {});
  serve(null, { alerts_list: () => answer() });
  const first = render(<App />);
  expect(await within(await open("Alerts")).findByText("Loading the alerts…")).toBeInTheDocument();
  first.unmount();
  answer = () => Promise.reject("The database is busy.");
  const second = render(<App />);
  const sheet = await open("Alerts");
  expect(await within(sheet).findByText("The alerts didn't load")).toBeInTheDocument();
  answer = () => [];
  fireEvent.click(within(sheet).getByRole("button", { name: "Try again" }));
  expect(await within(sheet).findByText("Nothing needs you")).toBeInTheDocument();
  expect(sheet).toHaveTextContent("Problems show up here once, and stay until they are fixed.");
  expect(calls("alerts_seen")).toHaveLength(0);
  second.unmount();
  serve(ALERTS, { monitors_list: () => MONITORS.map((m) => ({ ...m, offline: true })) });
  render(<App />);
  const off = await open("Alerts, 3 new");
  expect(off).toHaveTextContent("This computer is offline. Checks are paused. The list shows what was last known.");
  expect(rows(off)).toHaveLength(7);
});

test("past alerts are fixed, dated by when they ended, with nothing left to do", async () => {
  const past = [alert(9, "down", 1, "danger", "Corner Bakery is back up", "It was down for 25 minutes.", { resolved_at: NOW - 3 * 60 - 5, seen: true })];
  serve([], { alerts_list: (a) => (a.past ? past : []) });
  render(<App />);
  const sheet = await open("Alerts");
  fireEvent.click(within(sheet).getByRole("tab", { name: "Past" }));
  await within(sheet).findByText("Corner Bakery is back up");
  const [row] = rows(sheet, "Past alerts");
  expect(row).toHaveTextContent("FixedCorner Bakery3 min agoCorner Bakery is back upIt was down for 25 minutes.");
  expect(within(row).queryByRole("button")).toBeNull();
});

test("a long list shows fifty at a time", async () => {
  serve(Array.from({ length: 120 }, (_, i) => alert(i + 1, "down", 1, "danger", `Shop ${i} is down`, "No answer.")));
  render(<App />);
  const sheet = await open("Alerts, 120 new");
  expect(rows(sheet)).toHaveLength(50);
  expect(sheet).toHaveTextContent("50 of 120 shown");
  fireEvent.click(within(sheet).getByRole("button", { name: "Show more" }));
  expect(rows(sheet)).toHaveLength(100);
});

test("Settings switches each kind, and the test notice says when the system blocks it", async () => {
  let saved = SETTINGS;
  let blocked = false;
  serve([], {
    app_settings_get: () => saved,
    app_settings_save: (a) => (saved = a.settings as AppSettings),
    notice_test: () => (blocked ? Promise.reject("Your system blocks notices from WP Sites HQ. Allow them in its notification settings.") : null),
  });
  render(<App />);
  await screen.findByRole("region", { name: "To do" });
  go("Settings");
  const card = await screen.findByRole("region", { name: "Notices" });
  const names = ["A site goes down or comes back", "A new vulnerability", "A certificate is about to end", "A domain is about to end", "A site needs a new sign-in", "Backups fail or stop happening", "A client's report waits for you", "A site looks different after updates that ran by themselves"];
  expect(within(card).getAllByRole("switch").map((s) => (s as HTMLInputElement).labels![0].textContent)).toEqual(names);
  for (const s of within(card).getAllByRole("switch")) expect(s).toBeChecked();
  for (const [i, kind] of (["down", "vulnerability", "certificate", "domain", "sign_in", "backup", "report", "looks"] as const).entries()) {
    fireEvent.click(within(card).getByRole("switch", { name: names[i] }));
    await waitFor(() => expect(saved.notices[kind]).toBe(false));
    await waitFor(() => expect(within(card).getByRole("switch", { name: names[i] })).toBeEnabled());
  }
  expect(saved).toEqual({ ...SETTINGS, notices: { down: false, vulnerability: false, certificate: false, domain: false, sign_in: false, backup: false, report: false, looks: false } });
  fireEvent.click(within(card).getByRole("button", { name: "Send a test notice" }));
  expect((await screen.findAllByText("Test notice sent.")).length).toBeGreaterThan(0);
  blocked = true;
  await waitFor(() => expect(within(card).getByRole("button", { name: "Send a test notice" })).toBeEnabled());
  fireEvent.click(within(card).getByRole("button", { name: "Send a test notice" }));
  expect((await screen.findAllByText(/^Your system blocks notices from WP Sites HQ\./)).length).toBeGreaterThan(0);
});
