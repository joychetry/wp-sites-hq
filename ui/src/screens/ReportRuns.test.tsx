// SPDX-License-Identifier: GPL-3.0-or-later
// Reports made each month: what waits, the look before one is sent, and when they are made.
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { Toaster, dismissAll } from "../components/feedback";
import { Reports, lastMonth } from "./Reports";
import { Clients } from "./Clients";
import { Overview } from "./Overview";
import { choose, site } from "../test-fixtures";
import { isAddress, needsYou, ordinal, runWords, scheduleWords, unknownWord } from "../reportruns";
import type { ReportRun, ReportSchedule, RunLook } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  mockInvoke.mockReset();
  dismissAll();
});

const SHOP = site({ id: 1, name: "Shop", client_id: 1, client: "Corner Bakery" });
const run = (over: Partial<ReportRun> = {}): ReportRun => ({
  id: 1, client_id: 1, client: "Corner Bakery", month: "2026-12", state: "ready", goes: false, report_id: 4, holes: [], message: "", next_at: null, made_at: 1, sent_at: null, sent_to: "", maybe_at: null, ...over,
});
const MAIL = { to: ["anna@cornerbakery.com"], copy: true, subject: "Website report for {month}", message: "Hi" };
const plan = (over: Partial<ReportSchedule> = {}): ReportSchedule => ({
  client_id: 1, client: "Corner Bakery", email: "anna@cornerbakery.com", sites: 1, saved: true, on: true, day: 1, hour: 9, send: false, channel_id: 5, mail: MAIL, reviewed: false, business: "Studio North",
  next: { month: "2027-01", at: 1801468800 }, missed: [], last_month: null, last_sent: null, ...over,
});
const LOOK: RunLook = { run: run(), pages: ['<svg viewBox="0 0 595 842"/>', '<svg viewBox="0 0 595 842"/>'], summary: ["The site was up."], sha: "abc", mail: { ...MAIL, subject: "Website report for December 2026" }, from: "joe@studio.example", stops: null };
const EMAIL = { id: 5, kind: "email", name: "Email", settings: { from: "joe@studio.example" }, kinds: ["all"], on: true };

type Answers = Record<string, unknown>;
function core(over: Answers = {}) {
  const calls: [string, Record<string, unknown>][] = [];
  const answers: Answers = { clients_list: [{ id: 1, name: "Corner Bakery", email: "anna@cornerbakery.com", notes: "" }], costs_list: [], reports_list: [], runs_list: [run()], schedules_list: [plan()], channels_list: [EMAIL], run_look: LOOK, activity_log: [], ...over };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push([cmd, a]);
    const answer = answers[cmd];
    if (answer instanceof Error) throw answer.message;
    return typeof answer === "function" ? answer(a) : (answer ?? null);
  });
  return { calls: (cmd: string) => calls.filter((c) => c[0] === cmd).map((c) => c[1]), answers };
}
const settings = vi.fn();
const page = () =>
  render(
    <>
      <Reports sites={[SHOP]} onHead={() => {}} onAdd={() => {}} onClients={() => {}} onSecurity={() => {}} onSettings={settings} />
      <Toaster />
    </>,
  );
const look = async () => {
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Review and send: Corner Bakery, December 2026" }));
  const sheet = await screen.findByRole("dialog", { name: "Corner Bakery, December 2026" });
  await within(sheet).findAllByRole("img");
  return within(sheet);
};

