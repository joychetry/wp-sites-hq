// SPDX-License-Identifier: GPL-3.0-or-later
import { act, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { AddSite, addressProblem } from "./AddSite";
import { Ai } from "./Ai";
import { Settings } from "./Settings";
import { Blocked } from "../components/blocked";
import { NO_RULES } from "../demo";
import { site } from "../test-fixtures";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => mockInvoke.mockReset());

test("Basic mode sends the address, user and application password", async () => {
  const onDone = vi.fn();
  mockInvoke.mockResolvedValue(site({ id: 9 }));
  render(<AddSite onClose={vi.fn()} onDone={onDone} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "mc-c.local" } });
  fireEvent.click(screen.getByRole("radio", { name: /^Basic mode/ }));
  fireEvent.click(screen.getByRole("button", { name: /^Next/ }));
  expect(screen.getByRole("list", { name: "Steps" })).toHaveTextContent(/Address, done.*Sign in/);
  fireEvent.change(screen.getByRole("textbox", { name: "WordPress user name" }), { target: { value: "admin" } });
  fireEvent.change(screen.getByLabelText(/^Application password/), { target: { value: "abcd efgh" } });
  fireEvent.click(screen.getByRole("button", { name: /Add the site/ }));
  await waitFor(() => expect(onDone).toHaveBeenCalled());
  expect(mockInvoke).toHaveBeenCalledWith("site_add_basic", { url: "mc-c.local", username: "admin", password: "abcd efgh" });
});

test("Classic Monks waits for the browser and can be cancelled", async () => {
  let reject: (e: string) => void = () => {};
  mockInvoke.mockImplementation((cmd: string) =>
    cmd === "site_add_oauth" ? new Promise((_, r) => (reject = r)) : Promise.resolve(null),
  );
  const onClose = vi.fn();
  render(<AddSite onClose={onClose} onDone={vi.fn()} />);
  expect(screen.getByRole("dialog", { name: "Add a site" })).toHaveTextContent("This is my WP Sites HQ app");
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "https://mc-a.local" } });
  fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  expect(await screen.findByText("Waiting for you in the browser")).toHaveAttribute("role", "status");
  // Nothing to press twice while the browser is open.
  expect(screen.queryByRole("button", { name: /Open the sign-in page/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Cancel the sign-in" }));
  expect(mockInvoke).toHaveBeenCalledWith("sign_in_cancel");
  expect(onClose).toHaveBeenCalled();
  reject("Sign-in cancelled.");
});

test("a refusal is shown in plain words", async () => {
  mockInvoke.mockRejectedValue("This site runs WordPress 7.0.7. Update WordPress to 7.1 or newer first.");
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "mc-b.local" } });
  fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  expect(await screen.findByRole("alert")).toHaveTextContent("Update WordPress to 7.1 or newer first.");
});

test("the plugin path is three numbered steps", () => {
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  const steps = within(screen.getByRole("dialog", { name: "Add a site" })).getAllByRole("listitem").filter((li) => li.closest(".callout"));
  expect(steps.map((li) => li.textContent)).toEqual([
    "Your browser opens the site. Sign in as an administrator.",
    "Choose what WP Sites HQ may do, and check This is my WP Sites HQ app.",
    "Press Connect. The site appears here on its own.",
  ]);
});

test("the address is checked when you leave the box or press the button, in words, and blocks adding", () => {
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  const box = screen.getByRole("textbox", { name: "Site address" });
  fireEvent.change(box, { target: { value: "my site" } });
  expect(screen.queryByText(/has no spaces/)).toBeNull();
  fireEvent.blur(box);
  expect(box).toHaveAttribute("aria-invalid", "true");
  expect(box).toHaveAccessibleDescription("An address has no spaces. Write it like https://example.com.");
  // The button stays pressable, so pressing it says what is wrong instead of doing nothing.
  fireEvent.change(box, { target: { value: "not a site" } });
  fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  expect(screen.getByText(/has no spaces/)).toBeInTheDocument();
  expect(mockInvoke).not.toHaveBeenCalledWith("site_add_oauth", expect.anything());
  fireEvent.change(box, { target: { value: "example.com" } });
  expect(box).not.toHaveAttribute("aria-invalid");
  expect(screen.getByRole("button", { name: /Open the sign-in page/ })).toBeEnabled();
  expect(addressProblem("ftp://example.com")).toBe("Use an address that starts with https://.");
  expect(addressProblem("intranet")).toBe("Write the whole address, like https://example.com.");
  expect(addressProblem("http://localhost:8881")).toBeNull();
});

