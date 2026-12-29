// SPDX-License-Identifier: GPL-3.0-or-later
// Client reports: choosing one, making it, and the ones made before; and the search settings reports read.
import { NO_RULES } from "../demo";
import { act, render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { Reports, lastMonth } from "./Reports";
import { fileLink } from "./ReportEditor";
import { Settings } from "./Settings";
import { site } from "../test-fixtures";
import { HeadSlot } from "../components/ui";
import type { AppSettings, OpenReport, PastReport, ReportEdits } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => mockInvoke.mockReset());

const A = site({ id: 1, name: "Alpha", client_id: 1, client: "Rosa" });
const B = site({ id: 2, name: "Beta", client_id: 1, client: "Rosa" });
const C = site({ id: 3, name: "Gamma" });
const SAVED = { id: 9, pdf: "/d/rosa-september-2026.pdf", html: "/d/rosa-september-2026.html" };
const PAST: PastReport = { id: 7, client_id: 1, client: "Rosa", month: "2026-08", sites: 2, made_at: 1788000000, pdf: "/d/a.pdf", html: "/d/a.html", here: true, sent_at: null, sent_to: "" };
const part = (part: OpenReport["parts"][number]["part"], why = "") => ({ part, live: !why, why });
const OPEN: OpenReport = {
  id: 3,
  ask: { client_id: 1, site_ids: [], month: lastMonth(), zone: "" },
  client: "Rosa",
  sites: ["Alpha", "Beta"],
  parts: [part("uptime"), part("speed"), part("updates"), part("security"), part("published"), part("store"), part("search", "Off in Settings")],
  misses: [],
  changed: [],
  differs: [],
  choices: { off: [], order: [], note: "", next: [], letter: false },
  branding: { name: "North", contact: "", accent: "#1f6feb", white_label: false, logo: null },
  own: false,
};

function core(clients = [{ id: 1, name: "Rosa", email: "", notes: "" }], over: Partial<{ past: PastReport[]; open: Partial<OpenReport>; save: () => unknown }> = {}) {
  const calls: [string, Record<string, unknown>][] = [];
  let app: AppSettings = { report_name: "", report_footer: "", report_accent: "", white_label: false, search_console: false, agentedseo: false, auto_update: false, notices: { down: true, vulnerability: true, certificate: true, domain: true, sign_in: true, backup: true, report: true, looks: true }, ...NO_RULES };
  let gsc = { on: false, client: false, connected: false };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push([cmd, a]);
    switch (cmd) {
      case "clients_list":
        return clients;
      case "runs_list":
      case "schedules_list":
        return [];
      case "reports_list":
        return over.past ?? [];
      case "report_open":
        return { ...OPEN, ...over.open };
      case "report_draw": {
        const { choices, branding } = a.edits as ReportEdits;
        return { pages: [`p1 ${choices.note} ${branding.name}`, "p2"], missing: "", darker: null, summary: ["Both sites were up."] };
      }
      case "report_page":
        return `<svg xmlns="http://www.w3.org/2000/svg"><title>${a.page}</title></svg>`;
      case "report_save":
        return over.save ? over.save() : SAVED;
      case "report_own_branding":
        return { ...OPEN.branding, name: a.own ? "Own" : "North" };
      case "report_logo":
        return a.data ? { ext: "png", data: a.data } : null;
      case "report_example":
        return "<svg/>";
      case "file_open":
      case "file_show":
        return null;
      case "app_settings_get":
        return app;
      case "app_settings_save":
        app = a.settings as AppSettings;
        gsc = { ...gsc, on: app.search_console };
        return app;
      case "gsc_status":
        return gsc;
      case "gsc_set_client":
        gsc = { ...gsc, client: true };
        return gsc;
      case "gsc_connect":
        gsc = { ...gsc, connected: true };
        return gsc;
    }
    throw new Error(cmd);
  });
  return calls;
}

test("last month is the one before today's, across a year", () => {
  expect(lastMonth(new Date(2026, 9, 28))).toBe("2026-09");
  expect(lastMonth(new Date(2027, 0, 5))).toBe("2026-12");
});

