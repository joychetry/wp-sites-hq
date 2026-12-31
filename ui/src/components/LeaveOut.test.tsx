// SPDX-License-Identifier: GPL-3.0-or-later
// What backups leave out: the lists, what is said before and after a backup, and what a restore doesn't bring back.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Backup, BackupLook, Backups as All, LeaveOut as Lists, LeftOut, Restore } from "../api";
import { folderName, goneWords, notWhole, openWords, restoreSaid, said } from "../backups";
import { site } from "../test-fixtures";
import { Backups } from "../screens/Backups";
import { BackupLine } from "./JobSheet";
import { LeaveOut, NotBack } from "./LeaveOut";
import { RestoreStrip } from "./Restore";

const listeners: (() => void)[] = [];
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((e: string, f: () => void) => (e === "backups-changed" && listeners.push(f), Promise.resolve(() => {}))) }));
const mockInvoke = vi.mocked(invoke);

const NOW = Math.floor(Date.now() / 1000);
const SHOP = site({ id: 1, name: "Shop", url: "https://shop.test" });
const backup = (over: Partial<Backup> = {}): Backup => ({
  id: 5, site_id: 1, site_name: "Shop", site_url: "https://shop.test", folder: "shop", why: "you", state: "complete", files: 10, tables: 3, rows: 40, bytes: 2048, new_bytes: 1024,
  started_at: NOW - 60, ended_at: NOW - 30, checked_at: NOW - 30, damaged: false, keep: false, odd_clock: false, notes: [], message: "", leave_out: { types: [".zip"], folders: [] }, ...over,
});
const base: All = { folder: "/b", ready: true, can_choose: false, free: 5e9, has_key: true, key_saved_at: 1, backups: [], busy: [], looks: {}, plans: [], keep: { days: 7, weeks: 4, months: 3, updates: 7 }, first: "day", leave_out: { types: [".zip"], folders: [] }, leave_out_of: {}, zip_hints: {}, message: "", used: {} };
const LOOK: BackupLook = { files: 10, bytes: 2048, tables: 3, least: 120, most: 700, slow: false, big: false, left_out: [], free: 5e9, leave_out: base.leave_out, left: { files: 312, bytes: 3 * 2 ** 30, by: [{ entry: ".zip", name: ".zip", files: 312, bytes: 3 * 2 ** 30 }] }, goes_on: false, biggest: [], zips: 14, zip_bytes: 2 ** 30 };

let restores: Restore[] = [];
let data: All;
let look: () => BackupLook;
let refuse: Record<string, string>;
const changed = () => act(async () => listeners.forEach((f) => f()));
beforeEach(() => {
  data = base;
  look = () => LOOK;
  refuse = {};
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = args as { id: number; lists: Lists | null; from: number };
    if (refuse[cmd]) throw refuse[cmd];
    if (cmd === "backups_list") return data;
    if (cmd === "backup_look" || cmd === "backup_look_again") return look();
    if (cmd === "backups_leave_out") return (data = { ...data, leave_out: clean(a.lists!) }).leave_out;
    if (cmd === "backup_leave_out") {
      const { [a.id]: _, ...rest } = data.leave_out_of;
      data = { ...data, leave_out_of: a.lists ? { ...rest, [a.id]: clean(a.lists) } : rest };
      return data.leave_out_of[a.id] ?? data.leave_out;
    }
    if (cmd === "backup_zips_said") data = { ...data, zip_hints: { ...data.zip_hints, [a.id]: { files: 0, bytes: 0 } } };
    if (cmd === "backup_big_folders") return { started_at: NOW - 60, folders: ["one", "two", "three"].filter((f) => !data.leave_out_of[1]?.folders.includes(f)).map((entry) => ({ entry, name: entry, files: 3, bytes: 5000 })) };
    if (cmd === "restore_list") return restores;
    if (cmd === "backup_left") return { total: 130, files: Array.from({ length: Math.min(100, 130 - a.from) }, (_, i) => ({ path: `<b>${a.from + i}</b>.zip`, bytes: 1024 })) };
    if (cmd === "backup_left_save") return true;
    return null;
  });
});
afterEach(() => ((restores = []), mockInvoke.mockReset(), (listeners.length = 0)));
/** Each once, in one way of writing, in order: as the core keeps them. */
const clean = (l: Lists): Lists => ({ types: [...new Set(l.types.map((t) => `.${t.trim().toLowerCase().replace(/^\*?\./, "")}`))].sort(), folders: [...new Set(l.folders.map((f) => f.trim()))].sort() });
const calls = (cmd: string) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const add = async (name: string, text: string) => {
  const box = screen.getByRole("textbox", { name });
  fireEvent.change(box, { target: { value: text } });
  await act(async () => void fireEvent.submit(box.closest("form")!));
  return box;
};