test("signing in again names the state, opens the browser at once and can be cancelled", async () => {
  mockInvoke.mockImplementation((cmd: string) => (cmd === "site_sign_in_again" ? new Promise(() => {}) : Promise.resolve(null)));
  const onClose = vi.fn();
  render(<AddSite again={site({ id: 3, name: "MC C", url: "https://mc-c.test", sign_in_again: true })} onClose={onClose} onDone={vi.fn()} />);
  const dialog = screen.getByRole("dialog", { name: "MC C: sign-in expired" });
  expect(dialog).toHaveTextContent("mc-c.test · Classic Monks");
  expect(dialog).toHaveTextContent("Until you sign in, MC C is left out of updates");
  expect(mockInvoke).toHaveBeenCalledWith("site_sign_in_again", expect.objectContaining({ id: 3 }));
  expect(await screen.findByText("Waiting for you in the browser")).toHaveAttribute("role", "status");
  fireEvent.click(screen.getByRole("button", { name: "Cancel the sign-in" }));
  expect(onClose).toHaveBeenCalled();
});

test("a folder password goes with the plugin sign-in, and the browser asks for it too", async () => {
  mockInvoke.mockResolvedValue(site({ id: 9 }));
  const onDone = vi.fn();
  render(<AddSite onClose={vi.fn()} onDone={onDone} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "staging.example.com" } });
  expect(screen.queryByText("Your browser will ask for the folder password too.")).toBeNull();
  fireEvent.click(screen.getByRole("checkbox", { name: "This site has a folder password" }));
  expect(screen.getByText("Your browser will ask for the folder password too.")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: /Open the sign-in page/ })).toBeDisabled();
  fireEvent.change(screen.getByRole("textbox", { name: "Folder username" }), { target: { value: "staging" } });
  fireEvent.change(screen.getByLabelText("Folder password"), { target: { value: "let me in" } });
  fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  await waitFor(() => expect(onDone).toHaveBeenCalled());
  expect(mockInvoke).toHaveBeenCalledWith("site_add_oauth", { url: "staging.example.com", folder: { username: "staging", password: "let me in" } });
});

test("Basic mode takes the folder password on the address step", async () => {
  mockInvoke.mockResolvedValue(site({ id: 9 }));
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "staging.example.com" } });
  fireEvent.click(screen.getByRole("radio", { name: /^Basic mode/ }));
  fireEvent.click(screen.getByRole("checkbox", { name: "This site has a folder password" }));
  fireEvent.change(screen.getByRole("textbox", { name: "Folder username" }), { target: { value: "staging" } });
  fireEvent.change(screen.getByLabelText("Folder password"), { target: { value: "let me in" } });
  fireEvent.click(screen.getByRole("button", { name: /^Next/ }));
  fireEvent.change(screen.getByRole("textbox", { name: "WordPress user name" }), { target: { value: "admin" } });
  fireEvent.change(screen.getByLabelText(/^Application password/), { target: { value: "abcd efgh" } });
  fireEvent.click(screen.getByRole("button", { name: /Add the site/ }));
  await waitFor(() =>
    expect(mockInvoke).toHaveBeenCalledWith("site_add_basic", {
      url: "staging.example.com",
      username: "admin",
      password: "abcd efgh",
      folder: { username: "staging", password: "let me in" },
    }),
  );
});