test("the words for a report, a schedule and what is typed", () => {
  expect(runWords(run())).toBe("Ready");
  expect(runWords(run({ holes: ["Shop is down."] }))).toBe("Something is missing: Shop is down.");
  expect(runWords(run({ state: "unsure" }))).toBe("Not sure it was sent.");
  expect(runWords(run({ state: "failed", message: "No." }))).toBe("Couldn't send: No.");
  expect(runWords(run({ state: "failed", report_id: null, message: "No." }))).toBe("Couldn't be made: No.");
  expect([run(), run({ goes: true }), run({ state: "making" }), run({ state: "sending" }), run({ state: "unsure" })].map(needsYou)).toEqual([true, false, false, false, true]);
  expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 28].map(ordinal).join(" ")).toBe("1st 2nd 3rd 4th 11th 12th 13th 21st 22nd 23rd 28th");
  expect(scheduleWords(plan({ last_sent: Date.UTC(2026, 11, 1, 12) / 1000 }))).toBe("every month on the 1st, last sent 1 Dec 2026");
  expect(scheduleWords(plan({ on: false }))).toBe("");
  expect([unknownWord("{client} {month} {business}"), unknownWord("a {name}"), unknownWord("{"), unknownWord("{}")]).toEqual([null, "{name}", null, "{}"]);
  expect(["a@b.c", "a b@c", "a@b, c@d", "x"].map(isAddress)).toEqual([true, false, false, false]);
});

test("nothing scheduled: the tab offers to set one up", async () => {
  core({ runs_list: [], schedules_list: [plan({ saved: false, on: false })] });
  page();
  // Nothing waits, so the page opens where reports are made.
  expect(await screen.findByRole("tab", { name: "Make reports" })).toHaveAttribute("aria-selected", "true");
  fireEvent.click(screen.getByRole("tab", { name: "To review" }));
  expect(await screen.findByText("Reports can be made for you each month")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Set one up" }));
  choose(await screen.findByRole("combobox", { name: "Client" }), "1");
  expect(await screen.findByRole("switch", { name: "Make this report every month" })).toBeChecked();
});

test("loading, and an error with Try again", async () => {
  const c = core({ runs_list: () => new Promise(() => {}) });
  const { unmount } = page();
  fireEvent.click(await screen.findByRole("tab", { name: "To review" }));
  expect(await screen.findByText("Loading the reports")).toBeInTheDocument();
  unmount();
  c.answers.runs_list = new Error("The database is busy.");
  page();
  fireEvent.click(await screen.findByRole("tab", { name: "To review" }));
  expect(await screen.findByText("The database is busy.")).toBeInTheDocument();
  c.answers.runs_list = [run()];
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText("Ready")).toBeInTheDocument();
});

test("every state says what it is and what can be done", async () => {
  core({
    runs_list: [
      run({ id: 1, client: "Shop A" }),
      run({ id: 2, client: "Shop B", holes: ["Shop is down.", "Shop had no security scan in December."] }),
      run({ id: 3, client: "Shop C", state: "unsure", message: "WP Sites HQ stopped while sending. Look in your Sent folder or ask the client.", maybe_at: 5 }),
      run({ id: 4, client: "Shop D", state: "failed", message: "Refused." }),
      run({ id: 5, client: "Shop E", state: "failed", report_id: null, message: "Busy." }),
      run({ id: 6, client: "Shop F", state: "making", report_id: null, message: "Waits until this computer is online." }),
      run({ id: 7, client: "Shop G", state: "sending" }),
      run({ id: 8, client: "Shop H", state: "failed", goes: true, message: "Later.", next_at: Math.floor(Date.now() / 1000) + 3600 }),
    ],
  });
  page();
  const table = within(await screen.findByRole("table", { name: "To review" }));
  // It opened here, and the tab counts what needs a person: A to E.
  expect(screen.getByRole("tab", { name: /To review\s*5/ })).toHaveAttribute("aria-selected", "true");
  const row = (name: string) => within(table.getByText(name).closest("tr")!);
  expect(row("Shop A").getByText("Ready")).toBeInTheDocument();
  expect(row("Shop B").getByText("Something is missing: Shop is down.")).toBeInTheDocument();
  expect(row("Shop B").getByText("Shop had no security scan in December.")).toBeInTheDocument();
  expect(row("Shop C").getByText("Not sure it was sent.")).toBeInTheDocument();
  expect(row("Shop C").getByText(/^WP Sites HQ stopped while sending\./)).toBeInTheDocument();
  expect(row("Shop C").getByRole("button", { name: /^Mark as sent/ })).toBeEnabled();
  expect(row("Shop C").getByRole("button", { name: /^Send again/ })).toBeEnabled();
  expect(row("Shop D").getByText("Couldn't send: Refused.")).toBeInTheDocument();
  expect(row("Shop E").getByText("Couldn't be made: Busy.")).toBeInTheDocument();
  expect(row("Shop E").getByRole("button", { name: /^Make again/ })).toBeEnabled();
  expect(row("Shop F").getByText("Waits until this computer is online.")).toBeInTheDocument();
  expect(row("Shop F").queryByRole("button", { name: /^Review/ })).toBeNull();
  // On its way: nothing can be pressed.
  expect(row("Shop G").queryAllByRole("button")).toHaveLength(0);
  expect(row("Shop H").getByText(/^Next try /)).toBeInTheDocument();
});

