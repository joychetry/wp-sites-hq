// SPDX-License-Identifier: GPL-3.0-or-later
// Site tools: every list in every state, what a change asks and says, and text from a site that stays text.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { SiteTools } from "./SiteTools";
import { ClassicMonks } from "./ClassicMonks";
import { site } from "../test-fixtures";
import type { EmailRow, LinkRow, Site, SnippetRow, TaskRow } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
beforeEach(() => localStorage.clear());
afterEach(() => mockInvoke.mockReset());

const TOOLS = ["get-broken-links", "replace-broken-link", "rescan-post-links", "get-email-logs", "get-email-stats", "resend-email", "list-cron-events", "run-cron-event", "delete-cron-event", "list-snippets", "get-features"];
const pro = (id: number, name: string, over: Partial<Site> = {}) =>
  site({ id, name, url: `https://${name.toLowerCase()}.test`, capabilities: { abilities: TOOLS, plugin: { name: "Classic Monks Pro", version: "2.6.0" } }, ...over });
const A = pro(1, "Alpha");
const B = pro(2, "Beta");
const FREE = pro(3, "Gamma", { capabilities: { abilities: ["get-posts"], plugin: { name: "WP Sites HQ", version: "1.0.6" } } });
const BASIC = pro(4, "Delta", { mode: "basic", capabilities: {} });
const OUT = pro(5, "Epsilon", { sign_in_again: true });

const link = (id: number, over: Partial<LinkRow> = {}): LinkRow => ({ id, url: `https://gone.test/${id}`, page: "https://alpha.test/shop/", code: 404, error: "", warning: false, checked: "2026-12-28 09:00:00", ...over });
const email = (id: number, over: Partial<EmailRow> = {}): EmailRow => ({ id, to: "anna@example.com", subject: `Order ${id}`, status: "failed", error: "Refused.", at: "2026-12-28 09:00:00", can_send: true, ...over });
const task = (id: number, over: Partial<TaskRow> = {}): TaskRow => ({ id, hook: `hook_${id}`, args: "", at: 2_000_000_000 + id, schedule: "hourly", interval: 3600, late: false, ...over });
const code = (file: string, over: Partial<SnippetRow> = {}): SnippetRow => ({ file, name: file, description: "", kind: "PHP", on: true, runs: "init", ...over });
const list = <T,>(rows: T[], over: object = {}) => ({ rows, total: rows.length, off: null, sent_rate: null, stuck: false, ...over });

type Args = Record<string, unknown>;
/** Answers the core's commands; anything else is an empty list. Every call is kept. */
function core(on: Record<string, (a: Args) => unknown> = {}) {
  const calls: [string, Args][] = [];
  mockInvoke.mockImplementation(async (cmd, a) => {
    calls.push([cmd, (a ?? {}) as Args]);
    if (on[cmd]) return on[cmd]((a ?? {}) as Args);
    return cmd.endsWith("_list") ? list([]) : null;
  });
  return calls;
}
const show = (sites: Site[], props: { offline?: boolean; onSettings?: () => void } = {}) =>
  render(<SiteTools sites={sites} offline={props.offline ?? false} onSettings={props.onSettings ?? (() => {})} />);
const tab = (name: string) => fireEvent.click(screen.getByRole("tab", { name }));
const row = async (text: string | RegExp) => (await screen.findByText(text)).closest("tr")!;
const press = (name: string | RegExp, inside: HTMLElement = document.body) => fireEvent.click(within(inside).getByRole("button", { name }));

test("each list says when it is empty, and opens on what matters", async () => {
  const calls = core();
  show([A]);
  expect(await screen.findByRole("heading", { name: "No broken links found" })).toBeInTheDocument();
  expect(calls).toContainEqual(["links_list", { site: 1, warnings: false, offset: 0 }]);
  tab("Emails");
  expect(await screen.findByRole("heading", { name: "No failed emails in the log" })).toBeInTheDocument();
  expect(calls).toContainEqual(["emails_list", { site: 1, status: "failed", search: "" }]);
  tab("Scheduled tasks");
  expect(await screen.findByRole("heading", { name: "No scheduled tasks" })).toBeInTheDocument();
  tab("Snippets");
  expect(await screen.findByRole("heading", { name: "No snippets" })).toBeInTheDocument();
});