test("a site behind a folder password says so and shows the boxes", async () => {
  const said = "This site is behind a folder password set on the hosting. Enter that username and password under Folder password, then try again.";
  mockInvoke.mockRejectedValue(said);
  render(<AddSite onClose={vi.fn()} onDone={vi.fn()} />);
  fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "staging.example.com" } });
  fireEvent.click(screen.getByRole("radio", { name: /^Basic mode/ }));
  fireEvent.click(screen.getByRole("button", { name: /^Next/ }));
  fireEvent.change(screen.getByRole("textbox", { name: "WordPress user name" }), { target: { value: "admin" } });
  fireEvent.change(screen.getByLabelText(/^Application password/), { target: { value: "abcd efgh" } });
  fireEvent.click(screen.getByRole("button", { name: /Add the site/ }));
  expect(await screen.findByRole("alert")).toHaveTextContent(said);
  // Back on the address step, with the boxes open.
  expect(screen.getByRole("checkbox", { name: "This site has a folder password" })).toBeChecked();
  expect(screen.getByRole("textbox", { name: "Folder username" })).toHaveFocus();
});

test("signing in again to a site with a folder password warns the browser asks for it", () => {
  mockInvoke.mockReturnValue(new Promise(() => {}));
  render(<AddSite again={site({ id: 2, folder_user: "staging" })} onClose={vi.fn()} onDone={vi.fn()} />);
  expect(screen.getByText("Your browser will ask for the folder password too.")).toBeInTheDocument();
});

const LOST = "Did your site show another page after you signed in? Open the page again.";
test.each([
  ["adding a site", "site_add_oauth", () => <AddSite onClose={vi.fn()} onDone={vi.fn()} />, () => {
    fireEvent.change(screen.getByRole("textbox", { name: "Site address" }), { target: { value: "mc-a.local" } });
    fireEvent.click(screen.getByRole("button", { name: /Open the sign-in page/ }));
  }],
  ["signing in again", "site_sign_in_again", () => <AddSite again={site({ id: 3, sign_in_again: true })} onClose={vi.fn()} onDone={vi.fn()} />, () => {}],
  ["connecting through the plugin", "site_connect_plugin", () => <Blocked site={site({ id: 3, mode: "basic" })} reason="Connect through the plugin first." />, () => fireEvent.click(screen.getByRole("button", { name: "Connect through the plugin" }))],
  ["access for agents", "agent_access_on", () => <Ai sites={[site({ id: 3, name: "Alpha" })]} plans={[]} onWatch={vi.fn()} />, () => {
    fireEvent.click(screen.getByRole("tab", { name: "Agent access" }));
    fireEvent.click(screen.getByRole("switch", { name: "Access for Alpha" }));
  }],
] as const)("%s: a page that got lost after the login is said once, and opened again", async (_, cmd, what, open) => {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
  try {
    const refuse: ((e: string) => void)[] = [];
    const opened = () => mockInvoke.mock.calls.filter((c) => c[0] === cmd).length;
    mockInvoke.mockImplementation((c: string) => (c === cmd ? new Promise((_, no) => refuse.push(no)) : c === "sign_in_cancel" ? (refuse.at(-1)!("The sign-in was cancelled."), Promise.resolve(null)) : Promise.resolve(c.endsWith("_list") ? [] : null)));
    render(what());
    open();
    await act(async () => {});
    expect(opened()).toBe(1);
    // The place is there from the start, so a screen reader hears what comes into it.
    const place = document.querySelector(".lost-page")!;
    expect(place).toHaveAttribute("role", "status");
    act(() => void vi.advanceTimersByTime(29_000));
    expect(place).toBeEmptyDOMElement();
    act(() => void vi.advanceTimersByTime(2_000));
    expect(place).toHaveTextContent(LOST);
    await act(async () => fireEvent.click(screen.getByRole("button", { name: "Open the page again" })));
    expect(opened()).toBe(2);
    // What the first one ended with is not said.
    expect(screen.queryByText("The sign-in was cancelled.")).toBeNull();
    expect(screen.getByRole("button", { name: "Open the page again" })).toBeInTheDocument();
  } finally {
    vi.useRealTimers();
  }
});

