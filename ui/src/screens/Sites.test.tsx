// SPDX-License-Identifier: GPL-3.0-or-later
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { Sites } from "./Sites";
import { Select } from "../components/controls";
import { site } from "../test-fixtures";
import { connectorInfo, pluginName } from "../api";

// What the panel says of backups is in Backups.test.tsx.
vi.mock("../api", async (real) => ({ ...(await real<typeof import("../api")>()), useBackups: () => ({ data: null, error: null, reload: () => {} }) }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => mockInvoke.mockReset());
// The inventory read (useInventory) and anything a test does not set up answer with nothing.
beforeEach(() => mockInvoke.mockImplementation(async () => []));

const SITES = [
  site({ id: 1, name: "Alpha" }),
  site({ id: 2, name: "Beta", mode: "basic", username: "admin", cm_version: null, capabilities: {} }),
  site({ id: 3, name: "Gamma", sign_in_again: true }),
];

function Harness() {
  return <Sites sites={SITES} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />;
}

test("table, statuses and the inspector for the focused site", () => {
  render(<Harness />);
  expect(screen.getAllByRole("row")).toHaveLength(4);
  expect(screen.getByRole("grid", { name: "Sites" })).toHaveTextContent("Basic");
  expect(screen.getAllByText("Sign-in expired").length).toBeGreaterThan(0);
  expect(screen.getByRole("complementary", { name: "Alpha details" })).toHaveTextContent("AccessFull");
});

test("keys: j moves, x selects, / filters, a adds", () => {
  const onAdd = vi.fn();
  const moves: number[] = [];
  const { rerender } = render(
    <Sites sites={SITES} groups={[]} focusId={null} setFocusId={(id) => moves.push(id!)} onAdd={onAdd} onSignInAgain={vi.fn()} />,
  );
  fireEvent.keyDown(document, { key: "j" });
  expect(moves).toEqual([2]);
  rerender(<Sites sites={SITES} groups={[]} focusId={2} setFocusId={vi.fn()} onAdd={onAdd} onSignInAgain={vi.fn()} />);
  expect(screen.getByRole("complementary", { name: "Beta details" })).toBeInTheDocument();
  fireEvent.keyDown(document, { key: "x" });
  expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent("1 selected");
  fireEvent.keyDown(document, { key: "/" });
  expect(screen.getByRole("searchbox", { name: "Filter sites" })).toHaveFocus();
  fireEvent.change(screen.getByRole("searchbox", { name: "Filter sites" }), { target: { value: "gam" } });
  expect(screen.getAllByRole("row")).toHaveLength(2);
  // Bulk actions act only on what is shown: Beta, filtered out, is not "1 selected".
  expect(screen.queryByRole("region", { name: "Selection" })).toBeNull();
  (document.activeElement as HTMLElement).blur();
  fireEvent.keyDown(document, { key: "a" });
  expect(onAdd).toHaveBeenCalled();
});

test("remove asks first, then reports what happened on the site", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : { signed_out: true, message: "Removed. WP Sites HQ signed out of the site." }));
  render(<Harness />);
  fireEvent.click(screen.getByRole("button", { name: "Remove from WP Sites HQ" }));
  expect(screen.getByRole("alertdialog", { name: "Remove Alpha" })).toHaveTextContent("signs out on the site");
  fireEvent.click(screen.getByRole("button", { name: "Remove Alpha" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_remove", { id: 1 }));
  expect(await screen.findByText(/signed out of the site/)).toBeInTheDocument();
});

test("tags, notes and group go to the core", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : SITES[0]));
  render(<Harness />);
  const tag = screen.getByRole("combobox", { name: "Tags" });
  fireEvent.change(tag, { target: { value: "woo" } });
  fireEvent.keyDown(tag, { key: "Enter" });
  expect(mockInvoke).toHaveBeenCalledWith("site_set_tags", { id: 1, tags: ["woo"] });
  fireEvent.change(screen.getByRole("textbox", { name: "Notes" }), { target: { value: "Ask first" } });
  fireEvent.click(screen.getByRole("button", { name: "Add the note" }));
  expect(mockInvoke).toHaveBeenCalledWith("site_add_note", { id: 1, body: "Ask first" });
  const group = screen.getByRole("combobox", { name: "Group" });
  fireEvent.change(group, { target: { value: "Clients" } });
  fireEvent.keyDown(group, { key: "Enter" });
  expect(mockInvoke).toHaveBeenCalledWith("site_set_group", { id: 1, group: "Clients" });
});

