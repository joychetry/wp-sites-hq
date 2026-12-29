// SPDX-License-Identifier: GPL-3.0-or-later
// Each monitoring state, on every page that shows one: they must agree.
import { NO_RULES } from "./demo";
import { configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import App from "./App";
import { summary, withMonitors } from "./fleet";
import { site } from "./test-fixtures";
import { siteStatus, type Monitor, type Site } from "./api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
// Each page is a lazy chunk, slow to load the first time on a busy machine.
configure({ asyncUtilTimeout: 5000 });
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  mockInvoke.mockReset();
  localStorage.clear();
});

const NOW = Math.floor(Date.now() / 1000);
const REFUSED = "Answered, but refused the check (403). A firewall or password may be blocking it.";
const mon = (site_id: number, over: Partial<Monitor> = {}): Monitor => ({
  site_id, public: true, checked_at: NOW - 60, up: true, status: 200, ms: 400, error: "", note: "", checking_since: null, offline: false,
  down_since: null, uptime_day: 100, uptime_month: 100, day: [], cert_expires: null, cert_seen: null, domain: null, domain_expires: null, domain_seen: null, domain_note: "", pagespeed: null, ...over,
});
const SITES = [
  site({ id: 1, name: "Alpha", group: "Shops" }),
  site({ id: 2, name: "Beta", health: "down", health_detail: "The home page answered 404 (not found)." }),
  site({ id: 3, name: "Gamma", health_detail: REFUSED }),
  site({ id: 4, name: "Delta" }),
  site({ id: 5, name: "Epsilon", health: "unknown", health_detail: "", checked_at: null }),
];
const MONITORS = [
  mon(1),
  mon(2, { up: false, status: 404, error: "The home page answered 404 (not found).", down_since: NOW - 600 }),
  mon(3, { status: 403, note: REFUSED }),
  mon(4, { checking_since: NOW - 20, checked_at: NOW - 300 }),
  mon(5, { up: null, checked_at: null, uptime_day: null, uptime_month: null }),
];

/** The core, with some answers replaced. A string is a failure. */
function serve(sites: Site[], monitors: Monitor[], over: Record<string, (args: Record<string, unknown>) => unknown> = {}) {
  const answers: Record<string, (args: Record<string, unknown>) => unknown> = {
    core_status: () => ({ version: "1", pid: 1, role: "operator", headless: false, home: "" }),
    sites_list: () => sites,
    monitors_list: () => monitors,
    autostart_get: () => false,
    ...over,
  };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => answers[cmd]?.((args ?? {}) as Record<string, unknown>) ?? null);
}
const go = (name: string) => fireEvent.click(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: new RegExp(`^${name}`) }));
const row = async (name: string) => (await screen.findByText(name, { selector: "table *" })).closest("tr")!;

test("every state reads the same on Overview, Sites, Monitoring and the sidebar", async () => {
  serve(SITES, MONITORS);
  render(<App />);
  // Overview: one down, two up (one with a note), one checked again, one never checked.
  expect(await screen.findByText(/^One site is down\. Two are fine\. One is being checked again\. One not checked yet\.$/)).toBeInTheDocument();
  expect(await screen.findByRole("img", { name: "Sites: 2 up, 1 down, 1 checking again, 1 not checked" })).toBeInTheDocument();
  expect(within(await row("Delta")).getByText("Checking again")).toBeInTheDocument();
  expect(within(await row("Delta")).getByText("Was up 5 min ago")).toBeInTheDocument();
  expect(within(await row("Epsilon")).queryByText("No answer")).toBeNull();
  const todo = screen.getByRole("region", { name: "To do" });
  expect(todo).toHaveTextContent("Gamma answered, but refused the check (403).");
  expect(todo).not.toHaveTextContent("Delta");
  expect(screen.getByRole("button", { name: /^Monitoring ?1 ?down$/ })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^1 site needs attention/ })).toBeInTheDocument();

  go("Sites");
  await screen.findByRole("grid", { name: "Sites" });
  expect(within(await row("Delta")).getByText("Checking again")).toBeInTheDocument();
  expect(within(await row("Beta")).getByText("Down")).toBeInTheDocument();
  expect(within(await row("Gamma")).getByText("Healthy")).toBeInTheDocument();
  expect(within(await row("Epsilon")).getByText("Not checked")).toBeInTheDocument();

  go("Monitoring");
  const stats = await screen.findByRole("region", { name: "Your sites at a glance" });
  expect(stats).toHaveTextContent("Home pages up2 of 5");
  expect(within(stats).getByRole("img", { name: "2 up, 1 down, 1 checking again, 1 not checked" })).toBeInTheDocument();
  expect(stats).toHaveTextContent("From the 2 pages that answered.");
  const table = screen.getByRole("table", { name: "Monitoring" });
  const [, , beta, delta, epsilon, gamma] = within(table).getAllByRole("row");
  expect(beta).toHaveTextContent("Down");
  expect(beta).toHaveTextContent("since 10 min ago");
  expect(delta).toHaveTextContent("Checking againWas up 5 min ago");
  expect(epsilon).toHaveTextContent("Not checked");
  // A refused check is up with a note, never red.
  expect(within(gamma).getByText("Up").closest(".st")).toHaveClass("ok");
  expect(within(gamma).getByText(REFUSED)).not.toHaveClass("danger");
});

