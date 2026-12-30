// SPDX-License-Identifier: GPL-3.0-or-later
import { act, render as draw, screen, fireEvent, within, waitFor } from "@testing-library/react";
import type { ReactElement, ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup, BackupBusy, Backups as All } from "../api";
import { backedUpFirst, between, bySite, keepWords, leftWords, onDisk, planWords, running, said, when } from "../backups";
import { JobSheet } from "../components/JobSheet";
import { HeadSlot } from "../components/ui";
import { choose, site } from "../test-fixtures";
import { Backups, took } from "./Backups";
import { Settings } from "./Settings";
import { Sites } from "./Sites";

const head = document.body.appendChild(document.createElement("div"));
const render = (ui: ReactElement) => draw(ui, { wrapper: ({ children }: { children: ReactNode }) => <HeadSlot.Provider value={head}>{children}</HeadSlot.Provider> });

const listeners: Record<string, (() => void)[]> = {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((e: string, f: () => void) => ((listeners[e] ??= []).push(f), Promise.resolve(() => {}))) }));
const mockInvoke = vi.mocked(invoke);

const NOW = Math.floor(Date.now() / 1000);
const A = site({ id: 1, name: "Shop", url: "https://shop.test" });
const B = site({ id: 2, name: "Blog", url: "https://blog.test" });
const BASIC = site({ id: 3, name: "Basic", url: "https://basic.test", mode: "basic" });
const backup = (over: Partial<Backup> = {}): Backup => ({
  id: 1, site_id: 1, site_name: "Shop", site_url: "https://shop.test", folder: "shop", why: "you", state: "complete", files: 10, tables: 3, rows: 40, bytes: 2048, new_bytes: 1024,
  started_at: NOW - 60, ended_at: NOW - 30, checked_at: NOW - 30, damaged: false, keep: false, odd_clock: false, notes: [], message: "", leave_out: { types: [], folders: [] }, ...over,
});
const busy = (over: Partial<BackupBusy> = {}): BackupBusy => ({ id: 9, site_id: 1, doing: "files", done: 42, total: 100, message: "", stopping: false, left: null, scheduled: false, ...over });
const base: All = { folder: "/home/anna/Backups", ready: true, can_choose: false, free: 5e9, has_key: true, key_saved_at: 1, backups: [], busy: [], looks: {}, plans: [], keep: { days: 7, weeks: 4, months: 3, updates: 7 }, first: "day", leave_out: { types: [".zip"], folders: [] }, leave_out_of: {}, zip_hints: {}, message: "", used: {} };

const LISTED = { leave_out: base.leave_out, left: { files: 0, bytes: 0, by: [] }, goes_on: false, biggest: [], zips: 0, zip_bytes: 0 };

let data: All;
let refuse: Record<string, string>;
let answers: Record<string, unknown>;
const KEY = "DEMO-0000-1111";
beforeEach(() => {
  data = base;
  refuse = {};
  answers = {};
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    if (refuse[cmd]) throw refuse[cmd];
    if (cmd in answers) return answers[cmd];
    if (cmd === "backups_list") return data;
    if (cmd === "backups_of") return { backups: data.backups.filter((b) => b.site_id === (args as { id: number }).id), used: data.used };
    if (cmd === "backup_look") return { files: 10, bytes: 2048, tables: 3, least: 120, most: 700, slow: false, big: false, left_out: [{ level: "info", title: "Caches", why: "Made again.", names: ["wp-content/cache"], more: 0 }], free: 5e9, ...LISTED };
    if (cmd === "backup_recovery_key") return KEY;
    if (cmd === "site_remove" || cmd === "site_remove_with_backups") return { signed_out: true, message: "Removed." };
    if (cmd === "inventory_list" || cmd === "rules_list") return [];
    return null;
  });
});
afterEach(() => mockInvoke.mockReset());
const calls = (cmd: string) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const page = (over: Partial<Parameters<typeof Backups>[0]> = {}) => render(<Backups sites={[A, B, BASIC]} onAdd={() => {}} {...over} />);
const row = async (name: string) => (await screen.findByText(name)).closest("tr")!;

