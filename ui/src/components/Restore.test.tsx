// SPDX-License-Identifier: GPL-3.0-or-later
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup, Gained, LeftOut, Restore } from "../api";
import { gainedWords, LET_FINISH, restoreSaid, until } from "../backups";
import { Backups } from "../screens/Backups";
import { site } from "../test-fixtures";
import { RestoreStrip } from "./Restore";

const listeners: Record<string, (() => void)[]> = {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((e: string, f: () => void) => ((listeners[e] ??= []).push(f), Promise.resolve(() => {}))) }));
const mockInvoke = vi.mocked(invoke);

const NOW = Math.floor(Date.now() / 1000);
const SHOP = site({ id: 1, name: "Shop", url: "https://shop.test" });
const backup = (over: Partial<Backup> = {}): Backup => ({
  id: 5, site_id: 1, site_name: "Shop", site_url: "https://shop.test", folder: "shop", why: "you", state: "complete", files: 10, tables: 3, rows: 40, bytes: 2048, new_bytes: 1024,
  started_at: NOW - 60, ended_at: NOW - 30, checked_at: NOW - 30, damaged: false, keep: false, odd_clock: false, notes: [], message: "", leave_out: { types: [], folders: [] }, ...over,
});
const restore = (over: Partial<Restore> = {}): Restore => ({
  id: 3, backup_id: 5, backup_at: NOW - 60, site_id: 1, site_name: "Shop", site_url: "https://shop.test", what: "everything", step: "send", state: "running", until: NOW + 86000, started_at: NOW,
  switched_at: null, ended_at: null, well: true, reach: true, message: "", waits: "", hand: null, cache: "cleared", left_out: null, open_folders: [], signed_out: false, busy: null, ...over,
});
const busy = (doing: string, over = {}) => ({ doing, done: 42, total: 100, message: "", stopping: false, ...over });
const GAINED: Gained = { posts: 0, media: 0, changed: 0, comments: 12, orders: 3, users: 0, admins: [] };
const LOOK = { backup_id: 5, site_name: "Shop", at: NOW - 60, files: 10, tables: 3, gained: GAINED, returning: [] as string[] | null, files_only: "", left_out: null as LeftOut | null, network: 0, by_hand: false, reason: "", sign_in: false, older: false, clock: 0 };

const UNCOUNTED = "Not counted, but lost too: changes to older orders, comments and users, and to settings, menus and design.";

let restores: Restore[];
let backups: Backup[];
let answers: Record<string, unknown>;
let refuse: Record<string, string>;
beforeEach(() => {
  restores = [];
  backups = [backup()];
  answers = {};
  refuse = {};
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (refuse[cmd]) throw refuse[cmd];
    if (cmd in answers) return answers[cmd];
    if (cmd === "restore_list") return restores;
    if (cmd === "restore_look") return LOOK;
    if (cmd === "restore_start") return 3;
    if (cmd === "backups_list")
      return { folder: "/b", ready: true, can_choose: false, free: 5e9, has_key: true, key_saved_at: 1, backups, busy: [], plans: [], keep: { days: 7, weeks: 4, months: 3, updates: 7 }, first: "day", leave_out: { types: [".zip"], folders: [] }, leave_out_of: {}, zip_hints: {}, message: "", used: {} };
    return null;
  });
});
afterEach(() => mockInvoke.mockReset());
const calls = (cmd: string) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const now = (r: Restore[]) => act(async () => ((restores = r), listeners["backups-changed"].forEach((f) => f())));
const page = (sites = [SHOP]) =>
  render(
    <>
      <RestoreStrip />
      <Backups sites={sites} open={1} onAdd={() => {}} />
    </>,
  );
