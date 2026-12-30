// SPDX-License-Identifier: GPL-3.0-or-later
// The first steps from end to end, against the mock core the screenshots use (e2e/mock-core.ts).
import { act, cleanup, configure, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import type { Onboarding } from "./api";

type Mock = typeof import("../e2e/mock-core");
const core = vi.hoisted(() => ({
  /** A fresh one for each start: vitest keeps the module mocks below through resetModules. */
  mock: null as unknown as Mock,
  calls: [] as [string, Record<string, unknown> | undefined][],
  /** Answers a command in place of the mock core. */
  over: {} as Record<string, (args?: Record<string, unknown>) => unknown>,
  listened: 0,
}));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: (cmd: string, args?: Record<string, unknown>) => {
    core.calls.push([cmd, args]);
    return cmd in core.over ? Promise.resolve().then(() => core.over[cmd](args)) : core.mock.invoke(cmd, args);
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ listen: (...a: Parameters<Mock["listen"]>) => (core.listened++, core.mock.listen(...a)) }));

configure({ asyncUtilTimeout: 4000 });
// Each test walks through several screens, loaded fresh.
vi.setConfig({ testTimeout: 30_000 });

/** Starts the window on a data folder; twice in one test is closing it and opening it again. */
async function start(fixture: string) {
  cleanup();
  vi.resetModules();
  core.calls = [];
  core.over = {};
  window.history.replaceState(null, "", `/?fixture=${fixture}`);
  core.mock = await import("../e2e/mock-core");
  const { default: Root } = await import("./Root");
  return render(<Root />);
}
const press = async (name: string | RegExp) => fireEvent.click(await screen.findByRole("button", { name }));
const heading = (name: string | RegExp) => screen.findByRole("heading", { name });
const said = (cmd: string) => core.calls.filter(([c]) => c === cmd);
const saved = () => said("onboarding_save").map(([, a]) => a!.at as Onboarding);
async function address(url = "cornerbakery.example") {
  await press("Add your first site");
  fireEvent.change(await screen.findByLabelText("Site address"), { target: { value: url } });
  await press("Look at the site");
}

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => {};
});
afterEach(() => {
  cleanup();
  localStorage.clear();
  window.history.replaceState(null, "", "/");
});

test("a site with the plugin: from Welcome to Overview, one saved step after the other, each at its heading", async () => {
  await start("ob-found");
  expect(await heading(/Every WordPress site/)).toBeInTheDocument();
  await address();
  await heading("Connect through the plugin");
  await press("Open the sign-in page");
  expect(await heading("Corner Bakery is read")).toHaveFocus();
  await press("See what we found");
  expect(await heading("Table Booker 2.3.1 has a known vulnerability")).toHaveFocus();
  await press("Continue");
  expect(await heading("Keep watch while you work")).toHaveFocus();
  await press("Continue");
  expect(await heading("Put your name on client reports")).toHaveFocus();
  fireEvent.change(await screen.findByLabelText("Business name"), { target: { value: "  Studio East " } });
  await press("Save and finish");
  expect(await screen.findByRole("region", { name: /Set up the rest/ })).toBeInTheDocument();
  expect(said("app_settings_save").at(-1)![1]).toMatchObject({ settings: { report_name: "Studio East" } });
  const steps = saved().map((a) => a.step);
  expect(steps.filter((s, i) => s !== steps[i - 1])).toEqual(["site", "read", "found", "watch", "brand", "done"]);
  // One way in: the site was added once, and every look was the connection check.
  expect(said("site_add_oauth")).toHaveLength(1);
  expect(said("check_start")).toHaveLength(1);
});