test("a type is added with Enter as the core keeps it, and one that is there already does no harm", async () => {
  render(<LeaveOut data={data} />);
  const box = await add("A file type to leave out", "MP4");
  expect(calls("backups_leave_out")).toEqual([{ lists: { types: [".zip", "MP4"], folders: [] } }]);
  expect(screen.getByText("Added .mp4.")).toBeInTheDocument();
  expect(box).toHaveValue("");
  expect(box).toHaveFocus();
  await add("A file type to leave out", "*.mp4");
  expect(screen.getByText("That is on the list already.")).toBeInTheDocument();
  expect(within(screen.getByRole("list", { name: "File types left out" })).getAllByRole("listitem").map((l) => l.textContent)).toEqual([".mp4×", ".zip×"]);
});

test("a refusal stands beside its own box in the core's words, and what was typed stays", async () => {
  refuse.backups_leave_out = "A site can't run without its plugins, so backups always have that folder.";
  render(<LeaveOut data={data} />);
  const box = await add("A folder to leave out", "wp-content/plugins");
  expect(box).toHaveValue("wp-content/plugins");
  expect(box).toBeInvalid();
  expect(box).toHaveAccessibleDescription(refuse.backups_leave_out);
  expect(screen.getByRole("textbox", { name: "A file type to leave out" })).toBeValid();
  fireEvent.change(box, { target: { value: "wp-content/plugins/x" } });
  expect(box).toBeValid();
});

test("after one is taken off, the focus goes to the one in its place, and to the box after the last", async () => {
  data = { ...base, leave_out: { types: [], folders: ["a", "b", "c"] } };
  render(<LeaveOut data={data} />);
  const off = async (name: string) => act(async () => void fireEvent.click(screen.getByRole("button", { name: `Take ${name} off the list` })));
  await off("b");
  expect(screen.getByRole("button", { name: "Take c off the list" })).toHaveFocus();
  await off("c");
  expect(screen.getByRole("button", { name: "Take a off the list" })).toHaveFocus();
  await off("a");
  expect(screen.getByRole("textbox", { name: "A folder to leave out" })).toHaveFocus();
  expect(screen.getByText("No folder is left out.")).toBeInTheDocument();
});

test("a site goes by the lists of all sites until it gets its own, and back", async () => {
  const Live = () => {
    const [d, set] = useState(data);
    listeners.push(() => set(data));
    return <LeaveOut data={d} site={SHOP} />;
  };
  render(<Live />);
  expect(screen.getByText("Same as for all sites.")).toBeInTheDocument();
  expect(screen.queryByRole("textbox")).toBeNull();
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Give this site its own lists" })));
  await changed();
  // They begin as what counted until now.
  expect(calls("backup_leave_out")).toEqual([{ id: 1, lists: base.leave_out }]);
  expect(screen.getByRole("textbox", { name: "A file type to leave out" })).toHaveFocus();
  await add("A folder to leave out", "old");
  expect(calls("backups_leave_out")).toEqual([]);
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Use the lists for all sites" })));
  expect(calls("backup_leave_out").at(-1)).toEqual({ id: 1, lists: null });
  expect(screen.getByRole("button", { name: "Give this site its own lists" })).toHaveFocus();
  // What was typed for it isn't lost by one press.
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Undo" })));
  expect(calls("backup_leave_out").at(-1)).toEqual({ id: 1, lists: { types: [".zip"], folders: ["old"] } });
});