test("a backup that isn't whole never reads as one that is", () => {
  const good = backup({ id: 1, started_at: NOW - 90000 });
  expect(said(backup(), [backup()])).toMatchObject({ tone: "ok", word: "Checked" });
  expect(said(backup({ notes: [{ level: "miss", title: "Links to other places", why: "", names: ["x"], more: 0 }] }), []).word).toBe("Complete, with a note");
  const bad = said(backup({ state: "incomplete", notes: [{ level: "bad", title: "Tables that kept changing", why: "", names: ["a", "b", "c"], more: 4 }] }), []);
  expect(bad).toEqual({ tone: "danger", word: "Not complete", detail: "Tables that kept changing: a, b and 5 more." });
  expect(said(backup({ damaged: true }), []).word).toBe("Not complete");
  // A check that never ran isn't one that passed.
  expect(said(backup({ message: "The disk is away." }), [])).toMatchObject({ tone: "warning", word: "Not checked" });
  const failed = said(backup({ id: 2, state: "failed", message: "The disk is full." }), [backup({ id: 2, state: "failed" }), good]);
  expect(failed.detail).toBe(`The disk is full. The backup from ${when(good.started_at)} is still good.`);
  // The last good one is only named when there is one: a damaged one doesn't count.
  expect(said(backup({ id: 2, state: "failed", message: "Full." }), [{ ...good, damaged: true }]).detail).toBe("Full.");
  expect(said(backup({ state: "stopped" }), []).word).toBe("Stopped");
});

test("read back says only what was read back, and when", () => {
  const ended_at = NOW - 86400;
  expect(said(backup({ ended_at, checked_at: ended_at }), [])).toEqual({ tone: "ok", word: "Checked", detail: `All of it read back ${when(ended_at)}.` });
  expect(said(backup({ ended_at, checked_at: NOW }), []).word).toBe("Checked");
  const before = ended_at - 9 * 86400;
  expect(said(backup({ ended_at, checked_at: before }), [])).toEqual({ tone: "ok", word: "Complete", detail: `Its new part was read back ${when(ended_at)}, the older parts ${when(before)}.` });
  // Taken over from another computer.
  expect(said(backup({ ended_at, checked_at: null }), [])).toEqual({ tone: "info", word: "Complete", detail: "Not read back on this computer yet. Choose Check to do that." });
});

test("what's in a backup says the same of it", async () => {
  data = { ...base, backups: [backup({ id: 3 }), backup({ id: 2, checked_at: NOW - 9 * 86400 }), backup({ id: 1, checked_at: null })] };
  page();
  fireEvent.click(within(await row("Shop")).getByRole("button", { name: "Open the backups of Shop" }));
  for (const b of await screen.findAllByRole("button", { name: /^What’s in it/ })) fireEvent.click(b);
  const said = screen.getAllByText("Read back").map((t) => t.nextElementSibling!.textContent);
  expect(said).toEqual([`All of it ${when(NOW - 30)}`, `New part ${when(NOW - 30)}, older parts ${when(NOW - 9 * 86400)}`, "Not on this computer yet"]);
});

test("what runs says how far it is, and why it waits", () => {
  expect(running(busy())).toEqual({ word: "Running 42%", detail: "Copying files", pct: 42 });
  // Never 100% while it still runs.
  expect(running(busy({ done: 100 })).pct).toBe(99);
  expect(running(busy({ doing: "check" })).word).toBe("Checking 42%");
  expect(running(busy({ message: "Another job runs on this site." }))).toMatchObject({ word: "Waiting", detail: "Another job runs on this site." });
  expect(running(busy({ stopping: true })).word).toBe("Stopping");
  expect(running(busy({ doing: "list", done: 1200, total: 0 }))).toMatchObject({ word: "Running", detail: "Listing the files: 1,200 so far", pct: null });
});