const show = (sites = [A, B, C]) => {
  const at = { head: null as null | { title: string; about: string; back: () => void }, clients: vi.fn(), add: vi.fn(), security: vi.fn() };
  const slot = document.body.appendChild(document.createElement("div"));
  const view = render(
    <HeadSlot.Provider value={slot}>
      <Reports sites={sites} onHead={(h) => (at.head = h)} onAdd={at.add} onClients={at.clients} onSecurity={at.security} onSettings={() => {}} />
    </HeadSlot.Provider>,
  );
  return { ...view, at };
};
const drawn = (calls: [string, Record<string, unknown>][]) => calls.filter(([c]) => c === "report_draw").map(([, a]) => a as { edits: ReportEdits; keep: boolean });
/** Rosa's report, open with its two pages. */
const make = async (over: Parameters<typeof core>[1] = {}) => {
  const calls = core(undefined, over);
  const v = show();
  fireEvent.click(await screen.findByRole("button", { name: "Make the report: Rosa" }));
  await screen.findByRole("img", { name: "Page 2 of the report" });
  return { calls, ...v };
};

test("a client's report is read, shown as its real pages, and saved", async () => {
  const { calls, at } = await make();
  const ask = calls.find(([c]) => c === "report_open")![1];
  expect(ask).toMatchObject({ ask: { client_id: 1, site_ids: [], month: lastMonth() }, again: null });
  expect((ask.ask as { zone: string }).zone).not.toBe("");
  expect(at.head).toMatchObject({ title: "Rosa" });
  expect(at.head!.about).toMatch(/, two sites$/);
  // Opening a report changes nothing that is kept for next month.
  expect(drawn(calls).map((d) => d.keep)).toEqual([false]);
  expect(screen.getByText("Both sites were up.")).toBeInTheDocument();
  expect(calls.filter(([c]) => c === "reports_list")).toHaveLength(1);
  act(() => at.head!.back());
  expect(await screen.findByRole("button", { name: "Make the report: Rosa" })).toBeInTheDocument();
  expect(at.head).toBeNull();
});

test("only the pages a change touched are fetched again, and the change is kept", async () => {
  const { calls } = await make();
  const second = screen.getByRole("img", { name: "Page 2 of the report" }).getAttribute("src");
  fireEvent.click(screen.getByRole("button", { name: "Words" }));
  const note = screen.getByRole("textbox", { name: /Your note/ });
  fireEvent.change(note, { target: { value: "Hel" } });
  fireEvent.change(note, { target: { value: "Hello" } });
  await waitFor(() => expect(decodeURIComponent(screen.getByRole("img", { name: "Page 1 of the report" }).getAttribute("src")!)).toContain("p1 Hello North"));
  expect(screen.getByRole("img", { name: "Page 2 of the report" }).getAttribute("src")).toBe(second);
  expect(drawn(calls)).toHaveLength(2);
  expect(drawn(calls)[1]).toMatchObject({ keep: true, edits: { choices: { note: "Hello" } } });
  expect(calls.filter(([c]) => c === "report_page").map(([, a]) => a.page)).toEqual(["p1  North", "p2", "p1 Hello North"]);
});

test("words typed just before leaving are still kept", async () => {
  const { calls, unmount } = await make();
  fireEvent.click(screen.getByRole("button", { name: "Words" }));
  fireEvent.change(screen.getByRole("textbox", { name: /Your note/ }), { target: { value: "Bye" } });
  unmount();
  await waitFor(() => expect(drawn(calls).at(-1)).toMatchObject({ keep: true, edits: { choices: { note: "Bye" } } }));
});

test("parts are turned off and moved; ones with nothing say why", async () => {
  const { calls } = await make();
  expect(screen.getByRole("checkbox", { name: /Google search/ })).toBeDisabled();
  expect(screen.getByText("Off in Settings")).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Move Uptime up" })).toBeDisabled();
  fireEvent.click(screen.getByRole("button", { name: "Move Speed up" }));
  await waitFor(() => expect(screen.getByRole("button", { name: "Move Speed down" })).toHaveFocus());
  fireEvent.click(screen.getByRole("checkbox", { name: "Security" }));
  await waitFor(() => expect(drawn(calls).at(-1)!.edits.choices).toMatchObject({ off: ["security"], order: ["speed", "uptime", "updates", "security", "published", "store", "search"] }));
});

