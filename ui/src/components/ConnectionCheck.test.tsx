// SPDX-License-Identifier: GPL-3.0-or-later
import { act, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ConnectionCheck } from "./ConnectionCheck";
import { Toaster } from "./feedback";
import { AddSite } from "../screens/AddSite";
import type { Check, CheckAct, CheckFix, CheckStep } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
let tell: (c: Check) => void = () => {};
const calls = (cmd: string) => mockInvoke.mock.calls.filter(([c]) => c === cmd).map(([, a]) => a);
const written = vi.fn((_: string) => Promise.resolve());
beforeEach(() => {
  Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: written } });
  vi.mocked(listen).mockImplementation(async (_, f) => {
    tell = (c) => act(() => (f as (e: unknown) => void)({ payload: c }));
    return () => {};
  });
  mockInvoke.mockImplementation(async (cmd) => (cmd === "check_start" ? 7 : cmd === "check_report" ? "the report" : null));
});
afterEach(() => {
  mockInvoke.mockReset();
  written.mockClear();
});

const fix = (over: Partial<CheckFix> = {}): CheckFix => ({ title: "Do this", why: "Because.", steps: [], message: null, acts: [], ...over });
const step = (id: string, title: string, over: Partial<CheckStep> = {}): CheckStep => ({ id, group: "site", title, level: "ok", detail: "Fine.", fix: null, ...over });
const check = (over: Partial<Check> = {}): Check => ({
  id: 7,
  state: "done",
  said: "Everything a connection needs works.",
  now: null,
  host: "example.com",
  site_id: null,
  steps: [step("data", "Data folder", { group: "computer" }), step("name", "Name"), step("plugin", "Plugin")],
  found: { home_status: 200, home_ms: 800, wordpress: true, version: "7.1.3", plugin: null, plugin_version: null, connector_version: null, folder: "none", firewall: false, way: null },
  ...over,
});
const problem = (acts: CheckAct[], more: Partial<Check> = {}) =>
  check({
    said: "Stopped at: Plugin. No WP Sites HQ plugin found.",
    steps: [step("name", "Name"), step("plugin", "Plugin", { level: "problem", detail: "No WP Sites HQ plugin found.", fix: fix({ title: "Put the free plugin on the site", acts }) }), step("page", "Sign-in page", { level: "skipped", detail: "Not checked." })],
    ...more,
  });

async function open(props: Partial<Parameters<typeof ConnectionCheck>[0]> = {}) {
  const onUse = vi.fn();
  const onClose = vi.fn();
  const { unmount } = render(
    <>
      <ConnectionCheck start={{ url: "example.com" }} onUse={onUse} onClose={onClose} {...props} />
      <Toaster />
    </>,
  );
  await waitFor(() => expect(calls("check_start")).toHaveLength(props.start === null ? 0 : 1));
  return { onUse, onClose, unmount };
}

test("while it runs every line has its place, and Stop stops it", async () => {
  await open();
  const waiting = (s: CheckStep) => ({ ...s, level: null, detail: "" });
  tell(check({ state: "running", said: "Checking… step 2 of 3", now: 1, steps: check().steps.map((s, i) => (i ? waiting(s) : s)) }));
  expect(document.querySelector(".ck-said")).toHaveTextContent("Checking… step 2 of 3");
  const site = screen.getByRole("region", { name: "example.com" });
  expect(within(site).getAllByRole("listitem").map((l) => l.textContent)).toEqual(["Checking…Name", "WaitingPlugin"]);
  expect(screen.queryByRole("button", { name: "Copy the report" })).toBeNull();
  fireEvent.click(await screen.findByRole("button", { name: "Stop" }));
  expect(calls("check_stop")).toEqual([{ id: 7 }]);
  tell(check({ state: "stopped", said: "Stopped by you.", steps: check().steps.map((s, i) => (i ? { ...s, level: "skipped", detail: "Not checked." } : s)) }));
  expect(document.querySelector(".ck-said")).toHaveTextContent("Stopped by you.");
  expect(within(site).getAllByRole("listitem")[0]).toHaveTextContent(/^Not checkedName$/);
  fireEvent.click(screen.getByRole("button", { name: "Check again" }));
  await waitFor(() => expect(calls("check_start")).toHaveLength(2));
});

test("a step that comes before the check's number is not lost, and another check's is not shown", async () => {
  let give: (id: number) => void = () => {};
  mockInvoke.mockImplementation((cmd) => (cmd === "check_start" ? new Promise((ok) => (give = ok as never)) : Promise.resolve(null)) as never);
  await open();
  tell(check());
  tell(check({ id: 6, said: "An older check." }));
  expect(screen.queryByText("An older check.")).toBeNull();
  await act(async () => give(7));
  expect(document.querySelector(".ck-said")).toHaveTextContent("Everything a connection needs works.");
  expect(screen.queryByText("An older check.")).toBeNull();
});

test("the first problem opens by itself and has focus; its button gives the fix back", async () => {
  const { onUse, onClose } = await open();
  tell(problem([{ do: "basic", label: "Use Basic mode instead", value: null }]));
  const head = screen.getByRole("button", { name: /^Problem\s*Plugin/ });
  await waitFor(() => expect(head).toHaveFocus());
  expect(head).toHaveAttribute("aria-expanded", "true");
  const todo = screen.getByRole("group", { name: "What to do: Plugin" });
  expect(todo).toHaveTextContent("Put the free plugin on the site. Because.");
  fireEvent.click(within(todo).getByRole("button", { name: "Use Basic mode instead" }));
  expect(onClose).toHaveBeenCalled();
  expect(onUse).toHaveBeenCalledWith({ mode: "basic" }, { url: "example.com" });
});