test("a guess is a range, and never promises less than was measured", () => {
  const H = 3600;
  // The site that was said to take 50 minutes and took 2 h 7 min.
  expect(between(1.28 * H, 3.3 * H)).toBe("About 1 to 3 hours");
  expect(between(40 * 60, 2.2 * H)).toBe("About 45 minutes to 2 hours");
  expect(between(4 * 60, 11 * 60)).toBe("About 5 to 10 minutes");
  expect(between(1100, 1250)).toBe("About 20 minutes");
  expect(between(3, 40)).toBe("Up to 1 minute");
  expect(between(0, 290)).toBe("Up to 5 minutes");
  expect(between(12 * H, 40 * H)).toBe("About 12 hours to 2 days");
});

test("what is still to do, in time, and which part it is", () => {
  expect([30, 200, 2350, 3700, 5400, 7500].map(leftWords)).toEqual(["less than a minute left", "a few minutes left", "about 40 minutes left", "about 1 hour left", "about an hour and a half left", "about 2 hours left"]);
  expect(running(busy({ left: 2350 })).detail).toBe("Copying files, about 40 minutes left");
  expect(running(busy({ doing: "again", total: 0, left: 200 })).detail).toBe("Copying files that changed meanwhile, a few minutes left");
  // The percentage starts over at the end, so it says so.
  expect(running(busy({ doing: "save", left: 200 }))).toEqual({ word: "Reading back 42%", detail: "The last part: reading it back from the disk, a few minutes left", pct: 42 });
  expect(running(busy({ total: 30 * 1024 ** 3 })).detail).toBe("Copying files. This is a big site.");
  // While it waits the time stands still.
  expect(running(busy({ left: 2350, message: "This computer is offline." })).detail).toBe("This computer is offline.");
});

test("a first backup doesn't wait for the look at the site", async () => {
  let found: (l: unknown) => void = () => {};
  const usual = mockInvoke.getMockImplementation()!;
  mockInvoke.mockImplementation(async (cmd, args) => (cmd === "backup_look" ? new Promise((ok) => (found = ok)) : usual(cmd, args)));
  data = { ...base, backups: [backup({ id: 2, site_id: 2, site_name: "Blog", site_url: "https://blog.test", folder: "blog" })], looks: { 1: 10_151 } };
  page();
  fireEvent.click(within(await row("Shop")).getByRole("button", { name: "Back up now: Shop" }));
  const dialog = await screen.findByRole("dialog");
  expect(await within(dialog).findByText("Listing the files: 10,151 so far")).toBeInTheDocument();
  expect(within(dialog).getByRole("button", { name: "Start the backup" })).toBeEnabled();
  const stop = within(dialog).getByRole("button", { name: "Stop looking" });
  stop.focus();
  fireEvent.click(stop);
  expect(calls("backup_look_stop")).toEqual([{ id: 1 }]);
  expect(within(dialog).getByText("You stopped the look at this site.")).toBeInTheDocument();
  // The same button, so the focus is where it was.
  expect(within(dialog).getByRole("button", { name: "Look again" })).toHaveFocus();
  fireEvent.click(within(dialog).getByRole("button", { name: "Look again" }));
  await waitFor(() => expect(calls("backup_look")).toHaveLength(2));
  await act(async () => found({ files: 10, bytes: 2048, tables: 3, least: 120, most: 700, slow: false, big: false, left_out: [], free: 5e9, ...LISTED }));
  expect(within(dialog).getByText("About 2 to 10 minutes")).toBeInTheDocument();
  expect(dialog).toContainElement(document.activeElement as HTMLElement);
  fireEvent.click(within(dialog).getByRole("button", { name: "Start the backup" }));
  await waitFor(() => expect(calls("backup_start")).toEqual([{ id: 1 }]));
});