test("a folder without which a backup isn't whole says so, whatever it is called", () => {
  expect(notWhole("wp-content/uploads")).toContain("isn't a full copy of the site");
  expect(notWhole("wp-content/plugins/shop")).toContain("belongs to a plugin");
  expect(notWhole("wp-content/mu-plugins/shop")).toContain("belongs to a plugin");
  expect(notWhole(`b64:${btoa("wp-content/themes/caf\xe9")}`)).toContain("belongs to a theme");
  for (const fine of ["wp-content/uploads/old", "wp-content/uploads-old", "shop", ".zip"]) expect(notWhole(fine)).toBe("");
  // Not UTF-8, and one that would turn the words after it around.
  expect(folderName(`b64:${btoa("caf\xe9")}`)).toBe("caf\ufffd");
  expect(folderName("a\u202egpj.exe\n")).toBe("a gpj.exe ");
  expect(folderName("b64:%%")).toBe("b64:%%");
});

const open = async () => {
  fireEvent.click(await screen.findByRole("button", { name: /^(Back up now|Back up a site)/ }));
  return screen.findByRole("dialog");
};
const FIRST = { ...base, backups: [backup({ id: 2, site_id: 2, site_url: "https://blog.test" })] };

test("before the first backup: what stays out, and a change is answered from the listing that was made", async () => {
  data = FIRST;
  const big = (entry: string) => ({ entry, name: entry, files: 3, bytes: 5000 });
  look = () => {
    const out = data.leave_out_of[1]?.folders ?? [];
    return { ...LOOK, leave_out: data.leave_out_of[1] ?? data.leave_out, files: out.length ? 7 : 10, biggest: ["wp-content/uploads", "one", "two"].filter((f) => !out.includes(f)).map(big) };
  };
  render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  const dialog = await open();
  expect(await within(dialog).findByText("Left out by your lists: 312 files, 3 GB")).toBeInTheDocument();
  await act(async () => void fireEvent.click(within(dialog).getByRole("button", { name: "Leave out one" })));
  await waitFor(() => expect(within(dialog).queryByRole("button", { name: "Leave out one" })).toBeNull());
  // For this site only, and without asking it again.
  expect(calls("backup_leave_out")).toEqual([{ id: 1, lists: { types: [".zip"], folders: ["one"] } }]);
  expect([calls("backup_look").length, calls("backup_look_again").length]).toEqual([1, 1]);
  expect(within(dialog).getByText("Files").nextElementSibling).toHaveTextContent("7");
  expect(within(dialog).getByRole("button", { name: "Leave out two" })).toHaveFocus();
  // A look that is too old is made again, and what was changed counts.
  refuse.backup_look_again = "That look at the site is too old. Look at it again.";
  await act(async () => void fireEvent.click(within(dialog).getByRole("button", { name: "Leave out two" })));
  await waitFor(() => expect(calls("backup_look")).toHaveLength(2));
  expect(calls("backup_leave_out").at(-1)).toEqual({ id: 1, lists: { types: [".zip"], folders: ["one", "two"] } });
});

test("one that goes on with an unfinished backup can't be given other lists, and says why", async () => {
  data = FIRST;
  look = () => ({ ...LOOK, goes_on: true, biggest: [{ entry: "one", name: "one", files: 1, bytes: 1 }] });
  render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  const dialog = await open();
  expect(await within(dialog).findByText(/goes on with it, and with the lists it began with/)).toBeInTheDocument();
  expect(within(dialog).queryByRole("button", { name: /Change the lists|^Leave out/ })).toBeNull();
  expect(within(dialog).queryByRole("switch")).toBeNull();
});

const HINT = /\.zip files in the uploads/;
test(".zip files in the uploads are named before the first backup, and count as said only when a person saw it", async () => {
  data = FIRST;
  render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  const dialog = await open();
  const zips = await within(dialog).findByRole("switch", { name: /^Take .zip files/ });
  expect(within(dialog).getByText(HINT)).toHaveTextContent("14 .zip files in the uploads (1 GB) aren’t in the backup.");
  expect(calls("backup_zips_said")).toEqual([]);
  await act(async () => void fireEvent.click(zips));
  expect(calls("backup_leave_out")).toEqual([{ id: 1, lists: { types: [], folders: [] } }]);
  await changed();
  expect(within(dialog).getByText(HINT)).toHaveTextContent("are in the backup.");
  // Back to what counts for all sites, not to lists of its own that say the same.
  await act(async () => void fireEvent.click(within(dialog).getByRole("switch")));
  expect(calls("backup_leave_out").at(-1)).toEqual({ id: 1, lists: null });
  await act(async () => void fireEvent.click(within(dialog).getByRole("button", { name: "Start the backup" })));
  expect(calls("backup_zips_said")).toEqual([{ id: 1 }]);
});

