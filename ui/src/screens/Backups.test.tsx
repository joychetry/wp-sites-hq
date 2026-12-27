// SPDX-License-Identifier: GPL-3.0-or-later
import { render as draw, screen, fireEvent, within, waitFor } from "@testing-library/react";
import type { ReactElement, ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup, BackupBusy, Backups as All } from "../api";
import { bySite, onDisk, running, said, when } from "../backups";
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
  started_at: NOW - 60, ended_at: NOW - 30, checked_at: NOW - 30, damaged: false, notes: [], message: "", ...over,
});
const busy = (over: Partial<BackupBusy> = {}): BackupBusy => ({ id: 9, site_id: 1, doing: "files", done: 42, total: 100, message: "", stopping: false, ...over });
const base: All = { folder: "/home/anna/Backups", ready: true, can_choose: false, free: 5e9, has_key: true, key_saved_at: 1, backups: [], busy: [], used: {} };

let data: All;
let refuse: Record<string, string>;
const KEY = "DEMO-0000-1111";
beforeEach(() => {
  data = base;
  refuse = {};
  mockInvoke.mockImplementation(async (cmd: string) => {
    if (refuse[cmd]) throw refuse[cmd];
    if (cmd === "backups_list") return data;
    if (cmd === "backup_look") return { files: 10, bytes: 2048, tables: 3, seconds: 200, slow: false, big: false, left_out: [{ level: "info", title: "Caches", why: "Made again.", names: ["wp-content/cache"], more: 0 }], free: 5e9 };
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

test("what runs says how far it is, and why it waits", () => {
  expect(running(busy())).toEqual({ word: "Running 42%", detail: "Copying files", pct: 42 });
  // Never 100% while it still runs.
  expect(running(busy({ done: 100 })).pct).toBe(99);
  expect(running(busy({ doing: "check" })).word).toBe("Checking 42%");
  expect(running(busy({ message: "Another job runs on this site." }))).toMatchObject({ word: "Waiting", detail: "Another job runs on this site." });
  expect(running(busy({ stopping: true })).word).toBe("Stopping");
  expect(running(busy({ doing: "list", done: 1200, total: 0 }))).toMatchObject({ word: "Running", detail: "Listing the files: 1,200 so far", pct: null });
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
  expect(within(dialog).getByText("Restoring comes with the next update.")).toBeInTheDocument();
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

test("Settings shows the folder, and offers another one only while it is empty", async () => {
  data = { ...base, backups: [backup()] };
  render(<Settings theme="light" setTheme={() => {}} density="comfortable" setDensity={() => {}} onReports={() => {}} onCheck={() => {}} />);
  expect(await screen.findByText("/home/anna/Backups")).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Choose another folder" })).toBeNull();
  expect(calls("backup_recovery_key")).toEqual([]);
  fireEvent.click(screen.getByRole("button", { name: /Show the recovery key/ }));
  expect(await screen.findByRole("group", { name: "Recovery key" })).toHaveTextContent("DEMO00001111");
});