test("dates and times in words", () => {
  const now = new Date(2026, 9, 30, 12, 0);
  const at = (d: number, h: number) => new Date(2026, 9, d, h, 5).getTime() / 1000;
  expect(when(at(30, 2), now)).toBe("today at 02:05");
  expect(when(at(29, 23), now)).toBe("yesterday at 23:05");
  expect(when(at(27, 2), now)).toBe("Tuesday at 02:05");
  expect(when(at(20, 2), now)).toMatch(/20 Oct 2026, 02:05/);
  expect([took(20), took(60), took(200), took(7200)]).toEqual(["less than a minute", "1 minute", "3 minutes", "about 2 hours"]);
});

test("removed sites keep their rows, and a folder is counted once", () => {
  const all = { ...base, backups: [backup(), backup({ id: 2 }), backup({ id: 3, site_id: null, site_name: "Gone", site_url: "https://gone.test", folder: "gone" })], used: { shop: 5, gone: 7 } };
  expect(bySite([A], all, true).map((r) => [r.name, r.all.length, r.site?.id ?? null])).toEqual([["Shop", 2, 1], ["Gone", 1, null]]);
  expect(bySite([A], all, false)).toHaveLength(1);
  expect(onDisk(all.backups, all)).toBe(12);
});

test("no backups yet: the first one asks which site, says where, starts, and hands over the key", async () => {
  data = { ...base, has_key: false, key_saved_at: null, can_choose: true };
  page();
  fireEvent.click(await screen.findByRole("button", { name: "Back up a site" }));
  const dialog = await screen.findByRole("dialog");
  // Only sites that can be backed up are offered, and nothing is asked of a site until one is picked.
  expect(calls("backup_look")).toEqual([]);
  expect(within(dialog).getByRole("button", { name: "Next" })).toBeDisabled();
  choose(within(dialog).getByRole("combobox", { name: "Site" }), "1");
  await within(dialog).findByText("Caches");
  expect(calls("backup_look")).toEqual([{ id: 1 }]);
  fireEvent.click(within(dialog).getByRole("button", { name: "Next" }));
  expect(within(dialog).getByText("/home/anna/Backups")).toBeInTheDocument();
  fireEvent.click(within(dialog).getByRole("button", { name: "Choose another folder" }));
  expect(calls("backup_choose_folder")).toHaveLength(1);
  fireEvent.click(within(dialog).getByRole("button", { name: "Start the backup" }));
  await within(dialog).findByRole("group", { name: "Recovery key" });
  expect(calls("backup_start")).toEqual([{ id: 1 }]);
  const done = within(dialog).getByRole("button", { name: "Done" });
  expect(done).toBeDisabled();
  expect(calls("backup_key_saved")).toEqual([]);
  fireEvent.click(within(dialog).getByRole("checkbox", { name: "I saved it somewhere outside this computer" }));
  fireEvent.click(done);
  await waitFor(() => expect(calls("backup_key_saved")).toHaveLength(1));
});

test("the key is copied only by a click", async () => {
  const writeText = vi.fn(() => Promise.resolve());
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText } }));
  try {
    data = { ...base, key_saved_at: null, backups: [backup()] };
    page();
    expect(await screen.findByText(/If this computer is lost, only the recovery key opens your backups/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Save the recovery key" }));
    await screen.findByRole("group", { name: "Recovery key" });
    expect(writeText).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Copy the key" }));
    expect(writeText).toHaveBeenCalledWith(KEY);
    // Closed without the box: it is still not saved.
    fireEvent.click(within(screen.getByRole("dialog")).getAllByRole("button", { name: "Close" }).at(-1)!);
    expect(calls("backup_key_saved")).toEqual([]);
  } finally {
    vi.unstubAllGlobals();
  }
});

