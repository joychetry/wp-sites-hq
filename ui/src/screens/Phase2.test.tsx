// SPDX-License-Identifier: GPL-3.0-or-later
// Updates, the Plugins and Themes matrix, Install and the job sheet.
import { act, cleanup, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { fixes, planTitle, Updates, updatesOf } from "./Updates";
import { Matrix, affected, cellOf, isConnector, olderStable, vulnOf } from "./Matrix";
import { Install, shortName } from "./Install";
import { checksLine, JobSheet, outcome, plainReason, type PlanRow } from "../components/JobSheet";
import { HeadSlot } from "../components/ui";
import { site } from "../test-fixtures";
import type { Item, Job, SiteInventory } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
beforeEach(() => void mockInvoke.mockResolvedValue(null));
afterEach(() => mockInvoke.mockReset());

const TOOLS = ["get-site-snapshot", "update-plugin", "rollback-plugin", "list-plugin-versions", "activate-plugin", "deactivate-plugin", "uninstall-plugin", "set-plugin-auto-update", "install-plugin", "update-theme", "update-core"];
const WOO = "woocommerce/woocommerce.php";
const item = (over: Partial<Item> = {}): Item => ({ id: WOO, name: "WooCommerce", version: "10.2.0", active: true, auto_update: false, update: "10.3.0", ...over });
const inv = (site_id: number, over: Partial<SiteInventory["inventory"]> = {}): SiteInventory => ({
  site_id,
  fetched_at: Math.floor(Date.now() / 1000) - 60,
  inventory: { wordpress: "7.1.3", wordpress_update: null, plugins: [item()], themes: [], translations: 0, updates_known: true, needs_credentials: false, ...over },
});

const A = site({ id: 1, name: "Alpha", capabilities: { operator: true, abilities: TOOLS } });
const B = site({ id: 2, name: "Beta", capabilities: { operator: true, abilities: TOOLS } });
const BASIC = site({ id: 3, name: "Basic", mode: "basic", capabilities: {} });
const DOWN = site({ id: 4, name: "Down", health: "down", capabilities: { abilities: TOOLS } });
const INV = new Map([
  [1, inv(1, { wordpress_update: "7.1.4", translations: 3 })],
  [2, inv(2)],
  [3, inv(3, { updates_known: false, plugins: [item({ update: null, auto_update: null })] })],
  [4, inv(4)],
]);

test("Updates lists every waiting update, says which sites are left out, and plans them", () => {
  const onPlan = vi.fn();
  render(<HeadSlot.Provider value={document.body}><Updates sites={[B, A, BASIC, DOWN]} inventory={INV} onPlan={onPlan} /></HeadSlot.Provider>);
  const table = screen.getByRole("table", { name: "Updates waiting" });
  // The head, then Alpha (WordPress, WooCommerce, translations) and Beta (WooCommerce), each under its site's row.
  expect(within(table).getAllByRole("row")).toHaveLength(7);
  expect(within(table).getByRole("checkbox", { name: "Select every update on Alpha" })).toBeInTheDocument();
  expect(within(table).getByText("7.1.4")).toBeInTheDocument();
  const out = screen.getByRole("region", { name: "Not in this list" });
  expect(out).toHaveTextContent("Basic mode can't see updates");
  expect(out).toHaveTextContent("Down when last checked");
  fireEvent.click(screen.getByRole("checkbox", { name: "Select Update WooCommerce on Beta" }));
  fireEvent.click(screen.getByRole("button", { name: "Update 1 selected" }));
  expect(onPlan).toHaveBeenLastCalledWith("Update WooCommerce on Beta", [
    expect.objectContaining({ site: "Beta", from: "10.2.0", to: "10.3.0", change: { site_id: 2, action: { do: "update_plugin", plugin: WOO } } }),
  ]);
  fireEvent.click(screen.getByRole("button", { name: "Update all 4" }));
  expect(onPlan.mock.calls[1][1]).toHaveLength(4);
  expect(onPlan.mock.calls[1][0]).toBe("4 updates on 2 sites");
  // The primary button follows the kind filter.
  fireEvent.click(screen.getByRole("button", { name: /^WordPress/ }));
  fireEvent.click(screen.getByRole("button", { name: "Update 1 shown" }));
  expect(onPlan.mock.lastCall).toEqual(["Update WordPress on Alpha", [expect.objectContaining({ change: { site_id: 1, action: { do: "update_core" } } })]]);
});

test("Updates: nothing waiting, and reading every site again", async () => {
  mockInvoke.mockResolvedValue(null);
  render(<HeadSlot.Provider value={document.body}><Updates sites={[BASIC]} inventory={INV} onPlan={vi.fn()} /></HeadSlot.Provider>);
  // Basic mode can't see updates, so nothing is called up to date.
  expect(screen.getByText("Updates can't be read now")).toBeInTheDocument();
  expect(screen.queryByText("No updates waiting")).toBeNull();
  expect(screen.getByText("Not known")).toBeInTheDocument();
  expect(screen.queryByText(/nothing waiting/)).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Check for updates" }));
  expect(mockInvoke).toHaveBeenCalledWith("inventory_refresh", { id: undefined });
  await waitFor(() => expect(screen.getByRole("button", { name: "Check for updates" })).toBeEnabled());
});

test("Updates marks an update that fixes a known vulnerability, and only when the new version has the fix", () => {
  const vuln = { kind: "plugin" as const, id: WOO, name: "WooCommerce", installed: "10.2.0", title: "Stored XSS", severity: "high", fixed_in: "10.3.0", link: null };
  const report = (fixed_in: string) => ({ site_id: 2, checked_at: 0, vulnerabilities: [{ ...vuln, fixed_in }], abandoned: [], checksums: null, notes: [] });
  const [woo] = updatesOf(B, INV.get(2));
  expect(fixes(woo, report("10.3.0"))?.title).toBe("Stored XSS");
  expect(fixes(woo, report("10.10.0"))).toBeUndefined();
  render(<HeadSlot.Provider value={document.body}><Updates sites={[B]} inventory={INV} reports={[report("10.3.0")]} onPlan={vi.fn()} /></HeadSlot.Provider>);
  expect(screen.getByText("Security fix")).toHaveClass("danger");
  expect(screen.getByText("Action needed")).toBeInTheDocument();
});

test("Updates marks a WordPress update as a fix only when the version offered is known to have fewer", () => {
  const report = (offer: { version: string | null; left: number | null } | null) => ({ site_id: 1, checked_at: 0, vulnerabilities: [{ kind: "wordpress" as const, id: "", name: "WordPress", installed: "7.1.3", title: "x", severity: null, fixed_in: null, link: null, count: 46, urgent: true, offer, todo: "" }], abandoned: [], checksums: null, notes: [] });
  const [core] = updatesOf(A, INV.get(1));
  expect(fixes(core, report({ version: "7.1.4", left: 24 }))).toBeDefined();
  expect(fixes(core, report({ version: "7.1.4", left: 46 }))).toBeUndefined();
  expect(fixes(core, report({ version: "7.1.4", left: null }))).toBeUndefined();
  expect(fixes(core, report({ version: "7.2", left: 0 }))).toBeUndefined();
  expect(fixes(core, report(null))).toBeUndefined();
  render(<HeadSlot.Provider value={document.body}><Updates sites={[A]} inventory={INV} reports={[report({ version: "7.1.4", left: 24 })]} onPlan={vi.fn()} /></HeadSlot.Provider>);
  expect(screen.getByText(/WordPress 7\.1\.3 has 46 known vulnerabilities\. 7\.1\.4 still has 24\./)).toBeInTheDocument();
});

test("updatesOf skips sites that need a sign-in or can't see updates", () => {
  expect(updatesOf(site({ sign_in_again: true }), INV.get(1))).toEqual([]);
  expect(updatesOf(BASIC, INV.get(3))).toEqual([]);
  expect(updatesOf(A, undefined)).toEqual([]);
  expect(updatesOf(A, INV.get(1)).map((r) => r.kind)).toEqual(["WordPress", "Plugin", "Translations"]);
});

function matrix(over: Partial<Omit<React.ComponentProps<typeof Matrix>, "onPlan" | "onRun">> = {}) {
  const props = { kind: "plugins" as const, sites: [A, B, BASIC], inventory: INV, onPlan: vi.fn(), onRun: vi.fn(), onInstall: vi.fn(), ...over };
  // The page head's action slot (App.tsx), where the screen puts Install and Update.
  const slot = document.createElement("div");
  document.body.append(slot);
  render(
    <HeadSlot.Provider value={slot}>
      <Matrix {...props} />
    </HeadSlot.Provider>,
  );
  return props;
}

test("the matrix has a row per plugin and a column per site, and arrow keys move between them", () => {
  const extra = new Map(INV);
  extra.set(2, inv(2, { plugins: [item(), item({ id: "akismet/akismet.php", name: "Akismet", version: "5.3", update: null, active: false })] }));
  matrix({ inventory: extra });
  const grid = screen.getByRole("grid", { name: "Plugins on every site" });
  expect(within(grid).getAllByRole("columnheader").map((h) => h.textContent)).toEqual(["Plugin", "Alpha", "Basic", "Beta"]);
  expect(within(grid).getAllByRole("rowheader").map((h) => h.querySelector("b")!.textContent)).toEqual(["WooCommerce", "Akismet"]);
  const cell = screen.getByRole("button", { name: /^WooCommerce on Alpha: 10.2.0, Update to 10.3.0/ });
  expect(cell).toHaveAttribute("tabindex", "0");
  expect(screen.getByRole("button", { name: /^Akismet on Alpha: Not installed/ })).toHaveAttribute("tabindex", "-1");
  expect(screen.getByRole("button", { name: /^Akismet on Beta: 5.3, Inactive/ })).toBeInTheDocument();
  cell.focus();
  fireEvent.keyDown(grid, { key: "ArrowDown" });
  expect(screen.getByRole("button", { name: /^Akismet on Alpha/ })).toHaveFocus();
  fireEvent.keyDown(grid, { key: "ArrowRight" });
  expect(screen.getByRole("button", { name: /^Akismet on Basic/ })).toHaveFocus();
  fireEvent.keyDown(grid, { key: "End" });
  expect(screen.getByRole("button", { name: /^Akismet on Beta/ })).toHaveFocus();
  fireEvent.keyDown(grid, { key: "ArrowUp" });
  expect(screen.getByRole("button", { name: /^WooCommerce on Beta/ })).toHaveFocus();
  fireEvent.keyDown(grid, { key: "Home" });
  expect(screen.getByRole("button", { name: /^WooCommerce on Alpha/ })).toHaveFocus();
  fireEvent.click(screen.getByRole("button", { name: "Show: Every site" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Only sites with updates" }));
  expect(screen.queryByRole("button", { name: /on Basic/ })).not.toBeInTheDocument();
});

test("the matrix finds a plugin by name and filters by status", () => {
  const extra = new Map(INV);
  extra.set(2, inv(2, { plugins: [item({ update: null }), item({ id: "akismet/akismet.php", name: "Akismet", version: "5.3", update: null, active: false })] }));
  matrix({ inventory: extra });
  fireEvent.change(screen.getByRole("searchbox", { name: "Find a plugin" }), { target: { value: "akis" } });
  expect(screen.queryByRole("button", { name: /^WooCommerce on/ })).not.toBeInTheDocument();
  fireEvent.change(screen.getByRole("searchbox", { name: "Find a plugin" }), { target: { value: "" } });
  fireEvent.click(screen.getByRole("button", { name: "Status: Any" }));
  fireEvent.click(screen.getByRole("menuitem", { name: "Update ready" }));
  expect(screen.queryByRole("button", { name: /^Akismet on/ })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: /^WooCommerce on Alpha/ })).toHaveAttribute("tabindex", "0");
});

test("a cell says what state it is in, in words", () => {
  const vuln = { kind: "plugin" as const, id: WOO, name: "WooCommerce", installed: "10.2.0", title: "XSS", severity: "high", fixed_in: "10.3.0", link: null };
  expect(cellOf("plugins", item(), vuln)).toEqual({ tone: "vuln", word: "Vulnerable\u00a0· fix ready" });
  expect(cellOf("plugins", item({ update: null }), vuln)).toEqual({ tone: "vuln", word: "Vulnerable" });
  expect(cellOf("plugins", item({ active: false }))).toEqual({ tone: "up", word: "Update to 10.3.0\u00a0· inactive" });
  expect(cellOf("themes", item())).toEqual({ tone: "up", word: "Update to 10.3.0\u00a0· active" });
  expect(cellOf("plugins", item({ update: null }))).toEqual({ tone: "on", word: "Active" });
  expect(cellOf("themes", item({ update: null, active: false }))).toEqual({ tone: "idle", word: "Installed" });
  expect(cellOf("plugins", undefined)).toEqual({ tone: "none", word: "Not installed" });
});

test("the inspector updates, deactivates and turns automatic updates on for one site", () => {
  const p = matrix();
  fireEvent.click(screen.getByRole("button", { name: /^WooCommerce on Alpha/ }));
  const insp = screen.getByRole("complementary", { name: "WooCommerce on Alpha" });
  fireEvent.click(within(insp).getByRole("button", { name: "Update to 10.3.0" }));
  expect(p.onRun).toHaveBeenLastCalledWith("Update WooCommerce on Alpha", [{ site_id: 1, action: { do: "update_plugin", plugin: WOO } }]);
  fireEvent.click(within(insp).getByRole("switch", { name: "Automatic updates" }));
  expect(p.onRun.mock.calls[1][1][0].action).toEqual({ do: "auto_update_plugin", plugin: WOO, on: true });
  fireEvent.click(within(insp).getByRole("button", { name: "Deactivate" }));
  expect(p.onPlan).toHaveBeenLastCalledWith("Deactivate WooCommerce on Alpha", [expect.objectContaining({ label: "Deactivate WooCommerce" })], "confirm", true);
  fireEvent.click(within(insp).getByRole("button", { name: "Update on 2 sites" }));
  expect(p.onPlan.mock.lastCall![0]).toBe("Update WooCommerce on 2 sites");
  expect(p.onPlan.mock.lastCall![1]).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: "Update 2 plugins" }));
  expect(p.onPlan.mock.lastCall![2]).toBe("plan");
});