test.each([
  ["ob-noplugin", "Put the free plugin on the site", "Check again"],
  ["ob-off", "Switch the plugin's connection on", "Check again"],
  ["ob-notfound", "There is no site at this address", "Change the address"],
  ["ob-notwp", "This page isn't WordPress", "Change the address"],
  ["ob-oldwp", "Update WordPress on the site first", "Check again"],
  ["ob-cert", "The site's certificate has expired", "Check again"],
  ["ob-down", "The site has an error right now", "Check again"],
  ["ob-firewall", "A firewall is turning the app away", "Check again"],
  ["ob-offline-now", "This computer is offline", "Try now"],
  ["ob-folder", "This site is behind a folder password", "Unlock and look again"],
])("%s stops with the check's words and one way on", async (fixture, title, button) => {
  await start(fixture);
  await address();
  const h = await heading(title);
  await waitFor(() => expect(h).toHaveFocus());
  expect(within(h.closest("section")!).getByRole("button", { name: button })).toBeInTheDocument();
  // Nothing to sign in to yet, so nothing offers it.
  expect(screen.queryByRole("button", { name: "Open the sign-in page" })).toBeNull();
});

test("Basic mode where the plugin is missing: a wrong password says why, a right one goes on", async () => {
  await start("ob-basic");
  await address();
  await heading("Put the free plugin on the site");
  await press("Use Basic mode instead");
  await heading("Connect in Basic mode");
  fireEvent.change(screen.getByLabelText("WordPress username"), { target: { value: "rosa" } });
  fireEvent.change(screen.getByLabelText("Application password"), { target: { value: "wrong" } });
  await press("Connect in Basic mode");
  expect((await screen.findByText(/didn.t accept this username and application password/)).closest("[role=alert]")).not.toBeNull();
  fireEvent.change(screen.getByLabelText("Application password"), { target: { value: "abcd efgh" } });
  await press("Connect in Basic mode");
  await heading("Corner Bakery is read");
  expect(screen.getByText("Basic mode can't see updates")).toBeInTheDocument();
  await press("See what we found");
  expect(await screen.findByText("Updates are not known")).toBeInTheDocument();
  // The password went to the core once per press, and nowhere into what is kept about the steps.
  expect(JSON.stringify(saved())).not.toContain("abcd");
});

test("a folder password: the wrong one is said, the right one goes to the check and the sign-in", async () => {
  await start("ob-folder");
  await address();
  await heading("This site is behind a folder password");
  const fill = (password: string) => {
    fireEvent.change(screen.getByLabelText("Folder username"), { target: { value: "studio" } });
    fireEvent.change(screen.getByLabelText("Folder password"), { target: { value: password } });
  };
  fill("wrong");
  await press("Unlock and look again");
  expect(await screen.findByText(/The hosting didn't accept this username and password/)).toBeInTheDocument();
  fill("right");
  await press("Unlock and look again");
  await heading("Connect through the plugin");
  await press("Open the sign-in page");
  await heading("Corner Bakery is read");
  expect(said("site_add_oauth")[0][1]).toMatchObject({ folder: { username: "studio", password: "right" } });
  expect(JSON.stringify(saved())).not.toContain("right");
});

test("an address that can't be one is said beside the field, and nothing is looked at", async () => {
  await start("ob-addr");
  await address("corner bakery");
  expect(screen.getByLabelText("Site address")).toHaveFocus();
  expect(screen.getByLabelText("Site address")).toBeInvalid();
  await press("Look at the site");
  expect(said("check_start")).toHaveLength(0);
});

test("a sign-in that is cancelled can start again, and one finished after Cancel still counts", async () => {
  await start("ob-browser");
  let finish!: (site: unknown) => void;
  await address();
  await heading("Connect through the plugin");
  core.over.site_add_oauth = () => new Promise((ok) => (finish = ok));
  await press("Open the sign-in page");
  await heading("Finish in your browser");
  expect(document.querySelector(".lost-page")).toHaveAttribute("role", "status");
  await press("Cancel the sign-in");
  expect(await screen.findByText("The sign-in was cancelled. Nothing changed on the site.")).toBeInTheDocument();
  expect(said("site_sign_in_cancel").length + said("sign_in_cancel").length).toBeGreaterThan(0);
  const { site } = await import("./test-fixtures");
  await act(async () => finish(site({ name: "Corner Bakery", url: "https://cornerbakery.example" })));
  expect(await heading(/Corner Bakery/)).toBeInTheDocument();
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ step: "read", site_id: 1 }));
});

