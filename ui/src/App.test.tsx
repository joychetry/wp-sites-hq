// SPDX-License-Identifier: GPL-3.0-or-later
import { act, render, screen, fireEvent, within } from "@testing-library/react";
import { listen } from "@tauri-apps/api/event";
import { invoke } from "@tauri-apps/api/core";
import App, { SECTIONS } from "./App";
import { site, choose } from "./test-fixtures";
import { leaveGuard } from "./fleet";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);

const STATUS = { version: "0.0.1", pid: 7, role: "operator", headless: false, home: "/data" };

function serve(sites = [site(), site({ id: 2, name: "WP Sites HQ Test", url: "https://wpshq-test.local" })]) {
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "core_status") return STATUS;
    if (cmd === "sites_list") return sites;
    return null;
  });
}

afterEach(() => {
  mockInvoke.mockReset();
  localStorage.clear();
});

test("shows every section in the sidebar, the sentence and the version", async () => {
  serve();
  render(<App />);
  const nav = screen.getByRole("navigation", { name: "Main" });
  for (const s of SECTIONS) {
    expect(within(nav).getByRole("button", { name: new RegExp(`^${s}`) })).toBeInTheDocument();
  }
  expect(screen.getByRole("button", { name: "Overview" })).toHaveAttribute("aria-current", "page");
  expect(await screen.findByText("Both sites are healthy.", undefined, { timeout: 5000 })).toBeInTheDocument();
  expect(screen.getByText("v0.0.1")).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith("core_status");
});

const upd = (over: object = {}) => ({ current: "0.1.0", checked_at: 1, found: null, ready: false, progress: null, ...over });
const found = (version: string) => ({ version, notes: "- Faster", date: 1761696000 });

test("a new version is announced once, stays until closed, however often the app checks", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  serve();
  const base = mockInvoke.getMockImplementation()!;
  let status = upd({ found: found("0.2.0") });
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => (cmd === "app_update_status" ? status : base(cmd, args as never)));
  render(<App />);
  const note = "WP Sites HQ 0.2.0 is out.";
  // App mounts its own toast region next to the test setup's, so the note shows in both.
  const shown = (await screen.findAllByText(note)).length;
  expect(screen.getAllByRole("button", { name: "See what's new" }).length).toBeGreaterThan(0);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(screen.getAllByText(note).length).toBe(shown);
  // The six-hourly check finds the same version again: no second note.
  const recheck = vi.mocked(listen).mock.calls.filter(([e]) => e === "app-update").at(-1)![1] as () => void;
  await act(async () => recheck());
  await act(async () => recheck());
  expect(screen.getAllByText(note).length).toBe(shown);
  status = upd({ found: found("0.3.0") });
  await act(async () => recheck());
  expect((await screen.findAllByText("WP Sites HQ 0.3.0 is out.")).length).toBe(shown);
  vi.useRealTimers();
});

test("installing by itself waits while the editor has unsaved changes, then tries each minute", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  serve();
  const base = mockInvoke.getMockImplementation()!;
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    if (cmd === "app_update_status") return upd({ found: found("0.2.0"), ready: true });
    if (cmd === "app_update_install") return false;
    return base(cmd, args as never);
  });
  const installs = () => mockInvoke.mock.calls.filter(([c]) => c === "app_update_install");
  leaveGuard.ask = () => {};
  render(<App />);
  await screen.findAllByText("WP Sites HQ 0.2.0 is out.");
  await vi.advanceTimersByTimeAsync(120_000);
  expect(installs()).toHaveLength(0);
  leaveGuard.ask = null;
  await vi.advanceTimersByTimeAsync(60_000);
  expect(installs()).toEqual([["app_update_install", { whenIdle: true }]]);
  // The core said not now (a job runs): it asks again a minute later.
  await vi.advanceTimersByTimeAsync(60_000);
  expect(installs()).toHaveLength(2);
  vi.useRealTimers();
});

test("switches section from the rail", async () => {
  serve();
  render(<App />);
  fireEvent.click(screen.getByRole("button", { name: /^Sites/ }));
  expect(screen.getByRole("heading", { level: 1, name: /^Sites/ })).toBeInTheDocument();
  expect(await screen.findByRole("grid", { name: "Sites" })).toBeInTheDocument();
});