test("olderStable: only stable releases below the installed one", () => {
  expect(olderStable("11.1.2", "11.2.1")).toBe(true);
  expect(olderStable("11.2", "11.2.1")).toBe(true);
  expect(olderStable("11.2.1", "11.2.1")).toBe(false);
  expect(olderStable("11.3.0", "11.2.1")).toBe(false);
  expect(olderStable("11.1.0-rc.1", "11.2.1")).toBe(false);
  expect(olderStable("11.2.1", "11.3.0-beta.1")).toBe(true);
  expect(olderStable("11.3.0", "11.3.0-beta.1")).toBe(false);
  expect(olderStable("1.0", "")).toBe(false);
});

test("rolling back asks the site for older versions, then confirms as a risky change", async () => {
  const offered = ["10.3.0-beta.1", "10.3.0", "10.2.0", "10.2.0-rc.1", "10.1.0"].map((version) => ({ version }));
  mockInvoke.mockResolvedValue({ installed: "10.2.0", versions: offered });
  const p = matrix();
  fireEvent.click(screen.getByRole("button", { name: /^WooCommerce on Alpha/ }));
  fireEvent.click(screen.getByRole("button", { name: "Choose an older version" }));
  expect(mockInvoke).toHaveBeenCalledWith("plugin_versions", { id: 1, plugin: WOO });
  const sheet = await screen.findByRole("dialog", { name: "Roll back WooCommerce on Alpha" });
  fireEvent.click(await within(sheet).findByRole("radio", { name: "10.1.0" }));
  // Only older stable releases: not the installed one, not newer ones, not betas or release candidates.
  expect(within(sheet).getAllByRole("radio").map((b) => b.closest("label")!.textContent)).toEqual(["10.1.0"]);
  expect(within(sheet).queryByRole("checkbox", { name: /automatic updates/ })).not.toBeInTheDocument();
  fireEvent.click(within(sheet).getByRole("button", { name: "Review the rollback" }));
  expect(p.onPlan).toHaveBeenLastCalledWith(
    "Roll back WooCommerce on Alpha",
    [expect.objectContaining({ from: "10.2.0", to: "10.1.0", change: { site_id: 1, action: { do: "rollback_plugin", plugin: WOO, version: "10.1.0" } } })],
    "confirm",
    true,
    expect.any(Function),
    "Back to the versions",
  );
  // Back from the review reopens the list on the version picked.
  act(() => p.onPlan.mock.lastCall![4]());
  const again = await screen.findByRole("dialog", { name: "Roll back WooCommerce on Alpha" });
  expect(await within(again).findByRole("radio", { name: "10.1.0" })).toBeChecked();
});