test("who didn't wait for the look isn't counted as told, and who was told isn't told again", async () => {
  data = FIRST;
  const usual = mockInvoke.getMockImplementation()!;
  mockInvoke.mockImplementation(async (cmd, args) => (cmd === "backup_look" ? new Promise(() => {}) : usual(cmd, args)));
  const { unmount } = render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  const unread = await open();
  await act(async () => void fireEvent.click(within(unread).getByRole("button", { name: "Start the backup" })));
  expect(calls("backup_start")).toHaveLength(1);
  expect(calls("backup_zips_said")).toEqual([]);
  unmount();
  mockInvoke.mockImplementation(usual);
  data = { ...FIRST, zip_hints: { 1: { files: 0, bytes: 0 } } };
  render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  const dialog = await open();
  await within(dialog).findByText(/^Left out by your lists/);
  expect(within(dialog).queryByText(HINT)).toBeNull();
});

test("the finished first backup says it once instead", async () => {
  data = { ...base, backups: [backup()], zip_hints: { 1: { files: 14, bytes: 2 ** 30 } } };
  const { unmount } = render(<Backups sites={[SHOP]} open={1} onAdd={() => {}} />);
  expect(await screen.findByText(HINT)).toBeInTheDocument();
  await waitFor(() => expect(calls("backup_zips_said")).toEqual([{ id: 1 }]));
  await changed();
  // It stays while this is open, and its switch works.
  await act(async () => void fireEvent.click(screen.getByRole("switch", { name: /^Take .zip files/ })));
  expect(screen.getByText("The next backup has them.", { exact: false })).toBeInTheDocument();
  unmount();
  render(<Backups sites={[SHOP]} open={1} onAdd={() => {}} />);
  await screen.findByRole("region", { name: "Leave out" });
  expect(screen.queryByText(HINT)).toBeNull();
});

test("what's in a backup names what its lists left out, a hundred at a time, and as a file", async () => {
  const notes: Backup["notes"] = [{ level: "miss", title: "Left out by your lists: 130 files, 130 KB", why: "They can't come back.", names: [".zip: 120 files, 120 KB", "old, older: 10 files, 10 KB"], more: 0 }];
  data = { ...base, backups: [backup({ notes }), backup({ id: 4, state: "stopped", leave_out: { types: [], folders: [] } })] };
  render(<Backups sites={[SHOP]} open={1} onAdd={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: /^What’s in it/ }));
  expect(screen.getByText("old, older: 10 files, 10 KB").closest("li")!.parentElement!.children).toHaveLength(2);
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Show the names" })));
  const files = screen.getByRole("region", { name: "Files the lists left out" });
  // Markup in a name is a name.
  expect(within(files).getByText("<b>99</b>.zip")).toBeInTheDocument();
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Show 30 more" })));
  expect(calls("backup_left")).toEqual([{ id: 5, from: 0, gone: false }, { id: 5, from: 100, gone: false }]);
  expect(within(files).getAllByRole("listitem")).toHaveLength(130);
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save the names" })));
  expect(calls("backup_left_save")).toEqual([{ id: 5, gone: false }]);
  // The stopped one has other lists than count now.
  expect(screen.getByText(/isn’t finished goes on with the lists it began with/)).toBeInTheDocument();
  expect(said(backup({ notes }), []).word).toBe("Complete, with a note");
});