test("each row says its state, and a second backup starts without questions", async () => {
  data = { ...base, backups: [backup(), backup({ id: 2, site_id: 2, site_name: "Blog", site_url: "https://blog.test", folder: "blog", state: "failed", message: "The disk is full." })] };
  page();
  expect(within(await row("Shop")).getByText("Checked")).toBeInTheDocument();
  expect(within(await row("Blog")).getByText("The disk is full.")).toBeInTheDocument();
  expect(within(await row("Basic")).getByText("Backups need the WP Sites HQ plugin on the site.")).toBeInTheDocument();
  expect(within(await row("Basic")).queryByRole("button")).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Back up now: Shop" }));
  fireEvent.click(screen.getByRole("button", { name: "Try again: Blog" }));
  expect(calls("backup_start")).toEqual([{ id: 1 }, { id: 2 }]);
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a folder that isn't there stops starting, not looking", async () => {
  data = { ...base, ready: false, free: null, backups: [backup()] };
  page();
  expect(await screen.findByRole("alert")).toHaveTextContent("The backup folder isn’t there: /home/anna/Backups. Connect the disk or choose another folder. Nothing was deleted.");
  expect(screen.getByRole("button", { name: "Back up now: Shop" })).toBeDisabled();
  expect(screen.getByRole("button", { name: "Open the backups of Shop" })).toBeEnabled();
});

test("offline is said once, over the table", async () => {
  data = { ...base, backups: [backup()], busy: [busy({ message: "This computer is offline. Backups go on when it's back." })] };
  page();
  expect((await screen.findByText("This computer is offline.")).closest("[role=status]")).toHaveTextContent("This computer is offline. Backups go on when it’s back.");
  fireEvent.click(screen.getByRole("button", { name: "Stop backing up Shop" }));
  expect(calls("backup_stop")).toEqual([{ id: 9 }]);
});

test("one site: what is in a backup, check it, and delete it after a second yes", async () => {
  data = { ...base, backups: [backup({ notes: [{ level: "miss", title: "Links to other places", why: "Not followed.", names: ["wp-content/x"], more: 12 }] }), backup({ id: 2, started_at: NOW - 90000 })] };
  page({ open: 1 });
  const dialog = await screen.findByRole("dialog", { name: "Shop" });
  fireEvent.click(within(dialog).getAllByRole("button", { name: /^What’s in it/ })[0]);
  expect(within(dialog).getByText("3 tables, 40 rows")).toBeInTheDocument();
  expect(within(dialog).getByText("wp-content/x and 12 more")).toBeInTheDocument();
  fireEvent.click(within(dialog).getAllByRole("button", { name: /^Check the backup/ })[1]);
  expect(calls("backup_check")).toEqual([{ id: 2 }]);
  fireEvent.click(within(dialog).getAllByRole("button", { name: /^Delete the backup/ })[0]);
  expect(calls("backup_delete")).toEqual([]);
  expect(within(dialog).getByRole("alertdialog")).toHaveTextContent("Your other backups of this site stay whole. It is the newest complete one.");
  fireEvent.click(within(dialog).getByRole("button", { name: "Delete this backup" }));
  await waitFor(() => expect(calls("backup_delete")).toEqual([{ id: 1 }]));
});

test("loading, and an error with a way on", async () => {
  refuse.backups_list = "The database is busy.";
  page();
  expect(await screen.findByText("The database is busy.")).toBeInTheDocument();
  refuse = {};
  data = { ...base, backups: [backup()] };
  fireEvent.click(screen.getByRole("button", { name: "Try again" }));
  expect(await screen.findByText("Shop")).toBeInTheDocument();
});

test("removing a site keeps its backups unless the box says otherwise", async () => {
  data = { ...base, backups: [backup(), backup({ id: 2, started_at: NOW - 90000 })], used: { shop: 3 * 1024 ** 3 } };
  const onBackups = vi.fn();
  render(<Sites sites={[A]} groups={[]} focusId={1} setFocusId={() => {}} onAdd={() => {}} onSignInAgain={() => {}} onBackups={onBackups} />);
  fireEvent.click(await screen.findByRole("button", { name: "Open its backups" }));
  expect(onBackups).toHaveBeenCalledWith(A);
  fireEvent.click(screen.getByRole("button", { name: "Remove from WP Sites HQ" }));
  const ask = screen.getByRole("alertdialog", { name: "Remove Shop" });
  expect(ask).toHaveTextContent("Its 2 backups (3 GB) stay on this computer.");
  const box = within(ask).getByRole("checkbox", { name: "Delete them too" });
  expect(box).not.toBeChecked();
  fireEvent.click(box);
  fireEvent.click(within(ask).getByRole("button", { name: "Remove Shop" }));
  await waitFor(() => expect(calls("site_remove_with_backups")).toEqual([{ id: 1 }]));
  expect(calls("site_remove")).toEqual([]);
});