test.each([
  ["site", "Add your site"],
  ["read", "Corner Bakery is read"],
  ["found", "Table Booker 2.3.1 has a known vulnerability"],
  ["watch", "Keep watch while you work"],
  ["brand", "Put your name on client reports"],
])("closed at the step %s, the next start carries on there", async (step, title) => {
  await start(`ob-at-${step}`);
  expect(await heading(title)).toBeInTheDocument();
  expect(screen.getByText(/You stopped here last time/)).toBeInTheDocument();
  await press("Start again");
  expect(await heading(/Every WordPress site/)).toBeInTheDocument();
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ step: "welcome", url: "", site_id: null }));
});

test("Back goes one step at a time, and a connected site is not asked for again", async () => {
  await start("ob-at-watch");
  await heading("Keep watch while you work");
  await press("Back");
  await heading(/known vulnerability/);
  await press("Back");
  await heading("Corner Bakery is read");
  await press("Back");
  await heading("Corner Bakery is connected");
  expect(screen.queryByRole("button", { name: "Open the sign-in page" })).toBeNull();
  await press("Back");
  await heading(/Every WordPress site/);
});

test("skipping the site opens an Overview that can still add one", async () => {
  await start("ob-addr");
  await press("Add your first site");
  await press("Skip for now");
  expect(await heading("No sites yet")).toBeInTheDocument();
  const list = screen.getByRole("region", { name: /Set up the rest/ });
  expect(list).toHaveTextContent("0 of 6 done");
  expect(list).toHaveTextContent("Add your first site: not done yet");
  expect(list).toHaveTextContent("Back up a site on a schedule: not done yet");
});

test("a site removed while it is read sends the person back to add one", async () => {
  await start("ob-at-read");
  await heading("Corner Bakery is read");
  await act(async () => void (await core.mock.invoke("site_remove", { id: 1 }).catch(() => {})));
  await heading("Add your site");
  expect(await screen.findByText(/That site was removed/)).toBeInTheDocument();
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ step: "site", site_id: null }));
});

test("steps that can't be saved stop nobody", async () => {
  await start("ob-addr");
  await heading(/Every WordPress site/);
  core.over.onboarding_save = () => {
    throw "The disk is full.";
  };
  await press("Add your first site");
  expect(await heading("Add your site")).toBeInTheDocument();
});

test("someone who updated reads What's new once and never the first steps", async () => {
  await start("news");
  expect(await heading("What's new in version 1")).toBeInTheDocument();
  expect(screen.queryByText(/Every WordPress site/)).toBeNull();
  for (const page of ["Backups", "Updates", "Site tools"]) expect((await screen.findAllByRole("button", { name: new RegExp(`^Open ${page}: `) })).length).toBeGreaterThan(0);
  await press("Go to Overview");
  await heading("Overview");
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ step: "done", news: false }));
});

test("the setup list hides, comes back from Settings, and a first visit's note goes for good", async () => {
  await start("ob-done");
  const list = await screen.findByRole("region", { name: /Set up the rest/ });
  expect(list).toHaveTextContent("1 of 6 done");
  await press("Hide this list");
  expect(screen.queryByRole("region", { name: /Set up the rest/ })).toBeNull();
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ hidden: true }));
  fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: /^Settings/ }));
  fireEvent.click(await screen.findByRole("switch", { name: "Show the setup list on Overview" }));
  await waitFor(() => expect(saved().at(-1)).toMatchObject({ hidden: false }));
  fireEvent.click(within(screen.getByRole("navigation")).getByRole("button", { name: /^Updates/ }));
  expect(await screen.findByRole("note")).toHaveTextContent("Nothing is updated until you have reviewed it.");
  await press("Got it");
  expect(screen.queryByRole("note")).toBeNull();
  await waitFor(() => expect(saved().at(-1)?.seen).toEqual(["Updates"]));
});