const GOOGLE = { report_name: "", report_footer: "", report_accent: "", white_label: false, search_console: true, agentedseo: false, auto_update: false, notices: {}, ...NO_RULES };
describe.each([
  ["access for agents", "agent_access_on", () => <Ai sites={[site({ id: 3, name: "Alpha" })]} plans={[]} onWatch={vi.fn()} tab="access" />, () => fireEvent.click(screen.getByRole("switch", { name: "Access for Alpha" })), /^Waiting for the browser/, "Cancel", /AI agents can change Alpha now/],
  ["connecting through the plugin", "site_connect_plugin", () => <Blocked site={site({ id: 3, name: "Alpha", mode: "basic" })} reason="Connect through the plugin first." />, () => fireEvent.click(screen.getByRole("button", { name: "Connect through the plugin" })), "Waiting for you in the browser", "Cancel the sign-in", /Alpha is connected through its plugin/],
  ["the Google account", "gsc_connect", () => <Settings theme="system" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={() => {}} onCheck={() => {}} />, async () => fireEvent.click(await screen.findByRole("button", { name: /^Connect your Google account/ })), "Finish signing in to Google in your browser.", null, "Connected to Search Console."],
] as const)("%s, when its page is left while the browser waits", (_, cmd, what, open, waits, cancel, told) => {
  /** The page, left with the sign-in under way, and how that ends. */
  const left = async () => {
    const ends: { ok: () => void; no: (e: string) => void }[] = [];
    let google = { on: true, client: true, connected: false };
    mockInvoke.mockImplementation((c: string) => {
      if (c === cmd)
        return new Promise((ok, no) => ends.push({ ok: () => ((google = { ...google, connected: true }), ok(cmd === "gsc_connect" ? google : site({ id: 3, name: "Alpha" }))), no }));
      if (c === "sign_in_cancel") ends.at(-1)!.no("The sign-in was cancelled.");
      return Promise.resolve(c === "app_settings_get" ? GOOGLE : c === "gsc_status" ? google : c === "rules_list" ? { rules: [], opens: {} } : c.endsWith("_list") && c !== "backups_list" ? [] : null);
    });
    const page = render(what());
    await open();
    expect(await screen.findByText(waits)).toBeInTheDocument();
    page.unmount();
    expect(screen.queryAllByText(told)).toEqual([]);
    expect(screen.queryByText(waits)).toBeNull();
    return ends;
  };

  test("it still waits on coming back, with its buttons, and then it is over", async () => {
    const ends = await left();
    render(what());
    expect(await screen.findByText(waits)).toBeInTheDocument();
    // Nothing is opened twice by coming back.
    expect(ends).toHaveLength(1);
    if (cancel) {
      expect(screen.getByRole("button", { name: "Open the page again" })).toBeEnabled();
      await act(async () => fireEvent.click(screen.getByRole("button", { name: cancel })));
      expect(await screen.findByText("The sign-in was cancelled.")).toBeInTheDocument();
    } else {
      await act(async () => ends[0].ok());
      expect(await screen.findByText("Your Google account is connected, read only.")).toBeInTheDocument();
    }
    expect(screen.queryByText(waits)).toBeNull();
  });

  test("one that ends meanwhile is told as always", async () => {
    const ends = await left();
    await act(async () => ends[0].ok());
    expect(await screen.findByText(told)).toBeInTheDocument();
    render(what());
    await act(async () => {});
    expect(screen.queryByText(waits)).toBeNull();
  });

  test("one that fails meanwhile is told as always", async () => {
    const ends = await left();
    await act(async () => ends[0].no(`${cmd} said no.`));
    expect(await screen.findByText(`${cmd} said no.`)).toBeInTheDocument();
  });
});

test("a dialog that is taken away while the browser waits cancels the sign-in, and one that is done doesn't", async () => {
  let done: (s: unknown) => void = () => {};
  mockInvoke.mockImplementation((c: string) => (c === "site_sign_in_again" ? new Promise((ok) => (done = ok)) : Promise.resolve(null)));
  const cancelled = () => mockInvoke.mock.calls.filter(([c]) => c === "sign_in_cancel").length;
  const again = () => render(<AddSite again={site({ id: 3, sign_in_again: true })} onClose={vi.fn()} onDone={vi.fn()} />);
  const first = again();
  await act(async () => {});
  first.unmount();
  expect(cancelled()).toBe(1);
  const second = again();
  await act(async () => done(site({ id: 3 })));
  second.unmount();
  expect(cancelled()).toBe(1);
});