test("rolling back where automatic updates are on turns them off first", async () => {
  mockInvoke.mockResolvedValue({ installed: "10.2.0", versions: [{ version: "10.1.0" }] });
  const p = matrix({ inventory: new Map([[1, inv(1, { plugins: [item({ auto_update: true })] })]]), sites: [A] });
  fireEvent.click(screen.getByRole("button", { name: /^WooCommerce on Alpha/ }));
  fireEvent.click(screen.getByRole("button", { name: "Choose an older version" }));
  const sheet = await screen.findByRole("dialog", { name: "Roll back WooCommerce on Alpha" });
  expect(await within(sheet).findByRole("radio", { name: "10.1.0" })).toBeChecked();
  expect(within(sheet).getByRole("checkbox", { name: /^Turn automatic updates off/ })).toBeChecked();
  fireEvent.click(within(sheet).getByRole("button", { name: "Review the rollback" }));
  expect(p.onPlan.mock.lastCall![1].map((r: PlanRow) => r.change.action)).toEqual([
    { do: "auto_update_plugin", plugin: WOO, on: false },
    { do: "rollback_plugin", plugin: WOO, version: "10.1.0" },
  ]);
});

test("Basic mode: activate and delete only, and an active plugin is deactivated first", () => {
  matrix();
  fireEvent.click(screen.getByRole("button", { name: /^WooCommerce on Basic/ }));
  const insp = screen.getByRole("complementary", { name: "WooCommerce on Basic" });
  expect(within(insp).getByRole("button", { name: "Deactivate" })).toBeInTheDocument();
  expect(within(insp).queryByRole("button", { name: /Update to|Delete|automatic|older/ })).not.toBeInTheDocument();
});