test("Settings shows the folder, and moving it asks first once there are backups", async () => {
  data = { ...base, backups: [backup()] };
  render(<Settings theme="light" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={() => {}} onCheck={() => {}} />);
  expect(await screen.findByText("/home/anna/Backups")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Choose another folder" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Move to another folder" }));
  expect(calls("backup_choose_folder")).toEqual([]);
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Cancel" }));
  expect(calls("backup_recovery_key")).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: /Show the recovery key/ }));
  expect(await screen.findByRole("group", { name: "Recovery key" })).toHaveTextContent("DEMO00001111");
});

const settings = () => render(<Settings theme="light" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={() => {}} onCheck={() => {}} />);

test("which sites are backed up before an update", () => {
  const all = (over: Partial<All>): All => ({ ...base, ...over });
  const old = backup({ started_at: NOW - 90000 });
  const ids = (b: All, first: "day" | "always" | "never") => backedUpFirst([A, B, BASIC], b, first).map((s) => s.id);
  // Only a complete one of the last 24 hours will do, and a site nobody backs up isn't started by itself.
  expect(ids(all({ backups: [backup()] }), "day")).toEqual([]);
  expect(ids(all({ backups: [old] }), "day")).toEqual([1]);
  expect(ids(all({ backups: [backup({ state: "incomplete" }), old] }), "day")).toEqual([1]);
  expect(ids(all({ backups: [backup({ damaged: true })] }), "day")).toEqual([1]);
  expect(ids(all({ plans: [{ site_id: 2, every: "day", hour: 2, weekday: 1, next: null }] }), "day")).toEqual([2]);
  expect(ids(all({ backups: [backup()] }), "always")).toEqual([1, 2]);
  expect(ids(all({ backups: [old] }), "never")).toEqual([]);
});

test("a schedule and what is kept, in words", () => {
  expect(planWords(undefined)).toBe("Off");
  expect(planWords({ every: "day", hour: 2, weekday: 1 })).toBe("Every day at 02:00");
  expect(planWords({ every: "week", hour: 14, weekday: 7 })).toBe("Sundays at 14:00");
  expect(keepWords({ days: 7, weeks: 4, months: 1, updates: 7 })).toBe("All of the last 7 days, then one a week for 4 weeks and one a month for 1 month");
  expect(keepWords({ days: 1, weeks: 0, months: 3, updates: 7 })).toBe("All of the last 1 day, then one a month for 3 months");
});

test("a schedule that would delete some says how many, and nothing is saved before the yes", async () => {
  data = { ...base, backups: [backup(), backup({ id: 2, started_at: NOW - 90000 })] };
  answers.backups_to_go = 4;
  page({ open: 1 });
  const dialog = await screen.findByRole("dialog", { name: "Shop" });
  expect(within(dialog).getByRole("button", { name: "Save the schedule" })).toBeDisabled();
  choose(within(dialog).getByRole("combobox", { name: "Back up by itself" }), "week");
  choose(within(dialog).getByRole("combobox", { name: "On" }), "5");
  choose(within(dialog).getByRole("combobox", { name: "At" }), "23");
  fireEvent.click(within(dialog).getByRole("button", { name: "Save the schedule" }));
  const ask = await within(dialog).findByRole("alertdialog");
  expect(ask).toHaveTextContent("4 backups will be deleted.");
  expect(within(ask).getByRole("button", { name: "Change nothing" })).toHaveFocus();
  expect(calls("backup_plan")).toEqual([]);
  fireEvent.click(within(ask).getByRole("button", { name: "Save, and delete these 4" }));
  await waitFor(() => expect(calls("backup_plan")).toEqual([{ id: 1, plan: { every: "week", hour: 23, weekday: 5 }, agreed: 4 }]));
});