const LEFT: LeftOut = { files: 312, bytes: 2 ** 30, gone: null, gone_bytes: null };
test("a restore says what stays, and how many won't come back", () => {
  expect(goneWords({ ...LEFT, gone: 0, gone_bytes: 0 }, "")).toBe("All of them are still on the site and stay where they are.");
  expect(goneWords({ ...LEFT, gone: 14, gone_bytes: 2048 }, "")).toBe("14 of them (2 KB) aren't on the site any more and won't come back. The others stay where they are.");
  expect(goneWords({ ...LEFT, gone: 1, gone_bytes: 2048 }, "")).toContain("1 of them (2 KB) isn't on the site any more");
  expect(goneWords({ ...LEFT, gone: 312, gone_bytes: 2 ** 30 }, "")).toBe("None of them is on the site any more, so none will come back.");
  expect(goneWords(LEFT, "Later.")).toBe("Those that are still on the site stay where they are. The others won't come back. Later.");
  expect(goneWords({ ...LEFT, files: 1, gone: 1 }, "")).toBe("It isn't on the site any more, so it won't come back.");
  expect(goneWords({ ...LEFT, files: 1, gone: 0 }, "")).toBe("It is still on the site and stays where it is.");
  const { container } = render(<NotBack left={null} backup={5} late="" />);
  expect(container).toBeEmptyDOMElement();
});

test("the names before a restore are of those that won't come back, or of all when that isn't known", async () => {
  for (const gone of [14, null, 0]) {
    const { unmount } = render(<NotBack left={{ ...LEFT, gone, gone_bytes: gone && 2048 }} backup={5} late="" />);
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Show the names" })));
    screen.getByRole("region", { name: gone ? "Files that aren’t on the site any more" : "Files the lists left out" });
    await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Save the names" })));
    unmount();
  }
  expect(calls("backup_left").map((c) => (c as { gone: boolean }).gone)).toEqual([true, false, false]);
  expect(calls("backup_left_save").map((c) => (c as { gone: boolean }).gone)).toEqual([true, false, false]);
});

test("the result of a restore says how many didn't come back, and which folders may be open now", () => {
  const r = { site_name: "Shop", state: "ready", step: "check", what: "files", well: true, until: NOW + 3600, message: "", cache: "", left_out: { ...LEFT, gone: 14, gone_bytes: 2048 }, open_folders: [], busy: null } as unknown as Restore;
  expect(restoreSaid(r).detail).toContain("14 files (2 KB) didn't come back");
  expect(restoreSaid(r).tone).toBe("ok");
  expect(restoreSaid({ ...r, left_out: { ...LEFT, gone: 0 } }).detail).not.toContain("come back");
  expect(restoreSaid({ ...r, left_out: null }).detail).not.toContain("come back");
  for (const state of ["ready", "kept"] as const) {
    const s = restoreSaid({ ...r, state, open_folders: ["a", "b", "c", "d"] });
    expect(s.tone).toBe("warning");
    expect(s.detail).toContain("Files in 4 folders may be open to everybody now.");
  }
});

test("where backups are counted, one with a note isn't passed off as one without", async () => {
  const notes: Backup["notes"] = [{ level: "miss", title: "Left out by your lists: 1 file, 1 KB", why: "", names: [".zip: 1 file, 1 KB"], more: 0 }];
  data = { ...base, backups: [backup({ notes })] };
  const line = (d: All, on = [SHOP]) => render(<BackupLine on={on} data={d} first="day" setFirst={() => {}} />);
  const { unmount } = line(data);
  expect(screen.getByText("Shop has a complete backup of the last 24 hours, with a note.")).toBeInTheDocument();
  unmount();
  const { unmount: gone } = line({ ...base, backups: [backup()] });
  expect(screen.getByText("Shop has a complete backup of the last 24 hours.")).toBeInTheDocument();
  gone();
  render(<Backups sites={[SHOP]} onAdd={() => {}} />);
  expect(await screen.findByText(/1 backup has a note\./)).toBeInTheDocument();
});

test("one folder that may be open, two, and many", () => {
  expect(openWords([])).toBe("");
  expect(openWords(["a"])).toBe("Files in \u2068a\u2069 may be open to everybody now.");
  expect(openWords(["a", "b"])).toBe("Files in \u2068a\u2069 and \u2068b\u2069 may be open to everybody now.");
  expect(openWords(["a", "b", "c"])).toBe("Files in \u2068a\u2069, \u2068b\u2069 and \u2068c\u2069 may be open to everybody now.");
  expect(openWords([..."abcdefg"])).toContain("\u2068c\u2069 and 4 more may be");
});