test("the top bar says when sites were checked and how many need attention, as pills", async () => {
  serve([site(), site({ id: 2, health: "down", health_detail: "No answer." })]);
  render(<App />);
  expect(await screen.findByText("Checked 2 min ago")).toHaveAttribute("aria-hidden", "true");
  expect(screen.getByText(/^Last checked: /)).toHaveClass("sr-only");
  const go = screen.getByRole("button", { name: "1 site needs attention, show on Sites" });
  // The number beside Sites is the same one, not how many sites there are.
  expect(within(screen.getByRole("navigation", { name: "Main" })).getByRole("button", { name: /^Sites/ })).toHaveTextContent(/^Sites1/);
  expect(go).toHaveTextContent(/^1 site needs attention/);
  fireEvent.click(go);
  expect(screen.getByRole("heading", { level: 1, name: /^Sites/ })).toBeInTheDocument();
  // It opens on the Needs attention tab, so only the sites it counted show.
  expect(await screen.findByRole("button", { name: /^Needs attention/ })).toHaveAttribute("aria-pressed", "true");
});

test("shows the core error in plain words", async () => {
  mockInvoke.mockRejectedValue("WP Sites HQ is already running (pid 42).");
  render(<App />);
  expect(await screen.findByRole("heading", { name: "WP Sites HQ couldn't start" })).toBeInTheDocument();
  // What is wrong comes before what may help with anything.
  expect(screen.getAllByRole("alert")[0]).toHaveTextContent(/couldn't start.*already running \(pid 42\).*Nothing was changed/);
});

test("Ctrl K opens the palette and runs a command", async () => {
  serve();
  render(<App />);
  await screen.findByText("Both sites are healthy.");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  const input = screen.getByRole("combobox", { name: "Search or run a command" });
  fireEvent.change(input, { target: { value: "hq test" } });
  expect(screen.getByRole("option", { name: /WP Sites HQ Test/ })).toHaveAttribute("aria-selected", "true");
  fireEvent.keyDown(input, { key: "Enter" });
  expect(screen.queryByRole("dialog", { name: "Search or run a command" })).not.toBeInTheDocument();
  expect(screen.getByRole("complementary", { name: "WP Sites HQ Test details" })).toBeInTheDocument();
});

test.each([
  ["restore", "Go to Backups"],
  ["people", "Go to Users"],
  ["ssl certificate", "Go to Monitoring"],
  ["dark mode", "Look: theme, density and text size"],
  ["recovery key", "Backup folder, recovery key, what is left out and how many are kept"],
  ["slack", "Alerts by email, Slack, Discord or Telegram"],
  ["autostart", "This computer: start with it"],
])("the palette finds %s by a word a person would type", async (typed, label) => {
  serve();
  render(<App />);
  await screen.findByText("Both sites are healthy.");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  fireEvent.change(screen.getByRole("combobox", { name: "Search or run a command" }), { target: { value: typed } });
  expect(screen.getByRole("option", { name: new RegExp(label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")) })).toBeInTheDocument();
});

test("the theme is the system's until light or dark is picked", async () => {
  serve();
  render(<App />);
  expect(screen.getByRole("button", { name: "Theme: same as my computer" })).toHaveAttribute("aria-pressed", "true");
  expect(document.documentElement.dataset.theme).toBe("light");
  fireEvent.click(screen.getByRole("button", { name: "Theme: dark" }));
  expect(screen.getByRole("button", { name: "Theme: dark" })).toHaveAttribute("aria-pressed", "true");
  expect(document.documentElement.dataset.theme).toBe("dark");
  expect(localStorage.getItem("mc-theme")).toBe("dark");
});

test("the scope switcher narrows to a group", async () => {
  serve([site({ group: "Clients" }), site({ id: 2, name: "Own", url: "https://own.local" })]);
  render(<App />);
  await screen.findByText("Both sites are healthy.");
  choose(screen.getByRole("combobox", { name: "Sites to show" }), "Clients");
  expect(screen.getByText("Your one site is healthy.")).toBeInTheDocument();
});

test("rows are comfortable until Settings picks compact, and it is remembered", async () => {
  serve();
  const { unmount } = render(<App />);
  expect(document.documentElement.dataset.density).toBe("comfortable");
  fireEvent.click(screen.getByRole("button", { name: "Settings" }));
  fireEvent.click(await screen.findByRole("button", { name: "Compact" }, { timeout: 5000 }));
  expect(document.documentElement.dataset.density).toBe("compact");
  unmount();
  render(<App />);
  expect(document.documentElement.dataset.density).toBe("compact");
});

test("the palette logs in to a site's dashboard where the connection can", async () => {
  serve([site({ capabilities: { operator: true, abilities: ["create-login-link"] } }), site({ id: 2, name: "Plain" })]);
  render(<App />);
  await screen.findByText("Both sites are healthy.");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  const input = screen.getByRole("combobox", { name: "Search or run a command" });
  fireEvent.change(input, { target: { value: "dashboard" } });
  expect(screen.queryByRole("option", { name: /Plain's dashboard/ })).toBeNull();
  fireEvent.click(screen.getByRole("option", { name: /Log in to MC A's dashboard/ }));
  expect(mockInvoke).toHaveBeenCalledWith("site_login", { id: 1 });
});

test("a post found in the palette opens in the editor on Content", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  const ready = site({ capabilities: { operator: true, abilities: ["list-post-types"] } });
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "core_status") return STATUS;
    if (cmd === "sites_list") return [ready];
    if (cmd === "content_search") return { hits: [{ site_id: 1, post_type: "post", id: 9, title: "Menu news", status: "publish", link: "https://a.test/news" }], failed: [] };
    if (cmd === "content_types") return [{ name: "post", label: "Posts", singular: "Post", hierarchical: false, supports: ["title", "editor"], can_publish: true, can_delete: true, taxonomies: [], rest_base: "posts" }];
    if (cmd === "content_get") return new Promise(() => {});
    return null;
  });
  render(<App />);
  await screen.findByText("Your one site is healthy.");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  fireEvent.change(screen.getByRole("combobox", { name: "Search or run a command" }), { target: { value: "menu" } });
  fireEvent.click(await screen.findByRole("option", { name: /Menu news Post · MC A · Published/ }));
  expect(await screen.findByRole("heading", { name: "Edit post on MC A" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Content" })).toHaveAttribute("aria-current", "page");
  expect(mockInvoke).toHaveBeenCalledWith("content_types", { id: 1 });
  vi.useRealTimers();
});

test("a plugin found in the palette opens Plugins filtered to it, a client opens its sheet", async () => {
  const s = site({ client_id: 1, client: "Rosa" });
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (cmd === "core_status") return STATUS;
    if (cmd === "sites_list") return [s];
    if (cmd === "inventory_list") return [{ site_id: 1, fetched_at: 0, inventory: { plugins: [{ id: "woocommerce/woocommerce.php", name: "WooCommerce", version: "10.2.0", active: true, update: null, auto_update: false }], themes: [] } }];
    if (cmd === "clients_list") return [{ id: 1, name: "Rosa", email: "rosa@x.test", notes: "" }];
    if (cmd === "costs_list") return [];
    return null;
  });
  render(<App />);
  await screen.findByText("Your one site is healthy.");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  fireEvent.change(screen.getByRole("combobox", { name: "Search or run a command" }), { target: { value: "woo" } });
  fireEvent.click(await screen.findByRole("option", { name: /^WooCommerce On MC A/ }));
  expect(await screen.findByRole("searchbox", { name: "Find a plugin" })).toHaveValue("WooCommerce");
  // The line under the title follows the view.
  expect(screen.getByText("Every plugin on every site in one grid. Open a cell to manage that plugin on that site.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "By plugin" }));
  expect(screen.getByText("Every plugin on every site, one at a time. Open a site to manage that plugin there.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "By site" }));
  expect(screen.getByText("Every site and its plugins. Open a plugin to manage it on that site.")).toBeInTheDocument();
  localStorage.removeItem("mc-matrix-view-plugins");
  fireEvent.keyDown(document, { key: "k", ctrlKey: true });
  fireEvent.change(screen.getByRole("combobox", { name: "Search or run a command" }), { target: { value: "rosa@" } });
  fireEvent.click(await screen.findByRole("option", { name: /^Rosa/ }));
  expect(await screen.findByRole("dialog", { name: /Rosa/ })).toBeInTheDocument();
});

test("a job the app closed in the middle of is said at the next start, until someone looks", async () => {
  serve();
  const base = mockInvoke.getMockImplementation()!;
  const item = { id: 1, site_id: 1, site_name: "MC A", action: { do: "update_core" }, label: "Update WordPress", from_version: "7.1", to_version: "7.2", state: "failed", message: "WP Sites HQ closed during this change. 7.2 is installed now. The home page works." };
  const job = { id: 4, title: "Update WordPress on MC A", created_at: 0, finished_at: 1, items: [item] };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => (cmd === "jobs_list" ? [{ ...job, id: 5, items: [] }, job] : cmd === "job_get" ? job : base(cmd, args as never)));
  const { unmount } = render(<App />);
  expect((await screen.findAllByText("WP Sites HQ closed before “Update WordPress on MC A” finished.")).length).toBeGreaterThan(0);
  fireEvent.click(screen.getAllByRole("button", { name: "See what happened" })[0]);
  expect(await screen.findByText(/7\.2 is installed now\. The home page works\./)).toBeInTheDocument();
  unmount();
  render(<App />);
  await screen.findByText("v0.0.1");
  expect(screen.queryByText(/^WP Sites HQ closed before/)).toBeNull();
});