test("a link is replaced once, and Undo puts it back", async () => {
  let links = [link(7, { url: "https://old.test/a" }), link(8)];
  const calls = core({
    links_list: () => list(links),
    link_replace: () => ((links = [link(8)]), { places: 2, undo: 31 }),
    link_undo: () => void (links = [link(9, { url: "https://old.test/a" }), link(8)]),
  });
  show([A]);
  press(/^Replace: https:\/\/old/, await row("https://old.test/a"));
  const d = screen.getByRole("dialog", { name: "Replace a broken link" });
  expect(d).toHaveTextContent("https://old.test/a");
  expect(d).toHaveTextContent("Changes every copy of it on that page.");
  const box = within(d).getByRole("textbox", { name: /^New address/ });
  for (const bad of ["javascript:alert(1)", "ftp://x.test", "https://old.test/a", "https://x.test/a b", ""]) {
    fireEvent.change(box, { target: { value: bad } });
    press("Replace the link", d);
    expect(box).toHaveAccessibleDescription(bad === "https://old.test/a" ? /has now/ : /Enter a full web address/);
  }
  expect(calls.some(([c]) => c === "link_replace")).toBe(false);
  fireEvent.change(box, { target: { value: " https://new.test/a " } });
  press("Replace the link", d);
  expect(await screen.findByText("Replaced in 2 places on Alpha.")).toBeInTheDocument();
  expect(calls.filter(([c]) => c === "link_replace")).toEqual([["link_replace", { id: 7, newUrl: "https://new.test/a" }]]);
  await waitFor(() => expect(screen.queryByText("https://old.test/a")).toBeNull());
  press("Undo");
  await row("https://old.test/a");
  expect(calls).toContainEqual(["link_undo", { undo: 31 }]);
  expect(await screen.findByText("The old link is back.")).toBeInTheDocument();
});