test("a site that needs a sign-in offers it", () => {
  const onSignInAgain = vi.fn();
  render(<Sites sites={SITES} groups={[]} focusId={3} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={onSignInAgain} />);
  fireEvent.click(within(screen.getByRole("complementary")).getByRole("button", { name: "Sign in again" }));
  expect(onSignInAgain).toHaveBeenCalledWith(SITES[2]);
});

test("a connection with no tools says so in the table and offers Sign in again", () => {
  const onSignInAgain = vi.fn();
  const empty = site({ id: 4, name: "Empty", capabilities: { abilities: [], hq_status: false, degraded: true } });
  render(<Sites sites={[empty]} groups={[]} focusId={4} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={onSignInAgain} />);
  expect(screen.getByRole("grid", { name: "Sites" })).toHaveTextContent("No tools yet");
  const insp = screen.getByRole("complementary", { name: "Empty details" });
  expect(insp).toHaveTextContent("Connected, but WP Sites HQ was given no permissions. Sign in again and allow what it may do.");
  expect(insp).not.toHaveTextContent("an older version");
  fireEvent.click(within(insp).getByRole("button", { name: "Sign in again" }));
  expect(onSignInAgain).toHaveBeenCalledWith(empty);
});

test("the table's foot says how many show and which keys work", () => {
  render(<Harness />);
  expect(screen.getByRole("grid", { name: "Sites" })).toHaveAccessibleDescription(/Showing 3 of 3 sites.*move.*select.*filter.*check again.*add a site/);
});

test("Space on a row's checkbox is left to that checkbox; rows say selected only when they are", () => {
  render(<Harness />);
  const beta = screen.getByRole("checkbox", { name: "Select Beta" });
  fireEvent.keyDown(beta, { key: " " });
  expect(screen.queryByRole("region", { name: "Selection" })).not.toBeInTheDocument();
  expect(screen.queryAllByRole("row", { selected: true })).toHaveLength(0);
  fireEvent.click(beta);
  expect(screen.getByRole("row", { selected: true })).toHaveTextContent("Beta");
  fireEvent.keyDown(screen.getByRole("grid", { name: "Sites" }), { key: " " });
  expect(screen.getByRole("region", { name: "Selection" })).toHaveTextContent("2 selected");
});

test("one-click login shows only where the connection can make a login link", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : null));
  const login = site({ id: 4, name: "Delta", capabilities: { operator: true, abilities: ["create-login-link"] } });
  const { rerender } = render(<Sites sites={[...SITES, login]} groups={[]} focusId={4} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  fireEvent.click(screen.getByRole("button", { name: "Log in to the dashboard" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_login", { id: 4 }));
  for (const id of [1, 2, 3]) {
    rerender(<Sites sites={[...SITES, login]} groups={[]} focusId={id} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
    expect(screen.queryByRole("button", { name: "Log in to the dashboard" })).toBeNull();
  }
});

test("deleting a note offers Undo, which writes it again", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : undefined));
  const noted = [{ ...SITES[0], notes: [{ id: 7, body: "Renews in March", added_at: 0 }] }, ...SITES.slice(1)];
  render(
    <Sites sites={noted} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />,
  );
  fireEvent.click(screen.getByRole("button", { name: "Delete note" }));
  expect(await screen.findByText("Deleted the note on Alpha.")).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith("site_delete_note", { id: 1, noteId: 7 });
  fireEvent.click(screen.getByRole("button", { name: "Undo" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_add_note", { id: 1, body: "Renews in March" }));
});

test("keys typed in the kit's own controls are theirs, not the table's", () => {
  const onAdd = vi.fn();
  render(
    <>
      <Select aria-label="Sites to show" value="" onChange={vi.fn()}>
        <option value="">All sites</option>
        <option value="Acme">Acme</option>
      </Select>
      <Sites sites={SITES} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={onAdd} onSignInAgain={vi.fn()} />
    </>,
  );
  fireEvent.keyDown(screen.getByRole("combobox", { name: "Sites to show" }), { key: "a" });
  expect(onAdd).not.toHaveBeenCalled();
});

test("Enter in an empty group box leaves the selection's groups alone; a name moves them and says so", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : null));
  render(<Harness />);
  fireEvent.keyDown(document, { key: "x" });
  const box = screen.getByRole("combobox", { name: "Group for the selected sites" });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(mockInvoke).not.toHaveBeenCalledWith("site_set_group", expect.anything());
  fireEvent.change(box, { target: { value: "Shops" } });
  fireEvent.keyDown(box, { key: "Enter" });
  expect(await screen.findByText("Put 1 site in Shops.")).toBeInTheDocument();
});