test("the Monitoring badge counts the sites shown, not the ones in other groups", async () => {
  serve([SITES[0], { ...SITES[1], group: "Clients" }], MONITORS.slice(0, 2));
  render(<App />);
  expect(await screen.findByRole("button", { name: /^Monitoring ?1 ?down$/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("combobox", { name: "Sites to show" }));
  fireEvent.click(screen.getByRole("option", { name: /^Shops/ }));
  expect(screen.getByRole("button", { name: /^Monitoring$/ })).toBeInTheDocument();
});

test("offline is one calm banner, the last known values stay, and nothing says it checked", async () => {
  serve(SITES.slice(0, 2), MONITORS.slice(0, 2).map((m) => ({ ...m, offline: true })));
  render(<App />);
  expect(await screen.findByText(/^This computer is offline\. Checks are paused\. Your sites show/)).toBeInTheDocument();
  expect(screen.getByText("Offline, checks paused")).toBeInTheDocument();
  fireEvent.click(screen.getAllByRole("button", { name: "Check all sites" })[0]);
  expect((await screen.findAllByText("This computer is offline. Checks are paused.")).length).toBeGreaterThan(0);
  expect(screen.queryByText(/^Checked all/)).toBeNull();

  go("Monitoring");
  const again = await screen.findByRole("button", { name: "Try again" });
  const table = screen.getByRole("table", { name: "Monitoring" });
  expect(table).toHaveTextContent("200 OK400 msChecked 1 min ago");
  expect(table).toHaveTextContent("Down");
  fireEvent.click(again);
  expect((await screen.findAllByText("This computer is still offline.")).length).toBeGreaterThan(0);
  expect(mockInvoke).toHaveBeenCalledWith("monitors_check", { id: undefined });
});

test("Check again on the Overview stays busy until the site is settled", async () => {
  let settle = () => {};
  serve(SITES.slice(0, 2), MONITORS.slice(0, 2), { site_check: () => new Promise<void>((ok) => (settle = ok)) });
  render(<App />);
  fireEvent.click(await screen.findByRole("button", { name: "Check again" }));
  const busy = await screen.findByRole("button", { name: "Checking…" });
  fireEvent.click(busy);
  expect(mockInvoke.mock.calls.filter(([c]) => c === "site_check")).toEqual([["site_check", { id: 2 }]]);
  settle();
  expect(await screen.findByRole("button", { name: "Check again" })).toBeInTheDocument();
});

test("the Settings switch shows what the system says, on opening and after a change that fails", async () => {
  let system = false;
  serve([SITES[0]], [MONITORS[0]], {
    app_settings_get: () => ({ report_name: "", report_footer: "", report_accent: "", white_label: false, search_console: false, agentedseo: false, auto_update: false, notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true }, ...NO_RULES }),
    autostart_get: () => system,
    autostart_set: (a) => (a.on ? (system = true) : Promise.reject("Couldn't turn off starting with this computer. Your system said: read-only")),
  });
  render(<App />);
  await screen.findByText(/healthy/);
  go("Settings");
  const name = "Start WP Sites HQ when this computer starts";
  await waitFor(() => expect(screen.getByRole("switch", { name })).toBeEnabled());
  expect(screen.getByRole("switch", { name })).not.toBeChecked();
  fireEvent.click(screen.getByRole("switch", { name }));
  await waitFor(() => expect(screen.getByRole("switch", { name })).toBeChecked());
  fireEvent.click(screen.getByRole("switch", { name }));
  expect((await screen.findAllByText(/^Couldn't turn off starting with this computer/)).length).toBeGreaterThan(0);
  await waitFor(() => expect(screen.getByRole("switch", { name })).toBeChecked());
  // Turned off in the system meanwhile: opening Settings again reads it.
  system = false;
  go("Sites");
  await screen.findByRole("grid", { name: "Sites" });
  go("Settings");
  await waitFor(() => expect(screen.getByRole("switch", { name })).toBeEnabled());
  expect(screen.getByRole("switch", { name })).not.toBeChecked();
});

test("a system that can't be read says so and leaves the switch off limits", async () => {
  serve([SITES[0]], [MONITORS[0]], { autostart_get: () => Promise.reject("Couldn't read whether WP Sites HQ starts with this computer.") });
  render(<App />);
  await screen.findByText(/healthy/);
  go("Settings");
  expect(await screen.findByText(/^Couldn't read whether/)).toBeInTheDocument();
  expect(screen.getByRole("switch", { name: /^Start WP Sites HQ/ })).toBeDisabled();
});

test("Monitoring offers to start with this computer, and is one quiet line once it does", async () => {
  let system = false;
  serve([SITES[0]], [MONITORS[0]], { autostart_get: () => system, autostart_set: () => (system = true) });
  render(<App />);
  await screen.findByText(/healthy/);
  go("Monitoring");
  fireEvent.click(await screen.findByRole("button", { name: "Start with this computer" }));
  expect(await screen.findByText("WP Sites HQ now starts with this computer.")).toBeInTheDocument();
  go("Sites");
  await screen.findByRole("grid", { name: "Sites" });
  go("Monitoring");
  expect(await screen.findByText(/^Checks run while WP Sites HQ is open or in the tray/)).toBeInTheDocument();
  expect(screen.queryByText(/^Monitoring runs only while/)).toBeNull();
});

test("down comes before an expired sign-in, and a site being checked again is never called healthy", () => {
  expect(siteStatus(site({ health: "down", sign_in_again: true })).label).toBe("Down");
  const [again] = withMonitors([site()], [mon(1, { checking_since: NOW })]);
  expect(siteStatus(again)).toEqual({ tone: "unknown", label: "Checking again", was: "Was up 1 min ago" });
  expect(summary([again, site({ id: 2 }), site({ id: 3 })])).toEqual({ lead: "Two of three sites are healthy.", rest: "One is being checked again." });
  expect(summary([site({ health: "down" })], true).lead).toBe("This computer is offline.");
});