test("up to five suggestions, and removing one keeps the others", async () => {
  const { calls } = await make();
  fireEvent.click(screen.getByRole("button", { name: "Words" }));
  const add = screen.getByRole("button", { name: "Add a suggestion" });
  for (let i = 0; i < 6; i++) fireEvent.click(add);
  expect(screen.getAllByRole("textbox", { name: /Suggestion \d: title/ })).toHaveLength(5);
  fireEvent.change(screen.getByRole("textbox", { name: "Suggestion 2: title" }), { target: { value: "Move the shop" } });
  fireEvent.click(screen.getByRole("button", { name: "Remove suggestion 1" }));
  await waitFor(() => expect(drawn(calls).at(-1)!.edits.choices.next.map((n) => n.title)).toEqual(["Move the shop", "", "", ""]));
});

test("branding of one client's own, and a logo that is checked first", async () => {
  const { calls, container } = await make();
  fireEvent.click(screen.getByRole("button", { name: "Branding" }));
  fireEvent.click(screen.getByRole("button", { name: "This client" }));
  expect(await screen.findByText(/Only Rosa gets this/)).toBeInTheDocument();
  expect(calls).toContainEqual(["report_own_branding", { client: 1, own: true }]);
  expect(screen.getByRole("textbox", { name: "Business name" })).toHaveValue("Own");
  const input = container.querySelector<HTMLInputElement>('input[type="file"]')!;
  fireEvent.change(input, { target: { files: [new File([new Uint8Array(1024 * 1024 + 1)], "big.png")] } });
  expect(await screen.findByRole("alert")).toHaveTextContent("over 1 MB");
  expect(calls.some(([c]) => c === "report_logo")).toBe(false);
  fireEvent.change(input, { target: { files: [new File(["abc"], "a.png")] } });
  expect(await screen.findByRole("img", { name: "Your logo" })).toHaveAttribute("src", "data:image/png;base64,YWJj");
  expect(calls).toContainEqual(["report_logo", { client: 1, data: "YWJj" }]);
});

test("figures that couldn't be read are named, and trying again keeps what was written", async () => {
  const { calls } = await make({ open: { misses: [{ site: "Beta", what: "sales", why: "Timed out." }] } });
  expect(screen.getByText("One figure couldn\u2019t be read")).toBeInTheDocument();
  expect(screen.getByText("Beta: sales. Timed out.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Words" }));
  fireEvent.change(screen.getByRole("textbox", { name: /Your note/ }), { target: { value: "Mine" } });
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  await waitFor(() => expect(calls.filter(([c]) => c === "report_open")).toHaveLength(2));
  await waitFor(() => expect(drawn(calls).at(-1)!.edits.choices.note).toBe("Mine"));
  expect(screen.getByRole("textbox", { name: /Your note/ })).toHaveValue("Mine");
});

test("files that differ are told beside the report, lead to Security, and don't stop saving", async () => {
  const { at, unmount } = await make({ open: { differs: [["Beta", "WordPress"]] } });
  expect(screen.getByText("Files of WordPress on Beta differ from WordPress.org\u2019s copies. This isn\u2019t in the report.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Save as PDF" }));
  expect(await screen.findByText("Saved rosa-september-2026.pdf")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open Security" }));
  expect(at.security).toHaveBeenCalledOnce();
  unmount();
  // Many sites: the first four are named.
  const five = await make({ open: { differs: ["A", "B", "C", "D", "E"].map((s): [string, string] => [s, "WordPress and Akismet"]) } });
  expect(screen.getAllByText(/^Files of WordPress and Akismet on [A-D] differ/)).toHaveLength(4);
  expect(screen.getByText("And one more site.")).toBeInTheDocument();
  five.unmount();
  await make();
  expect(screen.queryByRole("button", { name: "Open Security" })).toBeNull();
});

test("a report that can't go in Downloads is offered to Documents", async () => {
  let tries = 0;
  const { calls } = await make({
    save: () => {
      if (tries++ === 0) throw "Couldn't save the report: the disk Downloads is on is full.";
      return SAVED;
    },
  });
  fireEvent.click(screen.getByRole("button", { name: "Save as PDF" }));
  fireEvent.click(await screen.findByRole("button", { name: "Save in Documents" }));
  expect(await screen.findByText("Saved rosa-september-2026.pdf")).toBeInTheDocument();
  expect(calls.filter(([c]) => c === "report_save").map(([, a]) => a.documents)).toEqual([false, true]);
});