test("a list of sites is shown as addresses and names only, and adding it says what is next", async () => {
  await start("ob-at-found");
  await heading(/known vulnerability/);
  await press("Import them from a file");
  const dialog = await screen.findByRole("dialog", { name: "Import a list of sites" });
  const pick = (name: string, text: string) => {
    const f = new File([text], name, { type: "text/csv" });
    // jsdom's File has no text().
    Object.defineProperty(f, "text", { value: async () => text });
    fireEvent.change(document.querySelector('input[type="file"]')!, { target: { files: [f] } });
  };
  expect(dialog).toHaveTextContent("Only addresses, names, tags and clients are read.");
  pick("contacts.csv", "name,phone");
  expect(await screen.findByRole("alert")).toHaveTextContent("There are no site addresses in contacts.csv.");
  pick("sites.csv", "url,password\nhttps://a.example,hunter2");
  const review = await screen.findByRole("dialog", { name: "6 lines in sites.csv" });
  expect(review).toHaveTextContent("Line 6Not an address");
  expect(document.body.innerHTML).not.toContain("hunter2");
  await press("Add 4 sites");
  expect(await screen.findByText(/Added 4 sites\. Sign in to them from Sites\./)).toBeInTheDocument();
});

test("the demo asks the core for nothing, sends nothing, and leaves nothing behind", async () => {
  await start("ob-welcome");
  localStorage.setItem("mc-theme", "dark");
  localStorage.setItem("mine", "1");
  await heading(/Every WordPress site/);
  await press("Look around with demo sites");
  const strip = await screen.findByRole("region", { name: "Demo sites" });
  expect(strip).toHaveTextContent("These sites are made up.");
  await waitFor(() => expect(screen.getAllByText("Harbour Dental").length).toBeGreaterThan(0));

  const before = { calls: core.calls.length, listened: core.listened };
  const sent = vi.fn();
  vi.stubGlobal("fetch", sent);
  vi.stubGlobal("WebSocket", sent);
  vi.stubGlobal("EventSource", sent);
  vi.stubGlobal("open", sent);
  const xhr = vi.spyOn(XMLHttpRequest.prototype, "open").mockImplementation(sent);
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { sendBeacon: sent, clipboard: { writeText: async () => {} } }));
  try {
    const { SECTIONS } = await import("./components/Rail");
    const nav = screen.getByRole("navigation");
    for (const s of SECTIONS) {
      fireEvent.click(within(nav).getByRole("button", { name: new RegExp(`^${s}`) }));
      await act(async () => new Promise((ok) => setTimeout(ok, 20)));
      expect(screen.getByRole("region", { name: "Demo sites" })).toBeInTheDocument();
      // Every button on the page, except the two ways out of the demo.
      for (const b of [...document.querySelectorAll<HTMLButtonElement>("main button, .top button")]) {
        if (!b.isConnected || b.disabled || /Leave the demo|Add your first site|Add a site/.test(b.textContent!)) continue;
        fireEvent.click(b);
        await act(async () => {});
        if (!nav.isConnected || !screen.queryByRole("region", { name: "Demo sites", hidden: true })) throw new Error(`"${b.textContent}" on ${s} left the demo`);
        fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
        await act(async () => {});
      }
      for (const i of document.querySelectorAll("img")) expect(i.src).toMatch(/^data:/);
    }
    await act(async () => new Promise((ok) => setTimeout(ok, 300)));
    expect(sent).not.toHaveBeenCalled();
    expect(core.calls.slice(before.calls)).toEqual([]);
    expect(core.listened).toBe(before.listened);
  } finally {
    xhr.mockRestore();
    vi.unstubAllGlobals();
  }
  // Out again: the first steps, no demo site on screen, and only the window's own settings kept.
  fireEvent.click(screen.getByRole("button", { name: "Leave the demo", hidden: true }));
  await heading(/Every WordPress site/);
  expect(screen.queryByRole("region", { name: "Demo sites" })).toBeNull();
  expect({ ...localStorage }).toEqual({ "mc-theme": "dark", mine: "1" });
}, 60_000);