test("Keep is switched on and off", async () => {
  data = { ...base, backups: [backup(), backup({ id: 2, keep: true, started_at: NOW - 90000 })] };
  page({ open: 1 });
  const keep = within(await screen.findByRole("dialog", { name: "Shop" })).getAllByRole("button", { name: /^Keep the backup/ });
  expect(keep.map((b) => b.getAttribute("aria-pressed"))).toEqual(["false", "true"]);
  keep.forEach((b) => fireEvent.click(b));
  expect(calls("backup_keep")).toEqual([{ id: 1, on: true }, { id: 2, on: false }]);
});

test("a move that failed says why", async () => {
  data = { ...base, backups: [backup()], message: "The new folder has no room left." };
  page();
  expect(await screen.findByRole("alert")).toHaveTextContent("The backups weren’t moved. The new folder has no room left.");
});

test("while the backups move nothing else starts", async () => {
  data = { ...base, backups: [backup()], busy: [busy({ id: 0, site_id: null, doing: "move" })] };
  page({ open: 1 });
  expect(await screen.findByText("Moving")).toBeInTheDocument();
  for (const b of screen.getAllByRole("button", { name: /^Back up now/, hidden: true })) expect(b).toBeDisabled();
  expect(within(screen.getByRole("dialog")).getByRole("button", { name: /^Delete the backup/ })).toBeDisabled();
});

test("Settings: fewer to keep is asked about, more is not", async () => {
  data = { ...base, backups: [backup()] };
  answers.backups_to_go = 23;
  settings();
  const days = await screen.findByRole("spinbutton", { name: /^Every backup of the last/ });
  fireEvent.change(days, { target: { value: "2" } });
  fireEvent.click(screen.getByRole("button", { name: "Save the numbers" }));
  const ask = await screen.findByRole("alertdialog");
  expect(ask).toHaveTextContent("23 backups will be deleted.");
  fireEvent.click(within(ask).getByRole("button", { name: "Change nothing" }));
  expect(calls("backups_keep")).toEqual([]);
  fireEvent.change(days, { target: { value: "0" } });
  expect(screen.getByRole("button", { name: "Save the numbers" })).toBeDisabled();
  answers.backups_to_go = 0;
  fireEvent.change(days, { target: { value: "9" } });
  fireEvent.click(screen.getByRole("button", { name: "Save the numbers" }));
  await waitFor(() => expect(calls("backups_keep")).toEqual([{ keep: { ...base.keep, days: 9 }, agreed: 0 }]));
});

test("another computer's folder: a wrong key changes nothing, the right one shows it, and only a click takes over", async () => {
  data = { ...base, backups: [] };
  const at = { folder: "/media/old", unreadable: 0, mine: false };
  answers.backup_folder_open = { ...at, sites: [{ name: "Cafe", url: "https://cafe.test", opens: false, backups: [] }] };
  settings();
  fireEvent.click(await screen.findByRole("button", { name: /Open a backup folder/ }));
  const dialog = await screen.findByRole("dialog", { name: "Open a backup folder" });
  expect(await within(dialog).findByText("Needs its key")).toBeInTheDocument();
  expect(within(dialog).queryByRole("button", { name: "Use this folder here" })).toBeNull();
  refuse.backup_folder_open = "This key doesn't open these backups. Compare it with what you saved.";
  fireEvent.change(within(dialog).getByRole("textbox", { name: "Recovery key" }), { target: { value: "ABCD" } });
  fireEvent.click(within(dialog).getByRole("button", { name: "Open with this key" }));
  expect(await within(dialog).findByRole("alert")).toHaveTextContent("Compare it with what you saved.");
  refuse = {};
  answers.backup_folder_open = { ...at, sites: [
    { name: "Cafe", url: "https://cafe.test", opens: true, backups: [{ started_at: NOW - 90000, complete: true, bytes: 2048 }] },
    { name: "Shop", url: "https://shop.test", opens: false, backups: [] },
  ] };
  fireEvent.click(within(dialog).getByRole("button", { name: "Open with this key" }));
  // Which sites open and which don't.
  expect(await within(dialog).findByRole("list", { name: "Sites the key opens" })).toHaveTextContent("Cafe1 backup");
  expect(within(dialog).getByRole("list", { name: "Sites made with another key" })).toHaveTextContent("Shop");
  expect(calls("backup_folder_take")).toEqual([]);
  fireEvent.click(within(dialog).getByRole("button", { name: "Use this folder here" }));
  await waitFor(() => expect(calls("backup_folder_take")).toHaveLength(1));
});