const ask = async () => {
  page();
  fireEvent.click(await screen.findByRole("button", { name: /^Restore the backup/ }));
  return screen.findByRole("dialog", { name: "Restore Shop" });
};
const strip = async (r: Restore) => {
  restores = [r];
  render(<RestoreStrip />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the restore of Shop" }));
  return screen.findByRole("dialog", { name: "Restore Shop" });
};
const press = (el: HTMLElement, name: string) => fireEvent.click(within(el).getByRole("button", { name }));

test("what the site got since is counted before anything is sent, and Keep it is said to lose it", async () => {
  const d = await ask();
  expect(await within(d).findByText(/since the backup will be gone: 3 orders and 12 comments\./)).toBeInTheDocument();
  expect(d).toHaveTextContent("Once the restore is kept it is lost for good.");
  expect(calls("restore_start")).toEqual([]);
  fireEvent.click(within(d).getByRole("radio", { name: /^Only the files/ }));
  expect(d).toHaveTextContent("Newer posts, orders and comments stay.");
  fireEvent.click(within(d).getByRole("radio", { name: /^Only the database/ }));
  expect(within(d).queryByRole("checkbox")).toBeNull();
});

test.each([
  ["something", GAINED],
  ["nothing", { ...GAINED, comments: 0, orders: 0 }],
  ["what the site couldn't count", null],
])("what isn't counted is said whenever the database goes back: %s", async (_, gained) => {
  answers.restore_look = { ...LOOK, gained };
  const d = await ask();
  await within(d).findByRole("radio", { name: /^Everything/ });
  expect(d).toHaveTextContent(UNCOUNTED);
  fireEvent.click(within(d).getByRole("radio", { name: /^Only the files/ }));
  expect(d).not.toHaveTextContent(UNCOUNTED);
  fireEvent.click(within(d).getByRole("radio", { name: /^Only the database/ }));
  press(d, "Next");
  expect(d).toHaveTextContent(UNCOUNTED);
});

test("the dialog names who can sign in after it, and says nothing of that for the files alone", async () => {
  answers.restore_look = { ...LOOK, gained: { ...GAINED, users: 2, admins: ["lena"] }, returning: ["old-agency"] };
  const d = await ask();
  await within(d).findByText(/Administrators again after this: old-agency\./);
  expect(d).toHaveTextContent("2 users who are there now go, also the administrator lena.");
  expect(d).toHaveTextContent("Everybody has to log in to WordPress again, and login passwords are those of the backup.");
  fireEvent.click(within(d).getByRole("radio", { name: /^Only the files/ }));
  expect(d).not.toHaveTextContent(/log in to WordPress again|old-agency|lena/);
});

test("an older backup that doesn't name its administrators says so", async () => {
  answers.restore_look = { ...LOOK, returning: null };
  expect(await within(await ask()).findByText(/doesn’t say who its administrators were/)).toBeInTheDocument();
});

test("what other programs built on the database leaves only the files to restore", async () => {
  answers.restore_look = { ...LOOK, files_only: "Tables of another program point into this site's: crm_orders." };
  const d = await ask();
  await within(d).findByText(/crm_orders/);
  expect(within(d).getByRole("radio", { name: /^Everything/ })).toBeDisabled();
  expect(within(d).getByRole("radio", { name: /^Only the database/ })).toBeDisabled();
  expect(within(d).getByRole("radio", { name: /^Only the files/ })).toBeChecked();
  press(d, "Next");
  fireEvent.change(within(d).getByRole("textbox"), { target: { value: "Shop" } });
  press(d, "Restore Shop");
  await waitFor(() => expect(calls("restore_start")).toEqual([{ id: 5, what: "files", config: false, name: "Shop", byHand: false }]));
});

test("one with something wrong promises no end, and can be checked again", async () => {
  const d = await strip(restore({ step: "check", state: "ready", well: false, reach: false, message: "Undo can't be reached." }));
  expect(d).toHaveTextContent("Undo can't be reached. It stays open until you keep it or undo it. What was there before takes room on the site until then.");
  expect(document.body).not.toHaveTextContent(/You can undo it until|it is kept at/);
  press(d, "Check again");
  expect(calls("restore_continue")).toEqual([{ id: 3 }]);
});

test("before a restore of the database a person is asked to let imports and updates finish", async () => {
  const d = await ask();
  await within(d).findByText(/3 orders/);
  press(d, "Next");
  expect(d).toHaveTextContent(LET_FINISH);
});

test("the files alone need no waiting for imports", async () => {
  const d = await ask();
  fireEvent.click(await within(d).findByRole("radio", { name: /^Only the files/ }));
  press(d, "Next");
  expect(d).toHaveTextContent("After that you have 24 hours to undo it.");
  expect(d).not.toHaveTextContent(LET_FINISH);
});

test("nothing starts without the site's own name", async () => {
  const d = await ask();
  await within(d).findByText(/3 orders/);
  press(d, "Next");
  const go = within(d).getByRole("button", { name: "Restore Shop" });
  const name = within(d).getByRole("textbox", { name: "Type Shop to go on" });
  expect(go).toBeDisabled();
  fireEvent.change(name, { target: { value: "shop" } });
  fireEvent.submit(name.closest("form")!);
  expect(go).toBeDisabled();
  expect(calls("restore_start")).toEqual([]);
  fireEvent.change(name, { target: { value: "Shop" } });
  // Enter after the name isn't a press of the red button.
  fireEvent.submit(name.closest("form")!);
  expect(calls("restore_start")).toEqual([]);
  fireEvent.click(go);
  await waitFor(() => expect(calls("restore_start")).toEqual([{ id: 5, what: "everything", config: false, name: "Shop", byHand: false }]));
  await now([restore({ step: "look", busy: busy("look", { total: 0 }) })]);
  expect(await screen.findByRole("list", { name: "Steps" })).toBeInTheDocument();
});

test("a site that can't be restored says why and starts nothing", async () => {
  refuse.restore_look = "This site's plugin can't restore yet. Update WP Sites HQ on the site.";
  const d = await ask();
  expect(await within(d).findByRole("alert")).toHaveTextContent("can't restore yet");
  expect(within(d).getByRole("button", { name: "Next" })).toBeDisabled();
});

test("only a complete backup of a site that is here offers it", async () => {
  backups = [backup({ id: 1, state: "incomplete" }), backup({ id: 2, damaged: true }), backup({ id: 3, state: "failed" })];
  page();
  await screen.findByRole("dialog", { name: "Shop" });
  expect(screen.queryByRole("button", { name: /^Restore the backup/ })).toBeNull();
});

test("while one is open nothing else of the site can be pressed", async () => {
  restores = [restore({ state: "ready", step: "check" })];
  page();
  const d = await screen.findByRole("dialog", { name: "Shop" });
  await within(d).findByText(/wait until the restore is finished/);
  expect(within(d).getByRole("button", { name: /^Restore the backup/ })).toBeDisabled();
  expect(within(d).getByRole("button", { name: /^Delete the backup/ })).toBeDisabled();
  expect(within(d).getByRole("button", { name: "Back up now" })).toBeDisabled();
});

test("the site runs normally until the switch, and only then can't it be stopped", async () => {
  const d = await strip(restore({ busy: busy("send") }));
  expect(within(d).getByRole("status")).toHaveTextContent("Your site is still running normally.");
  press(d, "Stop");
  expect(calls("restore_stop")).toEqual([{ id: 3 }]);
  await now([restore({ step: "switch", busy: busy("switch") })]);
  expect(within(d).getByRole("status")).toHaveTextContent("Visitors see a short maintenance page.");
  expect(within(d).queryByRole("button", { name: "Stop" })).toBeNull();
});

test.each([
  ["send", "Discard", "restore_discard"],
  ["switch", "Put everything back", "restore_undo"],
] as const)("stopped in %s: Continue or %s", async (step, other, cmd) => {
  const d = await strip(restore({ step, state: "stopped", message: "WP Sites HQ was closed." }));
  expect(d).toHaveTextContent("WP Sites HQ was closed.");
  press(d, "Continue");
  press(d, other);
  expect(calls("restore_continue")).toEqual([{ id: 3 }]);
  // Pressed once: the other way waits for the answer.
  expect(calls(cmd)).toEqual([]);
  await now([restore({ step, state: "running", busy: busy(step) })]);
  await now([restore({ step, state: "stopped" })]);
  press(d, other);
  expect(calls(cmd)).toEqual([{ id: 3 }]);
});

test("Undo names what is lost, Keep it asks once more, and each says how it ended", async () => {
  answers.restore_undo_look = { gained: { ...GAINED, posts: 1, media: 1, changed: 1, comments: 0, orders: 2 }, since: 77 };
  answers.restore_undo_files = ["the plugin shop", "files in uploads"];
  const ready = restore({ step: "check", state: "ready", switched_at: NOW });
  const d = await strip(ready);
  press(d, "Undo the restore");
  expect(await within(d).findByText("New or changed since the restore, and gone for good: 2 orders, 1 new post or page, 1 new media file and 1 changed post, page or media file.")).toBeInTheDocument();
  expect(await within(d).findByText("Changed since the restore, and left as it is now: the plugin shop, files in uploads.")).toBeInTheDocument();
  expect(calls("restore_undo_files")).toEqual([{ id: 3, since: 77 }]);
  expect(d).toHaveTextContent(UNCOUNTED);
  expect(calls("restore_undo")).toEqual([]);
  press(d, "Back");
  press(d, "Keep it");
  expect(calls("restore_keep")).toEqual([]);
  press(d, "Keep the restored site");
  expect(calls("restore_keep")).toEqual([{ id: 3 }]);
  await now([{ ...ready, state: "kept", ended_at: NOW }]);
  expect(await screen.findByText("Shop stays as it was restored.")).toBeInTheDocument();
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("Undo can be pressed at once, and what is known comes in part by part", async () => {
  let count!: (v: unknown) => void, files!: (v: unknown) => void;
  answers.restore_undo_look = new Promise((ok) => (count = ok));
  answers.restore_undo_files = new Promise((ok) => (files = ok));
  const ready = restore({ step: "check", state: "ready" });
  const d = await strip(ready);
  press(d, "Undo the restore");
  const undo = within(d).getByRole("button", { name: "Undo the restore" });
  const said = () => within(d).getAllByRole("status").map((e) => e.textContent);
  expect(undo).toBeEnabled();
  const regions = within(d).getAllByRole("status");
  expect(said()).toEqual(["Still counting what is new since the restore. You can undo without waiting: what is new is lost then.", ""]);
  await act(async () => count({ gained: { ...GAINED, comments: 0 }, since: 77 }));
  expect(said()).toEqual(["New or changed since the restore, and gone for good: 3 orders.", "Still looking for files that changed since the restore. Undo leaves those as they are."]);
  await act(async () => files([]));
  expect(said()[1]).toBe("No other files changed since the restore.");
  // Which is not all: these are not looked for.
  expect(d).toHaveTextContent("What was added since to a folder that the restore brought back goes with that folder.");
  // Each part changes in a place that was there before, and nobody is moved.
  expect(within(d).getAllByRole("status")).toEqual(regions);
  expect(within(d).getByRole("button", { name: "Back" })).toHaveFocus();
  fireEvent.click(undo);
  expect(calls("restore_undo")).toEqual([{ id: 3 }]);
});

test("the look before an undo ends with the undo, with Back and with the dialog", async () => {
  answers.restore_undo_look = new Promise(() => {});
  const d = await strip(restore({ step: "check", state: "ready" }));
  const ended = () => calls("restore_undo_look_stop").length;
  press(d, "Undo the restore");
  press(d, "Back");
  expect(ended()).toBe(1);
  press(d, "Undo the restore");
  press(d, "Undo the restore");
  expect([ended(), calls("restore_undo").length]).toEqual([2, 1]);
  expect(calls("restore_undo_files")).toEqual([]);
  // It couldn't be begun, so the question stands again.
  await now([restore({ step: "undo", state: "running", busy: busy("undo") })]);
  await now([restore({ step: "check", state: "ready" })]);
  press(d, "Undo the restore");
  fireEvent.click(within(d).getAllByRole("button", { name: "Close" })[0]);
  expect(ended()).toBe(3);
});

test("a restored site that is still being checked can be undone", async () => {
  answers.restore_undo_look = { gained: { ...GAINED, comments: 0 }, since: 77 };
  answers.restore_undo_files = [];
  const d = await strip(restore({ step: "check", busy: busy("check", { total: 0 }) }));
  press(d, "Undo the restore");
  expect(d).toHaveTextContent("still being checked. You can undo without waiting");
  expect(calls("restore_undo_look")).toEqual([]);
  // The check is over: the question stays, and now the site can be asked.
  await now([restore({ step: "check", state: "ready" })]);
  expect(await within(d).findByText(/gone for good: 3 orders/)).toBeInTheDocument();
  press(d, "Undo the restore");
  expect(calls("restore_undo")).toEqual([{ id: 3 }]);
});

test("what couldn't be counted is said, not hidden", async () => {
  refuse.restore_undo_look = "The site didn't answer.";
  const d = await strip(restore({ step: "check", state: "ready" }));
  press(d, "Undo the restore");
  expect(await within(d).findByText(/couldn’t count what is new/)).toBeInTheDocument();
});

test("an object cache that wasn't cleared is a warning, and pages kept elsewhere are not", async () => {
  const ready = restore({ step: "check", state: "ready", cache: "failed", switched_at: NOW });
  const d = await strip(ready);
  const says = /people who were removed may still get in.*Clear the object cache in the site's caching plugin, or ask your host to\./;
  expect(within(d).getByText(says).closest(".callout")).toHaveClass("warning");
  expect(within(d).getByText(/a CDN keeps copies of pages/).closest(".callout")).toBeNull();
  await now([{ ...ready, state: "undone", ended_at: NOW }]);
  const toast = await screen.findByText(/^Shop is back as it was before the restore\./);
  expect(toast).toHaveTextContent(says);
  expect(toast).toHaveTextContent(/a CDN keeps copies of pages/);

  const of = (over: Partial<Restore>) => restoreSaid({ ...ready, ...over });
  expect(of({ state: "kept" })).toMatchObject({ tone: "warning", detail: expect.stringMatching(says) });
  for (const cache of ["", "cleared", "nothing"] as const) {
    expect(of({ cache })).toMatchObject({ tone: "ok", detail: expect.not.stringMatching(says) });
    expect(of({ cache, state: "kept" })).toMatchObject({ tone: "ok", detail: "" });
    expect(of({ cache, state: "undone" }).tone).toBe("ok");
  }
  // The database wasn't touched, so nobody comes back.
  expect(of({ what: "files" }).tone).toBe("ok");
});

test("one that fails says why, in its dialog or else as a message", async () => {
  const d = await strip(restore({ busy: busy("look") }));
  await now([restore({ state: "failed", ended_at: NOW, message: "The site's disk is full. Nothing was changed on the site." })]);
  expect(within(d).getByRole("alert")).toHaveTextContent("Shop wasn't restored. The site's disk is full.");
  expect(screen.getAllByText(/disk is full/)).toHaveLength(1);
  fireEvent.click(within(d).getAllByRole("button", { name: "Close" }).pop()!);
  await now([restore({ id: 4, busy: busy("look") })]);
  await now([restore({ id: 4, state: "failed", ended_at: NOW, message: "The site can't write to its own folders." })]);
  expect(await screen.findByText(/can't write to its own folders/)).toBeInTheDocument();
});

test("ended ones from before the start are not said again", async () => {
  restores = [restore({ state: "failed", ended_at: NOW - 50, message: "Old." })];
  render(<RestoreStrip />);
  await waitFor(() => expect(calls("restore_list")).toHaveLength(1));
  expect(screen.queryByText(/Old\./)).toBeNull();
});

test("words", () => {
  expect(gainedWords({ ...GAINED, posts: 1, comments: 2, orders: null, users: 1 })).toBe("2 comments, 1 new post or page and 1 user");
  expect(gainedWords({ ...GAINED, posts: 2, media: 1, changed: 1, users: 2 })).toBe("3 orders, 12 comments, 2 new posts or pages, 1 new media file, 2 users and 1 changed post, page or media file");
  expect(gainedWords({ ...GAINED, comments: 0, orders: 0, media: 2, changed: 4 })).toBe("2 new media files and 4 changed posts, pages or media files");
  expect(gainedWords({ ...GAINED, comments: 0, orders: 0 })).toBe("");
  expect(until(new Date(2027, 0, 5, 14, 10).getTime() / 1000, new Date(2027, 0, 4, 15))).toBe("14:10 tomorrow");
  for (const step of ["begin", "look", "compare", "send", "load"] as const) expect(restoreSaid(restore({ step, state: "stopped" })).detail).toContain("The site is as it was");
  expect(restoreSaid(restore({ step: "undo", state: "stopped" })).tone).toBe("danger");
});