test("without a sure undo none is offered", async () => {
  core({ tasks_list: () => list([task(1)]), task_delete: () => ({ places: 1, undo: null }) });
  show([A]);
  tab("Scheduled tasks");
  press(/^Delete hook_1/, await row("hook_1"));
  expect(screen.getByRole("dialog", { name: "Delete this scheduled task?" })).toHaveTextContent("The plugin that made it may add it again.");
  press("Delete the task");
  expect(await screen.findByText("Deleted hook_1 from Alpha.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
});

test("a failed email is sent again after a question, never twice, and a lost answer reads the log again", async () => {
  let answer: (e: string) => void = () => {};
  const calls = core({ emails_list: () => list([email(3), email(4, { can_send: false }), email(5, { status: "sent", can_send: false })], { total: null, sent_rate: 98.2 }), email_resend: () => new Promise((_, no) => (answer = no)) });
  show([A]);
  tab("Emails");
  expect(await screen.findByText("98.2% sent in 30 days on Alpha")).toBeInTheDocument();
  const r = await row("Order 3");
  // Only one that failed and that the site doesn't try again itself.
  expect(within(await row("Order 4")).queryByRole("button", { name: /^Send/ })).toBeNull();
  expect(await row("Order 4")).toHaveTextContent("The site tries again");
  expect(within(await row("Order 5")).queryByRole("button")).toBeNull();
  press(/^Send again: “Order 3”/, r);
  expect(screen.getByRole("dialog")).toHaveTextContent("Send “Order 3” to anna@example.com again? It goes to the same people as before.");
  press("Close without changes");
  expect(calls.some(([c]) => c === "email_resend")).toBe(false);
  press(/^Send again: “Order 3”/, r);
  press("Send again", screen.getByRole("dialog"));
  const button = within(await row("Order 3")).getByRole("button", { name: /^Sending/ });
  expect(button).toBeDisabled();
  expect(button).toHaveAccessibleName(/^Sending…/);
  fireEvent.click(button);
  const reads = calls.filter(([c]) => c === "emails_list").length;
  await act(async () => answer("No answer. Look at the log before you send it again."));
  expect(await screen.findByText("No answer. Look at the log before you send it again.")).toBeInTheDocument();
  expect(calls.filter(([c]) => c === "email_resend")).toEqual([["email_resend", { id: 3 }]]);
  expect(calls.filter(([c]) => c === "emails_list")).toHaveLength(reads + 1);
  press(/^See the error/, await row("Order 3"));
  expect(screen.getByRole("dialog", { name: "Why it wasn't sent" })).toHaveTextContent("Refused.");
});

test("tasks show when, how often, what they work on, and which are overdue", async () => {
  const calls = core({ tasks_list: () => list([task(1, { late: true, args: '{"b":1.0}' }), task(2, { schedule: "", interval: 0 }), task(3, { schedule: "every_so_often", interval: 5000 })], { stuck: true }) });
  show([A]);
  tab("Scheduled tasks");
  const first = await row("hook_1");
  expect(first).toHaveTextContent("Overdue");
  expect(first).toHaveTextContent('{"b":1.0}');
  expect(first).toHaveTextContent("Every hour");
  expect(await row("hook_2")).toHaveTextContent("Runs once");
  expect(await row("hook_3")).toHaveTextContent("every_so_often");
  expect(screen.getByText(/aren’t running on Alpha\. The host may have to run WP-Cron\./)).toBeInTheDocument();
  press(/^Run now: hook_1/, first);
  expect(screen.getByRole("dialog")).toHaveTextContent("Run hook_1 on Alpha now? It does whatever the plugin made it for.");
  press("Run now", screen.getByRole("dialog"));
  expect(await screen.findByText("Ran hook_1 on Alpha.")).toBeInTheDocument();
  expect(calls).toContainEqual(["task_run", { id: 1 }]);
});

test("the snippets open in the site's own Code Manager", async () => {
  const calls = core({ snippets_list: () => list([code("a b.php"), code("c.css", { on: false, kind: "CSS", runs: "some_hook" })]) });
  show([A]);
  tab("Snippets");
  expect(await row("c.css")).toHaveTextContent(/DraftCSS, some_hook/);
  press(/^Open in Code Manager: a b\.php/, await row("a b.php"));
  await waitFor(() => expect(calls).toContainEqual(["link_open", { url: "https://alpha.test/wp-admin/admin.php?page=classic-monks-code&action=edit&file=a%20b.php", site: 1 }]));
  // Nothing here changes one.
  expect(within(await row("a b.php")).getAllByRole("button")).toHaveLength(1);
});

test("text from a site stays text, and only a web address is a link", async () => {
  const bad = "<img src=x onerror=alert(1)>";
  const calls = core({
    links_list: () => list([link(1, { url: "javascript:alert(1)", page: "javascript:alert(2)", code: 0, error: bad }), link(2, { url: "https://real.test/" }), link(3, { url: "http://plain.test/" })]),
    emails_list: () => list([email(1, { subject: bad, to: bad, error: bad })]),
    tasks_list: () => list([task(1, { hook: bad, args: `["${bad}"]` })]),
    snippets_list: () => list([code("x.php", { name: bad, description: bad })]),
  });
  const { container } = show([A]);
  const first = await row("javascript:alert(1)");
  expect(within(first).queryByRole("button", { name: "javascript:alert(1)" })).toBeNull();
  expect(within(first).getByRole("button", { name: /^Open the page/ })).toBeDisabled();
  expect(within(await row("http://plain.test/")).queryByRole("button", { name: "http://plain.test/" })).toBeNull();
  press("https://real.test/");
  await waitFor(() => expect(calls).toContainEqual(["link_open", { url: "https://real.test/", site: undefined }]));
  for (const [name, n] of [["Broken links", 1], ["Emails", 1], ["Scheduled tasks", 1], ["Snippets", 2]] as const) {
    tab(name);
    await waitFor(() => expect(screen.getAllByText(bad).length).toBeGreaterThanOrEqual(n));
    expect(container.querySelector("img[src=x], script, a")).toBeNull();
  }
});

test("a part that is off says where, and opens its switch on the Classic Monks page", async () => {
  core({ links_list: (a) => (a.site === 2 ? list([], { off: "Turn it on.", total: null }) : list([link(1)])) });
  const onSettings = vi.fn();
  const { unmount } = show([A, B], { onSettings });
  expect(await screen.findByText("Broken Link Detection is off on Beta.")).toBeInTheDocument();
  press("Open its settings: Beta");
  expect(onSettings).toHaveBeenCalled();
  unmount();
  const toggle = { name: "enable_broken_link_detection", label: "Enable Broken Link Detection", description: "", on: false, locked: false };
  core({ inventory_list: () => [], cm_approvals: () => [], cm_controls: () => ({ on: 0, total: 1, tabs: [{ key: "core", label: "Core", subtabs: [{ key: "l", label: "Logs", description: "", cards: [{ title: "Logs", toggles: [toggle, { ...toggle, name: "x", label: "Something else" }], settings: [], elsewhere: 0 }] }] }] }) });
  render(<ClassicMonks sites={[A, B]} />);
  expect(await screen.findByRole("switch", { name: "Enable Broken Link Detection" })).toBeInTheDocument();
  expect(screen.queryByRole("switch", { name: "Something else" })).toBeNull();
  expect(screen.getByRole("combobox", { name: "Site" })).toHaveTextContent("Beta");
});

test("a site that fails or is slow doesn't hold the others up", async () => {
  let ok = false;
  core({ links_list: (a) => (a.site === 1 ? list([link(1)]) : a.site === 2 ? (ok ? list([link(2)]) : Promise.reject("It took too long.")) : new Promise(() => {})) });
  show([A, B, pro(6, "Zeta")]);
  await row("https://gone.test/1");
  expect(await screen.findByText(/^Beta didn't answer\. It took too long\./)).toBeInTheDocument();
  expect(screen.getByText(/1 site still to answer/)).toBeInTheDocument();
  ok = true;
  press("Try again: Beta");
  await row("https://gone.test/2");
  expect(screen.queryByText(/^Beta didn't answer/)).toBeNull();
});

test("six sites are read at a time", async () => {
  const waiting: (() => void)[] = [];
  const calls = core({ links_list: () => new Promise((ok) => waiting.push(() => ok(list([])))) });
  show(Array.from({ length: 9 }, (_, i) => pro(i + 1, `S${i}`)));
  const asked = () => calls.filter(([c]) => c === "links_list").length;
  await waitFor(() => expect(asked()).toBe(6));
  await act(async () => waiting[0]());
  await waitFor(() => expect(asked()).toBe(7));
});

test("the line names the sites that aren't listed, by reason, and stays hidden until the number changes", async () => {
  core();
  const all = [A, FREE, BASIC, OUT];
  const { rerender } = render(<SiteTools sites={all} offline={false} onSettings={() => {}} />);
  const line = "3 sites aren't listed: 1 doesn't have Classic Monks Pro, 1 is in Basic mode, 1 needs you to sign in.";
  expect(await screen.findByText(line)).toBeInTheDocument();
  press("Show the sites that aren't listed");
  expect(screen.getByText("Gamma").parentElement).toHaveTextContent("Gamma doesn't have Classic Monks Pro.");
  press("Hide this line until the number changes");
  expect(screen.queryByText(line)).toBeNull();
  rerender(<SiteTools key="again" sites={all} offline={false} onSettings={() => {}} />);
  expect(screen.queryByText(line)).toBeNull();
  rerender(<SiteTools key="again" sites={[A, FREE, BASIC]} offline={false} onSettings={() => {}} />);
  expect(await screen.findByText(/^2 sites aren't listed/)).toBeInTheDocument();
});

test("Pro on the site without the tool is told apart from no Pro", async () => {
  core();
  // The free plugin runs the connector, and Pro is there too.
  const both = pro(7, "Eta", { capabilities: { abilities: ["get-posts"], plugin: { name: "WP Sites HQ", version: "1" }, connector: { version: "1.1.0", hosts: [{ name: "Classic Monks Pro" }] } } });
  show([A, both]);
  expect(await screen.findByText(/^1 site isn't listed: 1 has Classic Monks Pro, but this list isn't allowed/)).toBeInTheDocument();
});

test("without Pro anywhere the page says what it needs, and asks no site", async () => {
  const calls = core();
  show([FREE, BASIC]);
  expect(screen.getByRole("heading", { name: "These tools come with Classic Monks Pro" })).toBeInTheDocument();
  expect(screen.getByText("It isn't on any of your sites.")).toBeInTheDocument();
  press("About Classic Monks Pro");
  await waitFor(() => expect(calls).toEqual([["link_open", { url: "https://classicmonks.com", site: undefined }]]));
});

test("more links come page by page, and the other lists say what is missing", async () => {
  const all = Array.from({ length: 230 }, (_, i) => link(i + 1));
  const calls = core({ links_list: (a) => list(all.slice(Number(a.offset), Number(a.offset) + 100), { total: 230 }), tasks_list: () => list(Array.from({ length: 100 }, (_, i) => task(i)), { total: 240 }) });
  show([A]);
  await row("https://gone.test/1");
  expect(screen.getAllByRole("row")).toHaveLength(101);
  press("Show 100 more");
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(201));
  press("Show 100 more");
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(231));
  expect(screen.queryByRole("button", { name: "Show 100 more" })).toBeNull();
  expect(calls.filter(([c]) => c === "links_list").map(([, a]) => a.offset)).toEqual([0, 100, 200]);
  tab("Scheduled tasks");
  expect(await screen.findByText("The next 100 tasks of Alpha are listed. Search to find the others.")).toBeInTheDocument();
  // The search goes to the site whose list didn't fit.
  fireEvent.change(screen.getByRole("searchbox", { name: "Search the list" }), { target: { value: "far" } });
  await waitFor(() => expect(calls).toContainEqual(["tasks_list", { site: 1, search: "far" }]), { timeout: 3000 });
});

test("a list that is all here is searched here, and the site filter is shared by the tabs", async () => {
  const calls = core({ links_list: (a) => list([link(Number(a.site)), link(Number(a.site) + 10)]), snippets_list: (a) => list([code(`s${a.site}.php`)]) });
  show([A, B]);
  await row("https://gone.test/2");
  fireEvent.change(screen.getByRole("searchbox", { name: "Search the list" }), { target: { value: "test/11" } });
  await waitFor(() => expect(screen.getAllByRole("row")).toHaveLength(2));
  await new Promise((ok) => setTimeout(ok, 500));
  expect(calls.filter(([c]) => c === "links_list")).toHaveLength(2);
  fireEvent.change(screen.getByRole("searchbox", { name: "Search the list" }), { target: { value: "" } });
  press("Site: Any");
  fireEvent.click(screen.getByRole("menuitemradio", { name: "Beta" }));
  await waitFor(() => expect(screen.queryByText("https://gone.test/1")).toBeNull());
  tab("Snippets");
  await row("s2.php");
  expect(screen.queryByText("s1.php")).toBeNull();
});

test("offline, what was read stays with its time", async () => {
  core({ links_list: () => list([link(1)]) });
  const { rerender } = render(<SiteTools sites={[A]} offline={false} onSettings={() => {}} />);
  await row("https://gone.test/1");
  rerender(<SiteTools sites={[A]} offline onSettings={() => {}} />);
  expect(screen.getByText(/The list shows what was read at \d\d:\d\d\./)).toHaveTextContent("This computer is offline.");
  expect(screen.getByText("https://gone.test/1")).toBeInTheDocument();
});

test("leaving the page tells the core to forget, and nothing of the email log stays in the browser", async () => {
  const calls = core({ emails_list: () => list([email(1, { subject: "zqmark" })]) });
  const { unmount } = show([A]);
  tab("Emails");
  await row("zqmark");
  unmount();
  expect(calls.at(-1)).toEqual(["site_tools_left", {}]);
  expect(JSON.stringify({ ...localStorage }) + JSON.stringify({ ...sessionStorage })).not.toContain("zqmark");
  expect(document.body).not.toHaveTextContent("zqmark");
});

test("a page's links are checked again", async () => {
  const answers = [2, 0];
  core({ links_list: () => list([link(1)]), links_rescan: () => answers.shift() });
  show([A]);
  press(/^Check \/shop\/ on Alpha again/, await row("https://gone.test/1"));
  expect(await screen.findByText("/shop/ has 2 broken links.")).toBeInTheDocument();
  await waitFor(() => expect(screen.getByRole("button", { name: /^Check/ })).toBeEnabled());
  press(/^Check \/shop\/ on Alpha again/);
  expect(await screen.findByText("No broken links on /shop/ now.")).toBeInTheDocument();
});

test.each(["list", "error"])("an answer to the list shown before doesn't land in the one shown now: %s", async (kind) => {
  let late = () => {};
  core({ links_list: (a) => (a.warnings ? list([link(2, { url: "https://maybe.test/" })]) : new Promise((ok, no) => (late = () => (kind === "list" ? ok(list([link(1)])) : no("Too slow."))))) });
  show([A]);
  await waitFor(() => expect(mockInvoke).toHaveBeenCalledWith("links_list", expect.anything()));
  press("Maybe");
  await row("https://maybe.test/");
  await act(async () => late());
  expect(screen.queryByText("https://gone.test/1")).toBeNull();
  expect(screen.queryByText(/Too slow/)).toBeNull();
});

test("a row at work can't be used again until its answer came", async () => {
  let answer: (v: unknown) => void = () => {};
  const wait = () => new Promise((ok) => (answer = ok));
  core({ links_list: () => list([link(1)]), link_replace: wait, tasks_list: () => list([task(1)]), task_run: wait });
  show([A]);
  press(/^Replace: /, await row("https://gone.test/1"));
  const d = screen.getByRole("dialog");
  fireEvent.change(within(d).getByRole("textbox"), { target: { value: "https://new.test/" } });
  press("Replace the link", d);
  const link1 = await row("https://gone.test/1");
  expect(within(link1).getByRole("button", { name: /^Working…: / })).toBeDisabled();
  expect(within(link1).getByRole("button", { name: /^Check / })).toBeDisabled();
  await act(async () => answer({ places: 1, undo: null }));
  // Without a sure undo a link offers none either.
  expect(await screen.findByText("Replaced in 1 place on Alpha.")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Undo" })).toBeNull();
  tab("Scheduled tasks");
  press(/^Run now: /, await row("hook_1"));
  press("Run now", screen.getByRole("dialog"));
  const task1 = await row("hook_1");
  expect(within(task1).getByRole("button", { name: /^Working…: / })).toBeDisabled();
  expect(within(task1).getByRole("button", { name: /^Delete / })).toBeDisabled();
  await act(async () => answer(null));
});

test("what a site doesn't allow can't be pressed", async () => {
  core({ links_list: () => list([link(1)]), emails_list: () => list([email(1)]), tasks_list: () => list([task(1)]) });
  show([pro(1, "Alpha", { capabilities: { abilities: ["get-broken-links", "get-email-logs", "list-cron-events"], plugin: { name: "Classic Monks Pro", version: "2.6.0" } } })]);
  expect(within(await row("https://gone.test/1")).getByRole("button", { name: /^Check / })).toBeDisabled();
  tab("Emails");
  expect(within(await row("Order 1")).queryByRole("button", { name: /^Send again/ })).toBeNull();
  tab("Scheduled tasks");
  const r = await row("hook_1");
  expect(within(r).getByRole("button", { name: /^Run now/ })).toBeDisabled();
  expect(within(r).getByRole("button", { name: /^Delete/ })).toBeDisabled();
});

test("rows stay when a later read fails, and offline is said once", async () => {
  let ok = true;
  core({ links_list: () => (ok ? list([link(1)]) : Promise.reject("No answer.")), links_rescan: () => ((ok = false), 1) });
  const { rerender } = render(<SiteTools sites={[A]} offline={false} onSettings={() => {}} />);
  press(/^Check /, await row("https://gone.test/1"));
  expect(await screen.findByText(/^Alpha didn't answer\. No answer\. Its rows are from \d\d:\d\d\./)).toBeInTheDocument();
  expect(screen.getByText("https://gone.test/1")).toBeInTheDocument();
  rerender(<SiteTools sites={[A]} offline onSettings={() => {}} />);
  expect(screen.getByText("https://gone.test/1")).toBeInTheDocument();
  expect(screen.queryByText(/didn't answer/)).toBeNull();
  // Nothing was read yet: the page says it is this computer, not the site.
  rerender(<SiteTools key="new" sites={[A]} offline onSettings={() => {}} />);
  expect(await screen.findByText("This computer is offline. Nothing was changed.")).toBeInTheDocument();
});

test("a search asks only the sites whose list didn't fit, and 100 rows are drawn at a time", async () => {
  const calls = core({ tasks_list: (a) => (a.site === 2 ? list(Array.from({ length: 100 }, (_, i) => task(i + 100)), { total: 240 }) : list([task(1), task(2)])) });
  const { rerender } = render(<SiteTools sites={[A, B]} offline={false} onSettings={() => {}} />);
  tab("Scheduled tasks");
  await screen.findByText("100 shown");
  expect(screen.getAllByRole("row")).toHaveLength(101);
  press("Show 100 more");
  expect(screen.getAllByRole("row")).toHaveLength(103);
  fireEvent.change(screen.getByRole("searchbox", { name: "Search the list" }), { target: { value: "hook" } });
  await waitFor(() => expect(calls).toContainEqual(["tasks_list", { site: 2, search: "hook" }]), { timeout: 3000 });
  expect(calls).not.toContainEqual(["tasks_list", { site: 1, search: "hook" }]);
  // The site picked is gone from the list: the others show again.
  press("Site: Any");
  fireEvent.click(screen.getByRole("menuitemradio", { name: "Beta" }));
  await waitFor(() => expect(screen.queryByText("hook_1")).toBeNull());
  rerender(<SiteTools sites={[A]} offline={false} onSettings={() => {}} />);
  await row("hook_1");
});