test("an update says who is backed up first, sends the choice, and runs without one only after a second yes", async () => {
  data = { ...base, backups: [backup({ started_at: NOW - 90000 })] };
  const action = { do: "update_plugin" as const, plugin: "a/a.php" };
  const item = { id: 1, site_id: 1, site_name: "Shop", action, label: "Update A", from_version: "1", to_version: "2", state: "skipped", message: "Not run: the backup before it failed. The disk is full.", no_backup: true };
  answers.job_start = answers.job_get = { id: 5, title: "Updates", created_at: NOW, finished_at: NOW, proposed_by: "human", agent_app: null, confirmed_at: NOW, declined_at: null, expired: false, items: [item] };
  const rows = [{ change: { site_id: 1, action }, label: "Update A", site: "Shop", from: "1", to: "2" }];
  render(<JobSheet state={{ title: "Updates", rows, start: "confirm" }} sites={[A]} onClose={() => {}} />);
  expect(await screen.findByText("Shop is backed up first. If that fails, it isn't updated.")).toBeInTheDocument();
  choose(screen.getByRole("combobox", { name: "Back up first" }), "always");
  fireEvent.click(screen.getByRole("button", { name: /^(Run|Update|Confirm)/ }));
  await waitFor(() => expect(calls("job_start")).toEqual([{ title: "Updates", changes: [{ site_id: 1, action }], backup: "always" }]));
  fireEvent.click(await screen.findByRole("button", { name: "Run without a backup" }));
  expect(calls("job_start")).toHaveLength(1);
  fireEvent.click(within(await screen.findByRole("dialog", { name: "Run without a backup?" })).getByRole("button", { name: "Run without a backup" }));
  await waitFor(() => expect(calls("job_start")[1]).toMatchObject({ backup: "never" }));
});

test("a site's panel names what its last backup lacks, and nothing of one that is whole", async () => {
  const panel = async (over: Partial<Backup>) => {
    data = { ...base, backups: [backup(over)] };
    const drawn = render(<Sites sites={[A]} groups={[]} focusId={1} setFocusId={() => {}} onAdd={() => {}} onSignInAgain={() => {}} onBackups={() => {}} />);
    const said = (await screen.findByText("Last backup")).nextElementSibling!;
    // With 300 sites every site's backups are 9000: the panel asks for its own.
    expect(calls("backups_of")).toContainEqual({ id: 1 });
    expect(calls("backups_list")).toEqual([]);
    await waitFor(() => expect(said).toHaveTextContent(when(NOW - 60)));
    const text = said.textContent;
    drawn.unmount();
    return text;
  };
  expect(await panel({})).toBe(when(NOW - 60));
  expect(await panel({ checked_at: NOW - 9 * 86400 })).toBe(when(NOW - 60));
  expect(await panel({ checked_at: null })).toBe(`${when(NOW - 60)}. Complete`);
  expect(await panel({ damaged: true })).toBe(`${when(NOW - 60)}. Not complete`);
});