const OPEN = { id: 3, site_id: 1, site_name: "Shop", backup_id: 5, backup_at: NOW - 60, what: "everything", state: "ready", step: "check", well: true, until: NOW + 3600, message: "", cache: "", left_out: null, open_folders: [..."abcdefg"], ended_at: null, busy: null } as unknown as Restore;
test("folders that may be open: what to do and every name, also after the restore was kept", async () => {
  restores = [OPEN];
  render(<RestoreStrip />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the restore of Shop" }));
  const sheet = screen.getByRole("dialog");
  // True for a file the app doesn't know, and for any in a folder that is in the backup.
  expect(within(sheet).getByText(/because the backup doesn’t have it/)).toBeInTheDocument();
  expect(within(sheet).getByText(/Save the settings of the plugin that made a folder once more/)).toBeInTheDocument();
  expect(screen.getByText(/Files in 7 folders may be open to everybody now/)).toBeInTheDocument();
  // Named once in it, not in the line on how it went too.
  expect(within(sheet).getAllByText(/may be open to everybody now/)).toHaveLength(1);
  fireEvent.click(within(sheet).getByRole("button", { name: "Show all 7 folders" }));
  expect(within(sheet).getByRole("region", { name: "Folders that may be open" })).toHaveTextContent("abcdefg");
  restores = [{ ...OPEN, state: "kept", ended_at: NOW }];
  await changed();
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  fireEvent.click(await screen.findByRole("button", { name: "What to do" }));
  fireEvent.click(within(screen.getByRole("dialog")).getByRole("button", { name: "Show all 7 folders" }));
  expect(screen.getByRole("region", { name: "Folders that may be open" })).toHaveTextContent("abcdefg");
});

test("a site with its own lists picks folders from its newest finished backup", async () => {
  data = { ...base, leave_out_of: { 1: { types: [], folders: [] } }, backups: [backup({ id: 6, state: "stopped" }), backup()] };
  const Live = () => {
    const [d, set] = useState(data);
    listeners.push(() => set(data));
    return <LeaveOut data={d} site={SHOP} />;
  };
  render(<Live />);
  const pick = screen.getByRole("button", { name: "Pick a folder" });
  // The list on the disk can be long: it is only read for somebody who asks.
  expect(calls("backup_big_folders")).toEqual([]);
  fireEvent.click(pick);
  const group = await screen.findByRole("group", { name: "Pick a folder" });
  expect(await within(group).findByText(/The biggest folders in the backup from (today|yesterday) at/)).toBeInTheDocument();
  await act(async () => void fireEvent.click(within(group).getByRole("button", { name: "Leave out two" })));
  expect(calls("backup_leave_out")).toEqual([{ id: 1, lists: { types: [], folders: ["two"] } }]);
  await waitFor(() => expect(within(group).queryByRole("button", { name: "Leave out two" })).toBeNull());
  expect(within(group).getByRole("button", { name: "Leave out three" })).toHaveFocus();
  // Off the list, it is offered again.
  await act(async () => void fireEvent.click(screen.getByRole("button", { name: "Take two off the list" })));
  expect(await within(group).findByRole("button", { name: "Leave out two" })).toBeInTheDocument();
  refuse.backup_big_folders = "The backup folder isn't there: /b.";
  fireEvent.click(pick);
  fireEvent.click(pick);
  expect(await screen.findByRole("alert")).toHaveTextContent("The backup folder isn't there: /b.");
});

test("there is nothing to pick from without own lists, a finished backup or its folder", () => {
  const own = { 1: { types: [], folders: [] } };
  const there = (over: Partial<All>, site: typeof SHOP | undefined = SHOP) => {
    const { unmount } = render(<LeaveOut data={{ ...base, backups: [backup()], leave_out_of: own, ...over }} site={site} />);
    const found = screen.queryByRole("button", { name: "Pick a folder" });
    unmount();
    return !!found;
  };
  expect(there({})).toBe(true);
  expect(there({ leave_out_of: {} })).toBe(false);
  expect(there({ backups: [backup({ state: "stopped" }), backup({ site_id: 2 })] })).toBe(false);
  expect(there({ ready: false })).toBe(false);
  const { container } = render(<LeaveOut data={{ ...base, backups: [backup()] }} />);
  expect(within(container).queryByRole("button", { name: "Pick a folder" })).toBeNull();
});