test("the inspector names the plugin running the connector and the spare copies", () => {
  const sites = [
    site({
      id: 7,
      name: "Both",
      capabilities: {
        operator: true,
        abilities: ["get-hq-status"],
        plugin: { name: "Classic Monks", version: "1.9.0" },
        connector: { version: "1.1.0", hosts: [{ name: "Classic Monks", version: "1.9.0" }, { name: "WP Sites HQ", version: "0.2.0" }] },
      },
      cm_version: "1.9.0",
    }),
    site({ id: 8, name: "Old", cm_version: "2.5.0", capabilities: { operator: true, abilities: ["get-hq-status"], plugin: { version: "2.5.0" } } }),
  ];
  const { rerender } = render(<Sites sites={sites} groups={[]} focusId={7} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  let insp = screen.getByRole("complementary", { name: "Both details" });
  expect(insp).toHaveTextContent("PluginClassic Monks Free 1.9.0, connector 1.1.0");
  expect(insp).toHaveTextContent("Other pluginWP Sites HQ 0.2.0 (turned off)");
  expect(insp).toHaveTextContent("Classic Monks Free, full access");
  rerender(<Sites sites={sites} groups={[]} focusId={8} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  insp = screen.getByRole("complementary", { name: "Old details" });
  expect(insp).toHaveTextContent("PluginClassic Monks 2.5.0, built-in connector");
  expect(insp).not.toHaveTextContent("Other plugin");
  // Classic Monks 2.5.0 has no get-hq-status, so no version.
  const older = site({ id: 9, name: "Older", cm_version: null, capabilities: { operator: null, abilities: ["get-posts"], degraded: true } });
  rerender(<Sites sites={[older]} groups={[]} focusId={9} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  expect(screen.getByRole("complementary", { name: "Older details" })).toHaveTextContent("PluginClassic Monks, built-in connector");
});

test("Basic mode: Download the WP Sites HQ plugin saves the checked zip, opens the upload page, then connects", async () => {
  mockInvoke.mockImplementation(async (c) =>
    c === "plugin_download"
      ? { version: "1.2.0", path: "/home/me/Downloads/wp-sites-hq-1.2.0.zip" }
      : c === "site_connect_plugin"
        ? site({ id: 2, name: "Beta" })
        : c === "link_open"
          ? null
          : [],
  );
  render(<Sites sites={SITES} groups={[]} focusId={2} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  const insp = screen.getByRole("complementary", { name: "Beta details" });
  expect(insp).toHaveTextContent("Any of these plugins on the site works: the WP Sites HQ plugin, Classic Monks or Classic Monks Pro.");
  fireEvent.click(within(insp).getByRole("button", { name: "Download the WP Sites HQ plugin" }));
  await waitFor(() => expect(insp).toHaveTextContent("Saved as wp-sites-hq-1.2.0.zip (version 1.2.0, checked)"));
  expect(mockInvoke).toHaveBeenCalledWith("plugin_download", { id: 2 });
  expect(mockInvoke).toHaveBeenCalledWith("link_open", { url: "https://mc-a.local/wp-admin/plugin-install.php?tab=upload", site: 2 });
  fireEvent.click(within(insp).getByRole("button", { name: "Connect through the plugin" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_connect_plugin", { id: 2 }));
});

test("Basic mode with the plugin already on the site: connect through it, nothing to download", async () => {
  const plugins = [{ id: "classic-monks/classic-monks.php", name: "Classic Monks", version: "2.7.2", active: true, auto_update: null, update: null }];
  mockInvoke.mockImplementation(async (c) =>
    c === "inventory_list"
      ? [{ site_id: 2, fetched_at: 0, inventory: { wordpress: "7.1", wordpress_update: null, plugins, themes: [], translations: 0, updates_known: false, needs_credentials: false } }]
      : c === "site_connect_plugin"
        ? new Promise(() => {})
        : [],
  );
  render(<Sites sites={SITES} groups={[]} focusId={2} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  const insp = screen.getByRole("complementary", { name: "Beta details" });
  await waitFor(() => expect(insp).toHaveTextContent("This site has the Classic Monks plugin, but it was added in Basic mode."));
  expect(within(insp).queryByRole("button", { name: "Download the WP Sites HQ plugin" })).toBeNull();
  fireEvent.click(within(insp).getByRole("button", { name: "Connect through the plugin" }));
  expect(await within(insp).findByText("Waiting for you in the browser")).toBeInTheDocument();
  expect(mockInvoke).toHaveBeenCalledWith("site_connect_plugin", { id: 2 });
});

test("the plugin shows under the name the site gives, also mid-move with two on the site", () => {
  const old = site({ cm_version: "0.1.3", capabilities: { plugin: { name: "Old Connector", version: "0.1.3" }, connector: { version: "1.1.0" } } });
  expect(pluginName(old)).toBe("Old Connector");
  const moving = site({
    cm_version: "0.2.0",
    capabilities: {
      plugin: { name: "WP Sites HQ", version: "0.2.0" },
      connector: { version: "1.2.0", hosts: [{ name: "WP Sites HQ", version: "0.2.0" }, { name: "Old Connector", version: "0.1.4" }] },
    },
  });
  expect(connectorInfo(moving)).toEqual({ running: "WP Sites HQ 0.2.0, connector 1.2.0", spare: ["Old Connector 0.1.4"] });
});

test("the Connection filter is a list, and Needs attention can be the opening tab", () => {
  render(<Sites sites={SITES} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} show="attention" />);
  expect(screen.getByRole("button", { name: /^Needs attention/ })).toHaveAttribute("aria-pressed", "true");
  expect(screen.getAllByRole("row")).toHaveLength(2);
  fireEvent.click(screen.getByRole("button", { name: /^All/ }));
  fireEvent.click(screen.getByRole("combobox", { name: "Connection" }));
  fireEvent.click(screen.getByRole("option", { name: "Basic mode" }));
  expect(screen.getAllByRole("row")).toHaveLength(2);
  expect(screen.getByRole("grid", { name: "Sites" })).toHaveTextContent("Beta");
});

test("Needs attention lists every site the attention chip counts, an older Classic Monks too", () => {
  const older = site({ id: 4, name: "Older", capabilities: { degraded: true } });
  render(<Sites sites={[...SITES, older]} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} show="attention" />);
  expect(screen.getByRole("button", { name: /^Needs attention/ })).toHaveTextContent("2");
  expect(screen.getByRole("grid", { name: "Sites" })).toHaveTextContent("Older");
});

test("Select all shown is not ticked over an empty list", () => {
  render(<Sites sites={SITES} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  fireEvent.click(screen.getByRole("checkbox", { name: "Select all shown" }));
  fireEvent.change(screen.getByRole("searchbox", { name: "Filter sites" }), { target: { value: "zzz" } });
  expect(screen.queryByRole("checkbox", { name: "Select all shown" })?.getAttribute("aria-checked") ?? "false").toBe("false");
  expect(screen.queryByRole("region", { name: "Selection" })).toBeNull();
});

test("with no sites there is one Add a site button and nothing to filter", () => {
  render(<Sites sites={[]} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  expect(screen.getAllByRole("button", { name: /^Add a site/ })).toHaveLength(1);
  expect(screen.queryByRole("textbox", { name: "Filter sites" })).toBeNull();
  expect(screen.queryByRole("complementary")).toBeNull();
});

test("the folder password is added, changed and removed per site", async () => {
  mockInvoke.mockImplementation(async (c) => (c === "inventory_list" ? [] : c === "site_check" ? null : SITES[0]));
  const { rerender } = render(<Harness />);
  let panel = screen.getByRole("complementary", { name: "Alpha details" });
  expect(panel).toHaveTextContent("Folder passwordNone. Only needed when the hosting asks");
  fireEvent.click(within(panel).getByRole("button", { name: "Add a folder password" }));
  const save = within(panel).getByRole("button", { name: "Save the folder password" });
  expect(save).toBeDisabled();
  fireEvent.change(within(panel).getByRole("textbox", { name: "Folder username" }), { target: { value: " staging " } });
  fireEvent.change(within(panel).getByLabelText("Folder password"), { target: { value: "let me in" } });
  fireEvent.click(save);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_set_folder", { id: 1, folder: { username: "staging", password: "let me in" } }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_check", { id: 1 }));
  expect(await screen.findByText("Saved the folder password for Alpha.")).toBeInTheDocument();

  const withFolder = [site({ id: 1, name: "Alpha", folder_user: "staging" }), ...SITES.slice(1)];
  rerender(<Sites sites={withFolder} groups={[]} focusId={null} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  panel = screen.getByRole("complementary", { name: "Alpha details" });
  expect(panel).toHaveTextContent("Set, for the username staging.");
  fireEvent.click(within(panel).getByRole("button", { name: "Change" }));
  expect(within(panel).getByRole("textbox", { name: "Folder username" })).toHaveValue("staging");
  fireEvent.click(within(panel).getByRole("button", { name: "Cancel" }));
  fireEvent.click(within(panel).getByRole("button", { name: "Remove" }));
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("site_set_folder", { id: 1, folder: null }));
});

test("pages to check: each is loaded by the core, and one that isn't added says why", async () => {
  const one = site({ id: 1, name: "Alpha", check_pages: ["/shop/"] });
  const woo = [{ site_id: 1, fetched_at: 0, inventory: { plugins: [{ id: "woocommerce/woocommerce.php", name: "WooCommerce", version: "10", active: true, auto_update: false, update: null }], themes: [], translations: 0, wordpress: null, wordpress_update: null, updates_known: true, needs_credentials: false } }];
  const saved: string[][] = [];
  mockInvoke.mockImplementation(async (c, args) => {
    if (c === "inventory_list") return woo;
    if (c !== "site_set_check_pages") return [];
    const { pages } = args as unknown as { pages: string[] };
    saved.push(pages);
    const bad = pages.filter((p) => p.startsWith("/checkout"));
    return { site: { ...one, check_pages: pages.filter((p) => !bad.includes(p)) }, not_added: bad.map((path) => ({ path, why: `${path} answered 404. It wasn't added.` })) };
  });
  render(<Sites sites={[one]} groups={[]} focusId={1} setFocusId={vi.fn()} onAdd={vi.fn()} onSignInAgain={vi.fn()} />);
  const box = screen.getByRole("combobox", { name: "Pages to check after an update" });
  fireEvent.change(box, { target: { value: "/menu/" } });
  fireEvent.keyDown(box, { key: "Enter" });
  // A second edit before the first is saved builds on it.
  fireEvent.click(screen.getByRole("button", { name: "Remove page /shop/" }));
  await waitFor(() => expect(saved).toEqual([["/shop/", "/menu/"], ["/menu/"]]));
  await waitFor(() => expect(screen.getByRole("button", { name: "Add shop, cart and checkout" })).toBeEnabled());
  fireEvent.click(screen.getByRole("button", { name: "Add shop, cart and checkout" }));
  expect(await screen.findByText("/checkout/ answered 404. It wasn't added.")).toHaveClass("err");
});

test("Basic mode has nothing to check, and the older plugin filter shows only those sites", () => {
  const conn = (version: string) => ({ abilities: ["get-hq-status"], connector: { version } });
  const list = [SITES[1], site({ id: 5, name: "Old", capabilities: conn("1.0.7") }), site({ id: 6, name: "New", capabilities: conn("1.10.0") })];
  const props = { groups: [], setFocusId: vi.fn(), onAdd: vi.fn(), onSignInAgain: vi.fn() };
  const { unmount } = render(<Sites sites={list} focusId={2} {...props} />);
  expect(screen.getByText("Updates need the WP Sites HQ plugin, so there is nothing to check here.")).toBeInTheDocument();
  expect(screen.queryByRole("combobox", { name: "Pages to check after an update" })).toBeNull();
  unmount();
  render(<Sites sites={list} focusId={null} show="old" {...props} />);
  expect(screen.getByRole("combobox", { name: "Pages to check after an update" })).toHaveAttribute("placeholder", "/shop/");
  expect(screen.getAllByRole("row")).toHaveLength(2);
  expect(screen.getByRole("complementary", { name: "Old details" })).toBeInTheDocument();
});