test("themes: a site's active theme can't be deleted", () => {
  const themed = new Map([[1, inv(1, { themes: [item({ id: "twentytwentyfive", name: "Twenty Twenty-Five", version: "1.2", update: null })] })]]);
  const withThemes = site({ id: 1, name: "Alpha", capabilities: { abilities: [...TOOLS, "delete-theme", "activate-theme"] } });
  matrix({ kind: "themes", sites: [withThemes], inventory: themed, onInstall: undefined });
  expect(screen.queryByRole("button", { name: "Install a plugin" })).not.toBeInTheDocument();
  expect(screen.getByRole("button", { name: "No theme updates" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: /^Twenty Twenty-Five on Alpha/ }));
  expect(screen.getByText(/This is the theme the site uses/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Delete" })).not.toBeInTheDocument();
});

test("Install searches WordPress.org, skips sites that have it, then plans the install", async () => {
  mockInvoke.mockImplementation(async (cmd: string) => (cmd === "plugin_search" ? [{ slug: "woocommerce", name: "WooCommerce", version: "10.3.0", active_installs: 7000000, summary: "Sell online." }] : []));
  const onPlan = vi.fn();
  render(<Install sites={[A, site({ id: 5, name: "Fresh", capabilities: { abilities: TOOLS } })]} inventory={new Map([...INV, [5, inv(5, { plugins: [] })]])} onClose={vi.fn()} onPlan={onPlan} />);
  fireEvent.change(screen.getByRole("searchbox", { name: "Search WordPress.org plugins" }), { target: { value: "woo" } });
  fireEvent.click(screen.getByRole("button", { name: "Search" }));
  expect(await screen.findByText("7M sites use it")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Choose WooCommerce" }));
  expect(screen.getByRole("checkbox", { name: "Install on Alpha" })).toBeDisabled();
  expect(screen.getByText("Already installed.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "Activate it after installing" }));
  fireEvent.click(screen.getByRole("button", { name: "Review the change" }));
  expect(onPlan).toHaveBeenCalledWith(
    "Install WooCommerce on Fresh",
    [expect.objectContaining({ label: "Install WooCommerce", change: { site_id: 5, action: { do: "install_plugin", source: "woocommerce", activate: false } } })],
    expect.objectContaining({ chosen: [5], activate: false }),
  );
});

test("Install from a link needs a full address", () => {
  mockInvoke.mockResolvedValue([]);
  render(<Install sites={[A]} inventory={INV} onClose={vi.fn()} onPlan={vi.fn()} />);
  fireEvent.change(screen.getByPlaceholderText("https://example.com/my-plugin.zip"), { target: { value: "not a link" } });
  fireEvent.click(screen.getByRole("button", { name: "Use this link" }));
  expect(screen.getByRole("alert")).toHaveTextContent("full link");
});

const ROWS: PlanRow[] = [
  { site: "Alpha", label: "Update WooCommerce", from: "10.2.0", to: "10.3.0", change: { site_id: 1, action: { do: "update_plugin", plugin: WOO } } },
  { site: "Beta", label: "Update WooCommerce", from: "10.2.0", to: "10.3.0", change: { site_id: 2, action: { do: "update_plugin", plugin: WOO } } },
];

function job(over: Partial<Job> = {}): Job {
  return {
    id: 9,
    title: "Update WooCommerce on 2 sites",
    created_at: 0,
    finished_at: 1,
    proposed_by: "human",
    agent_app: null,
    confirmed_at: 0,
    declined_at: null,
    expired: false,
    items: [
      { id: 1, site_id: 1, site_name: "Alpha", action: ROWS[0].change.action, label: "Update WooCommerce", from_version: "10.2.0", to_version: "10.3.0", state: "done", message: "Updated." },
      { id: 2, site_id: 2, site_name: "Beta", action: ROWS[1].change.action, label: "Update WooCommerce", from_version: "10.2.0", to_version: "10.3.0", state: "failed", message: "The site took too long to answer." },
    ],
    ...over,
  };
}

test("a safe update that broke a site says it was rolled back and why, and isn't offered again", async () => {
  const reason = "Rolled back to 10.2.0. The home page answered 500 after the update: PHP Fatal error: Uncaught Error.";
  mockInvoke.mockImplementation(async () => job({ items: [{ ...job().items[1], state: "rolled_back", message: reason }] }));
  render(<JobSheet state={{ title: "Update WooCommerce", jobId: 9 }} onClose={vi.fn()} />);
  expect(await screen.findByText("Finished. 1 change was rolled back.")).toBeInTheDocument();
  expect(screen.getByText("Rolled back")).toHaveClass("warning");
  // The PHP error is behind a disclosure; the row says it plainly.
  expect(screen.getByText("Rolled back to 10.2.0 because the update broke the site.")).toBeInTheDocument();
  expect(screen.getByText("Show the details").closest("details")).toHaveTextContent(reason);
  expect(screen.getByRole("progressbar", { name: "Changes finished" })).toHaveAttribute("aria-valuetext", "1 of 1 finished: 1 rolled back");
  expect(screen.queryByRole("button", { name: /Try the/ })).toBeNull();
});

test("the PHP error goes behind the details; what broke and what to do stay", () => {
  const plain = (message: string, state: "failed" | "rolled_back" = "failed") => plainReason({ state, message });
  const php = "PHP Fatal error: Uncaught Error: boom() in ABSPATH/wp-content/plugins/woocommerce/a.php on line 9";
  expect(plain(`WordPress 7.2 is installed, but /shop/ now answers 500: ${php}. The error comes from WooCommerce. WP Sites HQ doesn't put WordPress back.`)).toBe(
    "WordPress 7.2 is installed, but /shop/ now answers 500. The error comes from WooCommerce. WP Sites HQ doesn't put WordPress back.",
  );
  expect(plain(`Not updated: the site wasn't working before the update (${php}), so WP Sites HQ couldn't tell.`)).toBe("Not updated: the site wasn't working before the update, so WP Sites HQ couldn't tell.");
  expect(plain("Rolled back to 2.3. The error log got a new fatal error after the update: [28-Oct-2026 10:00:00 UTC] PHP Fatal error:  Uncaught TypeError in ABSPATH/a.php:9. Automatic updates for it were turned off.", "rolled_back")).toBe(
    "Rolled back to 2.3. The error log got a new fatal error after the update. Automatic updates for it were turned off.",
  );
});

const V11 = { ...A.capabilities, connector: { version: "1.1.0" } };
const V10 = { ...B.capabilities, connector: { version: "1.0.7" } };

test("the review says what is checked, that WordPress can't go back, and which sites run an older plugin", () => {
  const onShowOld = vi.fn();
  const core: PlanRow = { site: "Alpha", label: "Update WordPress", change: { site_id: 1, action: { do: "update_core" } } };
  render(
    <JobSheet
      state={{ title: "x", rows: [...ROWS, core], start: "confirm" }}
      sites={[{ ...A, capabilities: V11, check_pages: ["/shop/", "/cart/"] }, { ...B, capabilities: V10 }]}
      onShowOld={onShowOld}
      onClose={vi.fn()}
    />,
  );
  expect(screen.getByText("Each site's home page is checked before and after, and the pages you added on 1 of 2 sites.")).toBeInTheDocument();
  expect(screen.getByText("WordPress can't be put back by this app. Have a backup before you update it.")).toBeInTheDocument();
  expect(screen.getByText(/^Beta runs an older plugin version/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Show this site" }));
  expect(onShowOld).toHaveBeenCalled();
});

test("the line about checks counts pages, and is only there for updates", () => {
  const two = { ...A, check_pages: ["/shop/", "/cart/"] };
  expect(checksLine([two, { ...B, check_pages: ["/a/", "/b/"] }])).toBe("Each site's home page and 2 more pages are checked before and after.");
  expect(checksLine([two])).toBe("The home page and 2 more pages are checked before and after.");
  expect(checksLine([A, B])).toBe("Only home pages are checked. Add a shop or checkout page under Sites.");
  render(<JobSheet state={{ title: "x", rows: [{ site: "Alpha", label: "Activate", change: { site_id: 1, action: { do: "activate_plugin", plugin: WOO } } }], start: "confirm" }} sites={[A]} onClose={vi.fn()} />);
  expect(screen.queryByText(/checked/)).toBeNull();
});

test("a broken WordPress update names the plugin to turn off; what wasn't run is neutral and not retried", async () => {
  const [one, two] = job().items;
  const items: Job["items"] = [
    one,
    { ...two, id: 2, action: { do: "update_core" }, message: "WordPress 7.2 is installed, but /shop/ now answers 500.", blamed: { plugin: WOO, name: "WooCommerce" }, landed: true },
    { ...two, id: 3, state: "skipped", message: "Not run: the WordPress update broke Beta." },
    { ...two, id: 4, state: "rolled_back", message: "Rolled back to 10.2.0." },
  ];
  mockInvoke.mockImplementation(async () => job({ items }));
  render(<JobSheet state={{ title: "Updates", jobId: 9 }} onClose={vi.fn()} />);
  expect(await screen.findByText("Finished. 1 change done, 1 failed, 1 rolled back, 1 not run.")).toBeInTheDocument();
  expect(screen.getByText("Not run", { exact: true })).not.toHaveClass("danger");
  expect(screen.getByRole("progressbar")).toHaveAttribute("aria-valuetext", "4 of 4 finished: 1 done, 1 failed, 1 rolled back, 1 not run");
  fireEvent.click(screen.getByRole("button", { name: "Open the site" }));
  expect(mockInvoke).toHaveBeenCalledWith("site_open", { id: 2 });
  // 7.2 is installed, so trying again would do nothing.
  expect(screen.queryByRole("button", { name: /^Try / })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Turn off WooCommerce" }));
  await waitFor(() =>
    expect(mockInvoke).toHaveBeenCalledWith("job_start", { title: "Turn off WooCommerce on Beta", changes: [{ site_id: 2, action: { do: "deactivate_plugin", plugin: WOO } }] }),
  );
});

test("only the failed changes that didn't land are tried again", async () => {
  const [, two] = job().items;
  const theme = { do: "update_theme", theme: "storefront" } as const;
  mockInvoke.mockImplementation(async () => job({ items: [{ ...two, id: 1, landed: true }, { ...two, id: 2, action: theme }] }));
  render(<JobSheet state={{ title: "Updates", jobId: 9 }} onClose={vi.fn()} />);
  fireEvent.click(await screen.findByRole("button", { name: "Try 1 of the 2 failed changes again" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("job_start", { title: "Try again: Updates", changes: [{ site_id: 2, action: theme }] }));
});

test("a theme with a kept version can be put back, and one without can't", () => {
  const onPlan = vi.fn();
  const theme = (kept_version: string | null) => item({ id: "storefront", name: "Storefront", version: "2.4", update: null, kept_version });
  const s = { ...A, capabilities: { ...V11, abilities: [...TOOLS, "restore-previous-version"] } };
  const show = (kept: string | null) =>
    render(<HeadSlot.Provider value={document.body}><Matrix kind="themes" sites={[s]} inventory={new Map([[1, inv(1, { themes: [theme(kept)] })]])} onPlan={onPlan} onRun={vi.fn()} onInstall={vi.fn()} /></HeadSlot.Provider>);
  show("2.3");
  fireEvent.click(screen.getByRole("button", { name: /^Storefront on Alpha/ }));
  fireEvent.click(screen.getByRole("button", { name: "Roll back to 2.3" }));
  const [title, rows, start, danger, , , intro] = onPlan.mock.lastCall!;
  expect([title, start, danger]).toEqual(["Roll back Storefront on Alpha", "confirm", true]);
  expect(rows[0].change).toEqual({ site_id: 1, action: { do: "rollback_theme", theme: "storefront", version: "2.3" } });
  expect(intro).toBe("Roll back Storefront to 2.3 on Alpha? Settings saved since the update stay as they are.");
  cleanup();
  show(null);
  fireEvent.click(screen.getByRole("button", { name: /^Storefront on Alpha/ }));
  expect(screen.queryByRole("button", { name: /^Roll back / })).toBeNull();
});

test("the job sheet goes plan, confirm, progress and only sends what stayed ticked", async () => {
  mockInvoke.mockImplementation(async (cmd: string) => (cmd === "job_start" ? job({ finished_at: null }) : job()));
  render(<JobSheet state={{ title: "Update WooCommerce on 2 sites", rows: ROWS, start: "plan" }} onClose={vi.fn()} />);
  expect(screen.getByText("Pick").closest("li")).toHaveAttribute("aria-current", "step");
  fireEvent.click(screen.getByRole("checkbox", { name: "Update WooCommerce on Beta" }));
  expect(screen.getByRole("checkbox", { name: "Every change on Beta" })).toHaveAttribute("aria-checked", "false");
  fireEvent.click(screen.getByRole("button", { name: "Review the change" }));
  expect(screen.getByText("Review").closest("li")).toHaveAttribute("aria-current", "step");
  fireEvent.click(screen.getByRole("button", { name: "Back" }));
  fireEvent.click(screen.getByRole("checkbox", { name: "Every change on Beta" }));
  fireEvent.click(screen.getByRole("button", { name: "Review 2 changes" }));
  fireEvent.click(screen.getByRole("button", { name: "Update 2 now" }));
  expect(mockInvoke).toHaveBeenCalledWith("job_start", { title: "Update WooCommerce on 2 sites", changes: ROWS.map((r) => r.change) });
  expect(await screen.findByText("Finished. 1 change done, 1 failed.")).toBeInTheDocument();
  expect(screen.getByText("The site took too long to answer.")).toBeInTheDocument();
  const bar = screen.getByRole("progressbar", { name: "Changes finished" });
  expect(bar).toHaveAttribute("aria-valuenow", "2");
  expect(bar).toHaveAttribute("aria-valuetext", "2 of 2 finished: 1 done, 1 failed");
  expect(screen.getByText("1 failed", { selector: ".jobmeter-key span" })).toBeInTheDocument();
  // A plain reason stays in the row, with nothing to open.
  expect(screen.queryByText("Show the details")).toBeNull();
  mockInvoke.mockImplementation(async (cmd: string) => (cmd === "job_start" ? job({ id: 10, finished_at: null }) : new Promise(() => {})));
  fireEvent.click(screen.getByRole("button", { name: "Try the failed change again" }));
  await waitFor(() =>
    expect(mockInvoke).toHaveBeenCalledWith("job_start", { title: "Try again: Update WooCommerce on 2 sites", changes: [ROWS[1].change] }),
  );
  // The retry button is gone, so focus must not fall out of the sheet.
  await waitFor(() => expect(screen.getByRole("button", { name: "Hide this panel" })).toHaveFocus());
});

test("a plan titled from its updates follows the ticks", () => {
  const named = ROWS.map((r, i) => ({ ...r, name: "WooCommerce", site: i ? "Beta" : "Alpha" }));
  render(<JobSheet state={{ title: planTitle(named), rows: named, start: "plan" }} onClose={vi.fn()} />);
  expect(screen.getByRole("dialog", { name: /^2 updates on 2 sites/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("checkbox", { name: "Update WooCommerce on Beta" }));
  expect(screen.getByRole("dialog", { name: /^Update WooCommerce on Alpha/ })).toBeInTheDocument();
});

test("a finished job of one change says so in words", async () => {
  mockInvoke.mockResolvedValue(job({ items: [job().items[0]] }));
  render(<JobSheet state={{ title: "Update WooCommerce on Alpha", jobId: 1 }} onClose={vi.fn()} />);
  expect(await screen.findByText("Finished. The change is done.")).toBeInTheDocument();
});

test("a risky single change starts at confirm with a red button, and a refused start says why", async () => {
  mockInvoke.mockRejectedValue("That site isn't in WP Sites HQ any more.");
  render(<JobSheet state={{ title: "Roll back WooCommerce on Alpha", rows: [ROWS[0]], start: "confirm", danger: true }} onClose={vi.fn()} />);
  expect(screen.getByText("This runs on the site as soon as you confirm.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Back" })).not.toBeInTheDocument();
  const go = screen.getByRole("button", { name: "Update WooCommerce" });
  expect(go).toHaveClass("danger");
  fireEvent.click(go);
  expect(await screen.findByRole("alert")).toHaveTextContent("any more");
});

test("a running job can be hidden and says it keeps going", async () => {
  mockInvoke.mockResolvedValue(job({ finished_at: null, items: [{ ...job().items[0], state: "running" }] }));
  const onClose = vi.fn();
  render(<JobSheet state={{ title: "Update WooCommerce on Alpha", jobId: 9 }} onClose={onClose} />);
  expect(await screen.findByText(/0 of 1 finished\. You can close this panel/)).toBeInTheDocument();
  expect(screen.getByText("Running")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Hide this panel" }));
  expect(onClose).toHaveBeenCalled();
});

test("a review opened from a form goes back to it; a change with nothing to pick has no Pick step", () => {
  const onClose = vi.fn();
  const onBack = vi.fn();
  const { unmount } = render(<JobSheet state={{ title: "Install X on Alpha", rows: [ROWS[0]], start: "confirm", onBack, backLabel: "Back to the form" }} onClose={onClose} />);
  expect(screen.getByRole("list", { name: "Steps" })).toHaveTextContent("Pick");
  fireEvent.click(screen.getByRole("button", { name: "Back to the form" }));
  expect(onClose).toHaveBeenCalled();
  expect(onBack).toHaveBeenCalled();
  unmount();
  render(<JobSheet state={{ title: "Delete X on Alpha", rows: [ROWS[0]], start: "confirm", danger: true }} onClose={vi.fn()} />);
  expect(screen.getByRole("list", { name: "Steps" })).not.toHaveTextContent("Pick");
  expect(screen.queryByRole("button", { name: /^Back/ })).not.toBeInTheDocument();
});

test("a known vulnerability reads the same on every site with that version, and marks older versions it covers", () => {
  const v = { kind: "plugin" as const, id: WOO, name: "WooCommerce", installed: "10.2.0", title: "XSS", severity: "high", fixed_in: "10.3.0", link: null };
  const reports = [{ site_id: 1, checked_at: 0, vulnerabilities: [v], abandoned: [], checksums: null, notes: [] }];
  expect(vulnOf(reports, "plugins", item())).toBe(v);
  expect(vulnOf(reports, "plugins", item({ version: "10.3.0" }))).toBeUndefined();
  expect(affected("10.1.0", [v])).toBe(true);
  expect(affected("10.3.0", [v])).toBe(false);
  expect(affected("3.29.0", [{ ...v, installed: "3.30.2", fixed_in: null }])).toBe(true);
  expect(affected("3.31.0", [{ ...v, installed: "3.30.2", fixed_in: null }])).toBe(false);
});

test("the plugin WP Sites HQ connects through can't be turned off or deleted from the inspector", () => {
  expect(isConnector("classic-monks/classic-monks.php")).toBe(true);
  expect(isConnector("classic-monks-pro/classic-monks-pro.php")).toBe(true);
  expect(isConnector("woocommerce/woocommerce.php")).toBe(false);
  const CM = item({ id: "classic-monks/classic-monks.php", name: "Classic Monks", update: null });
  matrix({ sites: [A], inventory: new Map([[1, inv(1, { plugins: [CM] })]]) });
  fireEvent.click(screen.getByRole("button", { name: /^Classic Monks on Alpha/ }));
  const insp = screen.getByRole("complementary", { name: "Classic Monks on Alpha" });
  expect(within(insp).queryByRole("button", { name: /Deactivate|Delete/ })).not.toBeInTheDocument();
  expect(insp).toHaveTextContent("WP Sites HQ reaches Alpha through this plugin");
});

test("WordPress.org names lose their tagline", () => {
  expect(shortName("Yoast SEO – Advanced SEO with real-time guidance")).toBe("Yoast SEO");
  expect(shortName("Rank Math SEO")).toBe("Rank Math SEO");
});

test("a finished job's outcome never leads with a zero", () => {
  expect(outcome(1, 1, 0)).toBe("1 change done, 1 failed");
  expect(outcome(0, 0, 1)).toBe("1 change was rolled back");
  expect(outcome(0, 2, 1)).toBe("2 changes failed, 1 rolled back");
  expect(outcome(4, 0, 1, 2)).toBe("4 changes done, 1 rolled back, 2 not run");
  expect(outcome(0, 0, 0, 2)).toBe("2 changes were not run");
});

describe("the matrix grouped views", () => {
  const MANY = Array.from({ length: 9 }, (_, i) => site({ id: 10 + i, name: `Site ${i + 1}`, capabilities: { operator: true, abilities: TOOLS } }));
  const MANY_INV = new Map(MANY.map((s) => [s.id, inv(s.id)]));
  // Beta has Akismet too, inactive and up to date.
  const EXTRA = new Map(INV);
  EXTRA.set(2, inv(2, { plugins: [item(), item({ id: "akismet/akismet.php", name: "Akismet", version: "5.3", update: null, active: false })] }));
  const head = (name: RegExp) => screen.getByRole("button", { name });
  afterEach(() => localStorage.removeItem("mc-matrix-view-plugins"));

  test("opens as the grid with a few sites, and grouped by plugin with more than 8", () => {
    matrix();
    expect(screen.getByRole("grid", { name: "Plugins on every site" })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: "Grid" })).toHaveAttribute("aria-pressed", "true");
    cleanup();
    matrix({ sites: MANY, inventory: MANY_INV });
    expect(screen.queryByRole("grid")).not.toBeInTheDocument();
    expect(screen.getByRole("button", { name: "By plugin" })).toHaveAttribute("aria-pressed", "true");
    const woo = head(/^WooCommerce woocommerce On 9 of 9 sites · 9 updates/);
    expect(woo).toHaveAttribute("aria-expanded", "false");
    // Closed: none of its 9 site rows are in the page.
    expect(screen.queryByRole("button", { name: /^WooCommerce on Site/ })).not.toBeInTheDocument();
    fireEvent.click(woo);
    expect(screen.getAllByRole("button", { name: /^WooCommerce on Site/ })).toHaveLength(9);
    expect(document.getElementById(woo.getAttribute("aria-controls")!)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Collapse all" }));
    expect(screen.queryByRole("button", { name: /^WooCommerce on Site/ })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Expand all" }));
    expect(screen.getAllByRole("button", { name: /^WooCommerce on Site/ })).toHaveLength(9);
  });

  test("remembers the view picked, over the default", () => {
    matrix();
    fireEvent.click(screen.getByRole("button", { name: "By site" }));
    expect(screen.queryByRole("grid")).not.toBeInTheDocument();
    expect(head(/^Alpha .* 1 plugin · 1 update$/)).toBeInTheDocument();
    cleanup();
    matrix();
    expect(screen.getByRole("button", { name: "By site" })).toHaveAttribute("aria-pressed", "true");
    fireEvent.click(screen.getByRole("button", { name: "Grid" }));
    expect(screen.getByRole("grid")).toBeInTheDocument();
    cleanup();
    // A remembered grid wins even with many sites.
    matrix({ sites: MANY, inventory: MANY_INV });
    expect(screen.getByRole("grid")).toBeInTheDocument();
    expect(localStorage.getItem("mc-matrix-view-plugins")).toBe("grid");
  });

  test("by plugin: a summary per plugin, a row per site that has it, and the row opens the inspector", () => {
    localStorage.setItem("mc-matrix-view-plugins", "item");
    matrix({ inventory: EXTRA });
    expect(head(/^WooCommerce woocommerce On 3 of 3 sites · 2 updates$/)).toBeInTheDocument();
    const aki = head(/^Akismet akismet On 1 of 3 sites · 1 inactive$/);
    fireEvent.click(aki);
    expect(aki).toHaveAttribute("aria-expanded", "true");
    expect(screen.getByText("Not on 2 sites")).toBeInTheDocument();
    const row = screen.getByRole("button", { name: "Akismet on Beta: 5.3, Inactive" });
    fireEvent.click(row);
    expect(row).toHaveAttribute("aria-pressed", "true");
    const insp = screen.getByRole("complementary", { name: "Akismet on Beta" });
    expect(within(insp).getByRole("button", { name: "Activate" })).toBeInTheDocument();
  });

  test("the empty inspector says what to pick in each view", () => {
    matrix();
    expect(screen.getByText("Pick a cell to manage that plugin on that site")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "By plugin" }));
    expect(screen.getByText("Pick a site to manage this plugin there")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "By site" }));
    expect(screen.getByText("Pick a plugin to manage it on that site")).toBeInTheDocument();
  });

  test("with nothing in the list the inspector doesn't ask to pick a cell", () => {
    matrix({ sites: [site({ ...A, sign_in_again: true })] });
    expect(screen.queryByText(/^Pick a/)).toBeNull();
    expect(screen.getByText("What you pick in the list shows here")).toBeInTheDocument();
    cleanup();
    matrix();
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "no such plugin" } });
    expect(screen.queryByText(/^Pick a/)).toBeNull();
  });

  test("tells the page which view it shows", () => {
    const onView = vi.fn();
    matrix({ onView });
    expect(onView).toHaveBeenLastCalledWith("grid");
    fireEvent.click(screen.getByRole("button", { name: "By site" }));
    expect(onView).toHaveBeenLastCalledWith("site");
  });

  test("by plugin: a plugin only on sites that can't be read says so, with nothing to open", () => {
    localStorage.setItem("mc-matrix-view-plugins", "item");
    const only = new Map(INV);
    only.set(4, inv(4, { plugins: [item({ id: "only/only.php", name: "Only Here", update: null })] }));
    matrix({ sites: [A, B, DOWN], inventory: only });
    expect(screen.queryByRole("button", { name: /^Only Here/ })).not.toBeInTheDocument();
    expect(screen.getByText("Only on sites not in this list")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Expand all" }));
    expect(screen.getByRole("button", { name: "Collapse all" })).toBeInTheDocument();
    expect(screen.queryByText(/Not on/)).not.toBeInTheDocument();
  });

  test("search and status filter the grouped views", () => {
    localStorage.setItem("mc-matrix-view-plugins", "item");
    matrix({ inventory: EXTRA });
    fireEvent.change(screen.getByRole("searchbox", { name: "Find a plugin" }), { target: { value: "akis" } });
    expect(screen.queryByRole("button", { name: /^WooCommerce woocommerce/ })).not.toBeInTheDocument();
    expect(head(/^Akismet akismet/)).toBeInTheDocument();
    fireEvent.change(screen.getByRole("searchbox", { name: "Find a plugin" }), { target: { value: "" } });
    fireEvent.click(screen.getByRole("button", { name: "Status: Any" }));
    fireEvent.click(screen.getByRole("menuitem", { name: "Update ready" }));
    expect(screen.queryByRole("button", { name: /^Akismet akismet/ })).not.toBeInTheDocument();
    // By site, the status applies to each row: Beta keeps WooCommerce (update ready), not Akismet; Basic has no update.
    fireEvent.click(screen.getByRole("button", { name: "By site" }));
    expect(screen.queryByRole("button", { name: /^Basic / })).not.toBeInTheDocument();
    fireEvent.click(head(/^Beta .* 1 plugin · 1 update$/));
    expect(screen.getByRole("button", { name: /^WooCommerce on Beta: 10.2.0, Update to 10.3.0/ })).toBeInTheDocument();
    expect(screen.queryByRole("button", { name: /^Akismet on Beta/ })).not.toBeInTheDocument();
  });
});