test("a report is looked at, its email changed for this time, and sent to who the button names", async () => {
  const c = core({ run_send: () => run({ state: "sent" }) });
  const sheet = await look();
  expect(sheet.getAllByRole("img", { name: /of the report$/ })).toHaveLength(2);
  expect(sheet.queryByText(/second one/)).toBeNull();
  fireEvent.change(sheet.getByRole("textbox", { name: "Subject" }), { target: { value: "Your December" } });
  const to = sheet.getByRole("combobox", { name: "To" });
  fireEvent.change(to, { target: { value: "not an address" } });
  fireEvent.keyDown(to, { key: "Enter" });
  expect(await sheet.findByText("not an address isn't an email address.")).toBeInTheDocument();
  expect(sheet.getByRole("button", { name: /^Send to/ })).toBeDisabled();
  fireEvent.click(sheet.getByRole("button", { name: "Remove address not an address" }));
  c.answers.runs_list = [];
  fireEvent.click(sheet.getByRole("button", { name: "Send to anna@cornerbakery.com" }));
  await screen.findAllByText("Sent to Corner Bakery.");
  expect(c.calls("run_send")).toEqual([{ id: 1, press: { mail: { ...LOOK.mail, subject: "Your December" }, sha: "abc", again: false } }]);
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("sending again says when it was sent before, and to whom", async () => {
  const before = run({ sent_at: 1796000000, sent_to: "anna@cornerbakery.com" });
  const c = core({ runs_list: [before], run_look: { ...LOOK, run: before }, run_send: () => run({ state: "sent" }) });
  const sheet = await look();
  expect(sheet.getByText(/^You sent this month's report on .* to anna@cornerbakery\.com\. Sending it again gives them a second one\.$/)).toBeInTheDocument();
  fireEvent.click(sheet.getByRole("button", { name: "Send again to anna@cornerbakery.com" }));
  await waitFor(() => expect(c.calls("run_send")).toHaveLength(1));
  expect((c.calls("run_send")[0].press as { again: boolean }).again).toBe(true);
});

test("a refusal, a file that changed, and email that is off", async () => {
  const c = core({ run_send: () => run({ state: "failed", message: "The mail server refused the address anna@cornerbakery.com." }) });
  let sheet = await look();
  fireEvent.click(sheet.getByRole("button", { name: /^Send to/ }));
  await screen.findAllByText(/^Corner Bakery, December 2026: The mail server refused/);
  c.answers.run_look = { ...LOOK, stops: "Email is off. Turn it on in Settings." };
  fireEvent.click(screen.getByRole("button", { name: /^Review and send/ }));
  sheet = within(await screen.findByRole("dialog"));
  expect(await sheet.findByText(/^Email is off\. Turn it on in Settings\./)).toBeInTheDocument();
  expect(sheet.getByRole("button", { name: /^Send to/ })).toBeDisabled();
  fireEvent.click(sheet.getByRole("button", { name: "Open Settings" }));
  expect(settings).toHaveBeenCalled();
  fireEvent.click(sheet.getByRole("button", { name: "Close without sending" }));
  c.answers.run_look = new Error("The file was changed or moved. Make it again.");
  fireEvent.click(screen.getByRole("button", { name: /^Review and send/ }));
  expect(await screen.findByText("The file was changed or moved. Make it again.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: /^Send to/ })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Make it again" }));
  await waitFor(() => expect(c.calls("run_make_again")).toEqual([{ id: 1 }]));
});

test("a file that changed while its email was written leaves nothing to press", async () => {
  const c = core({ run_send: new Error("The file was changed or moved. Make it again.") });
  const sheet = await look();
  c.answers.run_look = new Error("The file was changed or moved. Make it again.");
  fireEvent.click(sheet.getByRole("button", { name: /^Send to/ }));
  expect(await sheet.findByText("This report can't be shown")).toBeInTheDocument();
  expect(sheet.queryByRole("button", { name: /^Send/ })).toBeNull();
});

test("Don't send can be undone, and a report nobody is sure about marked as sent", async () => {
  const c = core({ runs_list: [run({ state: "unsure", maybe_at: 5 })], run_dismiss: () => run({ state: "dismissed" }) });
  page();
  fireEvent.click(await screen.findByRole("button", { name: /^Mark as sent/ }));
  await waitFor(() => expect(c.calls("run_mark_sent")).toEqual([{ id: 1 }]));
  await screen.findAllByText("Marked as sent.");
  fireEvent.click(screen.getByRole("button", { name: "More for: Corner Bakery, December 2026" }));
  fireEvent.click(await screen.findByRole("menuitem", { name: "Don't send" }));
  fireEvent.click((await screen.findAllByRole("button", { name: "Undo" }))[0]);
  await waitFor(() => expect(c.calls("run_dismiss")).toEqual([{ id: 1, undo: false }, { id: 1, undo: true }]));
});

test("a month that was missed can be made now", async () => {
  const c = core({ runs_list: [], schedules_list: [plan({ missed: ["2026-10"] })] });
  page();
  fireEvent.click(await screen.findByRole("tab", { name: "To review" }));
  expect(await screen.findByText("October was missed.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Make it now: Corner Bakery, October 2026" }));
  await waitFor(() => expect(c.calls("run_make")).toEqual([{ client: 1, month: "2026-10" }]));
});

const open = async () => {
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Schedule: Corner Bakery" }));
  await screen.findByRole("combobox", { name: "Send from" });
  return within(screen.getByRole("dialog", { name: "Report for Corner Bakery" }));
};

test("sending by itself is there after a review, and goes with other people or another copy", async () => {
  const c = core({ schedule_save: () => plan({ last_month: "2026-12" }) });
  let sheet = await open();
  expect(sheet.getByRole("radio", { name: /^Send it by itself/ })).toBeDisabled();
  expect(sheet.getByText("Available after you have reviewed and sent one report to this client.")).toBeInTheDocument();
  fireEvent.click(sheet.getByRole("button", { name: "Close without saving" }));
  c.answers.schedules_list = [plan({ reviewed: true })];
  document.body.innerHTML = "";
  sheet = await open();
  const alone = () => sheet.getByRole("radio", { name: /^Send it by itself/ });
  fireEvent.click(alone());
  expect(alone()).toBeChecked();
  fireEvent.click(sheet.getByRole("checkbox", { name: /^A copy to me at joe@studio\.example/ }));
  expect(alone()).toBeDisabled();
  expect(alone()).not.toBeChecked();
  fireEvent.click(sheet.getByRole("checkbox", { name: /^A copy to me/ }));
  expect(alone()).toBeChecked();
  choose(sheet.getByRole("combobox", { name: "Day" }), "15");
  fireEvent.click(sheet.getByRole("button", { name: "Save the schedule" }));
  await waitFor(() => expect(c.calls("schedule_save")).toEqual([{ edit: { client_id: 1, on: true, day: 15, hour: 9, send: true, channel_id: 5, mail: MAIL } }]));
  // The report about last month is offered at once.
  fireEvent.click(await screen.findByRole("button", { name: "Make December now" }));
  await waitFor(() => expect(c.calls("run_make")).toEqual([{ client: 1, month: "2026-12" }]));
});

test("other people take sending by itself out of what is saved", async () => {
  const c = core({ schedules_list: [plan({ reviewed: true, send: true })] });
  const sheet = await open();
  fireEvent.click(sheet.getByRole("checkbox", { name: /^A copy to me/ }));
  fireEvent.click(sheet.getByRole("button", { name: "Save the schedule" }));
  await waitFor(() => expect(c.calls("schedule_save")).toMatchObject([{ edit: { send: false, mail: { copy: false } } }]));
});

test("a word in braces that means nothing is a mistake while it is typed", async () => {
  core();
  const sheet = await open();
  const save = sheet.getByRole("button", { name: "Save the schedule" });
  expect(sheet.getByText(/The subject reads “Website report for January 2027”/)).toBeInTheDocument();
  fireEvent.change(sheet.getByRole("textbox", { name: "Message" }), { target: { value: "Hi {name}" } });
  expect(sheet.getByText("{name} means nothing here. Use {client}, {month} or {business}.")).toBeInTheDocument();
  expect(save).toBeDisabled();
  fireEvent.change(sheet.getByRole("textbox", { name: "Message" }), { target: { value: "Hi {client}" } });
  expect(save).toBeEnabled();
});

test("without a business name it says where to give it one", async () => {
  core({ schedules_list: [plan({ business: "" })] });
  const sheet = await open();
  expect(sheet.getByText(/Give it one under Reports: open a client’s report, then Branding\./)).toBeInTheDocument();
});

test("without an email account it says to add one, and day 1 isn't before 06:00", async () => {
  core({ channels_list: [], runs_list: [run()] });
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Schedule: Corner Bakery" }));
  const sheet = within(await screen.findByRole("dialog"));
  expect(await sheet.findByText("Add your email in Settings first.")).toBeInTheDocument();
  expect(sheet.getByText(/^WP Sites HQ must be running on that day\. If it isn’t, the report is made the next time it runs\./)).toBeInTheDocument();
  fireEvent.click(sheet.getByRole("combobox", { name: "Time" }));
  expect(screen.getAllByRole("option")[0]).toHaveTextContent("06:00");
});

test("a client's row and sheet say when their report is made", async () => {
  core({ schedules_list: [plan({ last_sent: Date.UTC(2026, 11, 1, 12) / 1000 })] });
  render(<Clients sites={[SHOP]} onSettings={() => {}} />);
  expect(await screen.findByText("Report: every month on the 1st, last sent 1 Dec 2026")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Corner Bakery" }));
  fireEvent.click(await screen.findByRole("button", { name: "Change the schedule" }));
  expect(await screen.findByRole("dialog", { name: "Report for Corner Bakery" })).toBeInTheDocument();
});

test("Overview lists what waits, for one and for 40 clients", async () => {
  core();
  const go = vi.fn();
  const props = { sites: [SHOP], onOpen: () => {}, onCheck: async () => {}, onSignInAgain: () => {}, onAdd: () => {}, onGo: go };
  const { rerender } = render(<Overview {...props} toReview={[run()]} />);
  expect(screen.getByText("Corner Bakery's report for December 2026")).toBeInTheDocument();
  rerender(<Overview {...props} toReview={Array.from({ length: 40 }, (_, i) => run({ id: i }))} />);
  expect(screen.getByText("40 client reports wait for you")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Open Reports" }));
  expect(go).toHaveBeenCalledWith("Reports");
});

test("40 clients: each has its row, and the tab the count", async () => {
  const names = Array.from({ length: 40 }, (_, i) => `Client ${i + 1}`);
  core({ runs_list: names.map((client, i) => run({ id: i + 1, client_id: i + 1, client, month: lastMonth() })), schedules_list: names.map((client, i) => plan({ client_id: i + 1, client })) });
  page();
  const table = await screen.findByRole("table", { name: "To review" });
  expect(within(table).getAllByRole("button", { name: /^Review and send/ })).toHaveLength(40);
  expect(screen.getByRole("tab", { name: /To review\s*40/ })).toBeInTheDocument();
});