test("a site that can't be read at all leaves the way to try again", async () => {
  const calls = core();
  const all = mockInvoke.getMockImplementation()!;
  let bad = true;
  mockInvoke.mockImplementation(async (cmd, args) => {
    if (cmd === "report_open" && bad) throw "That client is gone.";
    return all(cmd, args);
  });
  show();
  fireEvent.click(await screen.findByRole("button", { name: "Make the report: Rosa" }));
  expect(await screen.findByRole("alert")).toHaveTextContent("That client is gone.");
  bad = false;
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByRole("img", { name: "Page 1 of the report" })).toBeInTheDocument();
  expect(calls.length).toBeGreaterThan(0);
});

test("past reports open, or are made again with what changed", async () => {
  const calls = core(undefined, { past: [PAST, { ...PAST, id: 6, month: "2026-07", here: false }], open: { changed: [["Updates made", "23", "24"]] } });
  show();
  fireEvent.click(await screen.findByRole("tab", { name: "Past reports" }));
  fireEvent.click(screen.getByRole("button", { name: "Open: Rosa, August 2026" }));
  expect(calls).toContainEqual(["file_open", { path: "/d/a.pdf" }]);
  // One that was moved can't be opened from here.
  expect(screen.queryByRole("button", { name: "Open: Rosa, July 2026" })).toBeNull();
  expect(screen.getByText("File moved or deleted")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Make again: Rosa, August 2026" }));
  expect(await screen.findByText("Updates made: 23 then, 24 now")).toBeInTheDocument();
  expect(calls.find(([c]) => c === "report_open")![1]).toMatchObject({ again: 7, ask: { month: "2026-08" } });
});

test("without clients an example shows, and sites are picked one by one", async () => {
  const calls = core([]);
  const { at } = show([A, C]);
  expect(await screen.findByRole("img", { name: /example report/ })).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Add a client" }));
  expect(at.clients).toHaveBeenCalled();
  fireEvent.click(screen.getByRole("button", { name: "Pick sites instead" }));
  const go = screen.getByRole("button", { name: "Make the report" });
  expect(go).toBeDisabled();
  fireEvent.click(screen.getByRole("checkbox", { name: /^Gamma/ }));
  fireEvent.click(go);
  await waitFor(() => expect(calls.find(([c]) => c === "report_open")![1]).toMatchObject({ ask: { client_id: null, site_ids: [3], month: lastMonth() } }));
});

test("a client without sites leads to Clients, and no sites at all to adding one", async () => {
  core([{ id: 5, name: "Mirela", email: "", notes: "" }]);
  const { at, unmount } = show();
  fireEvent.click(await screen.findByRole("button", { name: "Open Clients to choose sites for Mirela" }));
  expect(at.clients).toHaveBeenCalled();
  unmount();
  const none = show([]);
  fireEvent.click(screen.getByRole("button", { name: /^Add a site/ }));
  expect(none.at.add).toHaveBeenCalled();
});

test("a link to a saved file, on each system", () => {
  expect(fileLink("/home/a b/r#1 \u0939.pdf")).toBe("file:///home/a%20b/r%231%20%E0%A4%B9.pdf");
  expect(fileLink("C:\\Users\\Jo\\r.pdf")).toBe("file:///C:/Users/Jo/r.pdf");
});

test("branding is on the report now, and Search Console asks for a client, then connects", async () => {
  const calls = core();
  const open = vi.fn();
  render(<Settings theme="system" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={open} onCheck={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: "Open Reports" }));
  expect(open).toHaveBeenCalled();

  fireEvent.click(await screen.findByRole("switch", { name: /Google Search Console/ }));
  const id = await screen.findByRole("textbox", { name: "Google client ID" });
  fireEvent.change(id, { target: { value: "1.apps.googleusercontent.com" } });
  fireEvent.change(screen.getByLabelText("Google client secret"), { target: { value: "s" } });
  // The switch waits for the client: closing the dialog now would leave it off.
  expect(screen.getByRole("switch", { name: /Google Search Console/ })).not.toBeChecked();
  fireEvent.click(screen.getByRole("button", { name: "Save and connect" }));
  expect(await screen.findByText("Your Google account is connected, read only.")).toBeInTheDocument();
  expect(calls).toContainEqual(["gsc_set_client", { id: "1.apps.googleusercontent.com", secret: "s" }]);
  const status = screen.getAllByRole("status").find((s) => within(s).queryByText("Connected to Search Console."));
  expect(status).toBeTruthy();
});