test("a message for the host is copied as it is", async () => {
  await open();
  tell(problem([], { steps: [step("rest", "REST API", { level: "problem", detail: "Blocked (403).", fix: fix({ message: "Please allow it." }) })] }));
  fireEvent.click(screen.getByRole("button", { name: "Copy the message" }));
  expect(written).toHaveBeenCalledWith("Please allow it.");
  expect((await screen.findAllByText("Message copied. Send it to your host.")).length).toBeGreaterThan(0);
});

test("notes stay closed until asked, and a connected site's buttons go to that site", async () => {
  const again = vi.fn();
  window.addEventListener("wpshq:sign-in-again", again);
  await open({ start: { siteId: 3 } });
  tell(check({ site_id: 3, said: "It works, with 1 note.", steps: [step("header", "Sign-in header", { level: "note", detail: "Removed.", fix: fix() })] }));
  expect(document.querySelector(".ck-said")).toHaveTextContent("It works, with 1 note.");
  const line = screen.getByRole("button", { name: /^Note\s*Sign-in header/ });
  expect(line).toHaveAttribute("aria-expanded", "false");
  fireEvent.click(line);
  expect(screen.getByText("Because.", { exact: false })).toBeInTheDocument();
  tell(problem([{ do: "sign_in", label: "Sign in again", value: null }], { site_id: 3 }));
  fireEvent.click(line);
  fireEvent.click(screen.getByRole("button", { name: /^Problem/ }));
  fireEvent.click(screen.getByRole("button", { name: "Sign in again" }));
  expect((again.mock.calls[0][0] as CustomEvent).detail).toBe(3);
  window.removeEventListener("wpshq:sign-in-again", again);
});

test("offline: the site has one line that says why", async () => {
  await open();
  const off = "Not checked: this computer is offline.";
  tell(
    check({
      said: "Stopped at: Internet. This computer is offline.",
      steps: [step("internet", "Internet", { group: "computer", level: "problem", detail: "This computer is offline.", fix: fix() }), step("name", "Name", { level: "skipped", detail: off }), step("plugin", "Plugin", { level: "skipped", detail: off })],
    }),
  );
  const site = screen.getByRole("region", { name: "example.com" });
  expect(site).toHaveTextContent(`example.com${off}`);
  expect(within(site).queryAllByRole("listitem")).toHaveLength(0);
});

test("the report is shown before it is copied", async () => {
  await open();
  tell(check());
  fireEvent.click(screen.getByRole("button", { name: "See what's in it" }));
  expect(await screen.findByRole("region", { name: "Report text" })).toHaveTextContent("the report");
  expect(calls("check_report")).toEqual([{ id: 7 }]);
  fireEvent.click(screen.getByRole("button", { name: "Copy the report" }));
  expect((await screen.findAllByText("Report copied. It has the site's address and no passwords.")).length).toBeGreaterThan(0);
  expect(written).toHaveBeenCalledWith("the report");
});

test("from the palette it asks for an address first", async () => {
  await open({ start: null });
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: " example.com " } });
  fireEvent.click(screen.getByRole("button", { name: "Check" }));
  await waitFor(() => expect(calls("check_start")).toEqual([{ url: "example.com" }]));
});

test("closing it stops a check that still runs", async () => {
  const { unmount } = await open();
  tell(check({ state: "running", now: 0 }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Stop" })).toBeEnabled());
  unmount();
  expect(calls("check_stop")).toEqual([{ id: 7 }]);
});

test("Add a site: what was typed goes to the check, and is still there after it", async () => {
  mockInvoke.mockImplementation(async (cmd) => {
    if (cmd === "site_add_oauth") throw "This site has no WP Sites HQ connection.";
    return cmd === "check_start" ? 7 : null;
  });
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  const address = () => screen.getByRole("textbox", { name: "Site address" });
  fireEvent.change(address(), { target: { value: "https://example.com" } });
  fireEvent.click(screen.getByRole("checkbox", { name: "This site has a folder password" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Folder username" }), { target: { value: "staging" } });
  fireEvent.change(screen.getByLabelText("Folder password"), { target: { value: "let me in" } });
  fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  fireEvent.click(await screen.findByRole("button", { name: "Find out why" }));
  await waitFor(() => expect(calls("check_start")).toEqual([{ url: "https://example.com", folder: { username: "staging", password: "let me in" }, basic: false }]));
  tell(check());
  fireEvent.click(screen.getByRole("button", { name: "Back to adding the site" }));
  expect(screen.queryByRole("dialog", { name: "Connection check" })).toBeNull();
  expect(address()).toHaveValue("https://example.com");
  expect(screen.getByLabelText("Folder password")).toHaveValue("let me in");
  // A fix changes the form.
  fireEvent.click(screen.getByRole("button", { name: "Find out why" }));
  await waitFor(() => expect(calls("check_start")).toHaveLength(2));
  await act(async () => {});
  tell(problem([{ do: "use_address", label: "Use that address", value: "https://www.example.com" }]));
  fireEvent.click(screen.getByRole("button", { name: "Use that address" }));
  expect(address()).toHaveValue("https://www.example.com");
  expect(screen.getByLabelText("Folder password")).toHaveValue("let me in");
  expect(screen.queryByRole("alert")).toBeNull();
});
