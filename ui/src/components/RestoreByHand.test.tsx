// SPDX-License-Identifier: GPL-3.0-or-later
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import type { HandLook, Restore } from "../api";
import { LET_FINISH, restoreSaid } from "../backups";
import { Backups } from "../screens/Backups";
import { site } from "../test-fixtures";
import { RestoreStrip } from "./Restore";

const listeners: Record<string, (() => void)[]> = {};
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn((e: string, f: () => void) => ((listeners[e] ??= []).push(f), Promise.resolve(() => {}))) }));
const mockInvoke = vi.mocked(invoke);

const NOW = Math.floor(Date.now() / 1000);
const FILE = "wpshq-restore-0123456789abcdef0123456789abcdef.php";
const HAND = { base: "https://shop.test/wp", config_up: false, file: FILE, path: `/home/you/Downloads/${FILE}`, database: null };
const waits = (what: Restore["waits"], over: Partial<Restore> = {}): Restore => ({
  id: 3, backup_id: 5, backup_at: NOW - 60, site_id: 1, site_name: "Shop", site_url: "https://shop.test", what: "everything", step: "begin", state: "waiting", until: NOW + 86000, started_at: NOW,
  switched_at: null, ended_at: null, well: true, reach: true, message: "", waits: what, hand: HAND, cache: "cleared", left_out: null, open_folders: [], signed_out: true, busy: null, ...over,
});
const DB = { name: "shop", host: "localhost", user: "shop", opens: true, tables: 12, why: "" };
const FOUND: HandLook = {
  site: DB, backup: DB, typed: null, database: { which: "site", name: "shop", host: "localhost", user: "shop", config: "keep", agreed: false }, error: "", tables: 12,
  gained: { posts: 0, media: 0, changed: 0, comments: 12, orders: 3, users: 0, admins: [] }, admins: ["old-agency"], outside: [], others: [], files_only: "", left_out: null,
};
const LOOK = { backup_id: 5, site_name: "Shop", at: NOW - 60, files: 10, tables: 3, gained: null, returning: [], files_only: "", left_out: null, network: 0, by_hand: true, reason: "The site answered with HTTP 500.", sign_in: false, older: false, clock: 0 };
const BACKUP = {
  id: 5, site_id: 1, site_name: "Shop", site_url: "https://shop.test", folder: "shop", why: "you", state: "complete", files: 10, tables: 3, rows: 40, bytes: 2048, new_bytes: 1024,
  started_at: NOW - 60, ended_at: NOW - 30, checked_at: NOW - 30, damaged: false, keep: false, odd_clock: false, notes: [], message: "", leave_out: { types: [], folders: [] },
};

let restores: Restore[];
let answers: Record<string, unknown>;
beforeEach(() => {
  restores = [];
  answers = { restore_look: LOOK, restore_hand_look: FOUND, restore_start: 3 };
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = answers[cmd];
    if (a !== undefined) return typeof a === "function" ? a(args) : a;
    if (cmd === "restore_list") return restores;
    if (cmd === "backups_list")
      return { folder: "/b", ready: true, can_choose: false, free: 5e9, has_key: true, key_saved_at: 1, backups: [BACKUP], busy: [], plans: [], keep: { days: 7, weeks: 4, months: 3, updates: 7 }, first: "day", leave_out: { types: [".zip"], folders: [] }, leave_out_of: {}, zip_hints: {}, message: "", used: {} };
    return null;
  });
});
afterEach(() => mockInvoke.mockReset());
const calls = (cmd: string) => mockInvoke.mock.calls.filter((c) => c[0] === cmd).map((c) => c[1]);
const now = (r: Restore[]) => act(async () => ((restores = r), listeners["backups-changed"].forEach((f) => f())));
const press = (el: HTMLElement, name: string) => fireEvent.click(within(el).getByRole("button", { name }));
const strip = async (r: Restore) => {
  restores = [r];
  render(<RestoreStrip />);
  fireEvent.click(await screen.findByRole("button", { name: "Open the restore of Shop" }));
  return screen.findByRole("dialog", { name: "Restore Shop" });
};
const ask = async (sites = [site({ id: 1, name: "Shop", url: "https://shop.test" })]) => {
  render(<Backups sites={sites} open={1} onAdd={() => {}} />);
  fireEvent.click(await screen.findByRole("button", { name: /^Restore the backup/ }));
  const d = await screen.findByRole("dialog", { name: "Restore Shop" });
  await within(d).findByText(/can’t ask the site/);
  return d;
};

test("a site that can't be asked says why, and is begun by hand with its name", async () => {
  const d = await ask();
  expect(d).toHaveTextContent("The site answered with HTTP 500.");
  // Nothing was counted, so no number is claimed either.
  expect(d).not.toHaveTextContent(/will be gone|couldn't count/);
  press(d, "Next");
  fireEvent.change(within(d).getByRole("textbox"), { target: { value: "Shop" } });
  press(d, "Next");
  await waitFor(() => expect(calls("restore_start")).toEqual([{ id: 5, what: "everything", config: false, name: "Shop", byHand: true }]));
});

test("a sign-in that is lost is offered first, and the file second", async () => {
  answers.restore_look = { ...LOOK, sign_in: true };
  const asked = vi.fn();
  window.addEventListener("wpshq:sign-in-again", asked);
  const d = await ask();
  expect(within(d).getByRole("button", { name: "Restore with a file" })).toBeEnabled();
  press(d, "Sign in again");
  expect(asked).toHaveBeenCalledOnce();
  expect(calls("restore_start")).toEqual([]);
});

test("an older backup can't be restored this way, and points to the guide", async () => {
  answers.restore_look = { ...LOOK, older: true };
  const d = await ask();
  expect(d).toHaveTextContent("made by an older plugin");
  expect(within(d).queryByRole("button", { name: "Next" })).toBeNull();
  press(d, "How to restore by hand");
  expect(calls("link_open")).toEqual([{ url: expect.stringMatching(/docs\/restore-by-hand\.md$/) }]);
});

test.each([
  [3 * 3600, "3 hours ahead", "earlier"],
  [-3700, "about an hour behind", "later"],
])("a server's clock that is off by %i seconds is said before the file is made", async (clock, how, ends) => {
  answers.restore_look = { ...LOOK, clock };
  const d = await ask();
  expect(d).toHaveTextContent(`clock is ${how}`);
  expect(d).toHaveTextContent(`it ends ${ends} than`);
});

test("the file is saved, named with its folder and its address, and only then uploaded", async () => {
  const d = await strip(waits("upload", { hand: { ...HAND, file: "", path: "" } }));
  expect(within(d).getByRole("button", { name: "I uploaded it" })).toBeDisabled();
  press(d, "Save the file");
  expect(calls("restore_save_file")).toEqual([{ id: 3 }]);
  await now([waits("upload")]);
  expect(d).toHaveTextContent(`${FILE} is in /home/you/Downloads.`);
  expect(d).toHaveTextContent(`https://shop.test/wp/${FILE}`);
  expect(d).toHaveTextContent("a folder of its own on this site: wp.");
  expect(d).toHaveTextContent("the one where wp-config.php is, or was");
  press(d, "I uploaded it");
  expect(calls("restore_uploaded")).toEqual([{ id: 3 }]);
});

test("where wp-config.php is a folder up, the folder is named by what else is in it", async () => {
  const d = await strip(waits("upload", { hand: { ...HAND, config_up: true } }));
  expect(d).toHaveTextContent("It isn’t the folder wp-config.php is in, but the one in it with wp-admin and wp-includes");
});

test("why it can't go on is read out, and nothing is lost by it", async () => {
  const d = await strip(waits("upload", { message: "The file isn't at the site yet." }));
  expect(within(d).getByRole("alert")).toHaveTextContent("isn't at the site yet");
  expect(within(d).getByRole("button", { name: "I uploaded it" })).toBeEnabled();
  expect(within(d).getByRole("button", { name: "Discard" })).toBeEnabled();
});

test("what the file found is shown before the button that restores works, and the button names that database", async () => {
  const d = await strip(waits("confirm"));
  expect(await within(d).findByText("shop")).toBeInTheDocument();
  expect(d).toHaveTextContent("3 orders and 12 comments");
  expect(d).toHaveTextContent("Administrators again after this: old-agency.");
  expect(d).toHaveTextContent("Everybody signs in again, passwords for apps too, and WP Sites HQ as well.");
  expect(d).toHaveTextContent(LET_FINISH);
  expect(d).not.toHaveTextContent(/A wp-config\.php is put/);
  // Whoever is typing another login doesn't mean this one.
  press(d, "Use another database");
  expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeDisabled();
  press(d, "Back");
  press(d, "Restore Shop");
  expect(calls("restore_confirm")).toEqual([{ id: 3, database: "shop", host: "localhost" }]);
});

test("nothing is chosen between two databases before a person does it", async () => {
  const two = { ...FOUND, site: { ...DB, name: "tmp_x", host: "203.0.113.9", tables: 0 } };
  answers.restore_hand_look = ({ which }: { which: string | null }) => (which === "backup" ? { ...two, database: { ...FOUND.database!, which: "backup" } } : { ...two, database: null });
  const d = await strip(waits("confirm"));
  const own = await within(d).findByRole("radio", { name: /^shop on localhost/ });
  expect(own).not.toBeChecked();
  expect(within(d).getByRole("radio", { name: /^tmp_x on 203\.0\.113\.9/ })).not.toBeChecked();
  expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeDisabled();
  fireEvent.click(own);
  await waitFor(() => expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeEnabled());
  expect(calls("restore_hand_look").pop()).toEqual({ id: 3, which: "backup", typed: null });
  // Another one is asked about: until its answer is there, neither can be agreed to.
  answers.restore_hand_look = () => new Promise(() => {});
  fireEvent.click(within(d).getByRole("radio", { name: /^tmp_x on/ }));
  expect(await within(d).findByText("Asking the database")).toBeInTheDocument();
  expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeDisabled();
});

test("a login that has to be typed goes to the core once and is in no other call", async () => {
  const none = { ...DB, opens: false, tables: 0, why: "Access denied for user shop." };
  answers.restore_hand_look = ({ typed }: { typed: { name: string } | null }) =>
    typed ? { ...FOUND, site: null, backup: none, typed: { ...DB, name: typed.name }, tables: 0, gained: null, database: { ...FOUND.database!, which: "typed", name: typed.name, config: "changed" } } : { ...FOUND, site: null, backup: none, database: null, tables: 0, gained: null };
  const d = await strip(waits("confirm"));
  expect(await within(d).findByRole("alert")).toHaveTextContent("The wp-config.php of the backup: Access denied for user shop.");
  const type = (label: string, value: string) => fireEvent.change(within(d).getByLabelText(label), { target: { value } });
  type("Database name", "fresh");
  type("Password", "s3cret");
  press(d, "Try this login");
  expect(await within(d).findByText("You typed its login in.")).toBeInTheDocument();
  expect(d).toHaveTextContent("A wp-config.php is put on the site. It is the one of the backup, with this login in it.");
  expect(d).toHaveTextContent("There are no tables of the site in this database, so nothing in it is lost.");
  press(d, "Restore Shop");
  expect(calls("restore_hand_look").pop()).toEqual({ id: 3, which: "typed", typed: { name: "fresh", user: "shop", password: "s3cret", host: "localhost" } });
  expect(calls("restore_confirm")).toEqual([{ id: 3, database: "fresh", host: "localhost" }]);
  expect(mockInvoke.mock.calls.filter((c) => JSON.stringify(c).includes("s3cret"))).toHaveLength(1);
});

test("folders elsewhere, tables of others and a wp-config.php that takes its login from elsewhere are named", async () => {
  answers.restore_hand_look = { ...FOUND, outside: ["/srv/shared/media"], others: ["a", "b", "c", "d", "e", "f", "g"], database: { ...FOUND.database!, which: "backup", config: "elsewhere" } };
  const d = await strip(waits("confirm"));
  await within(d).findByText("/srv/shared/media");
  expect(d).toHaveTextContent("Tables that aren’t this site’s stay: a, b, c, d, e and 2 more.");
  expect(d).toHaveTextContent("it takes its login from somewhere else on the server");
});

test("a database that can't be restored leaves the button off", async () => {
  answers.restore_hand_look = { ...FOUND, files_only: "Tables of another program point into this site's: crm_orders." };
  const d = await strip(waits("confirm"));
  await within(d).findByText(/crm_orders/);
  expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeDisabled();
});

test("what the file can't tell can be asked again, and until then nothing is restored", async () => {
  answers.restore_hand_look = () => Promise.reject("The site didn't answer.");
  const d = await strip(waits("confirm"));
  expect(await within(d).findByRole("alert")).toHaveTextContent("The site didn't answer.");
  expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeDisabled();
  answers.restore_hand_look = FOUND;
  press(d, "Try again");
  await waitFor(() => expect(within(d).getByRole("button", { name: "Restore Shop" })).toBeEnabled());
});

test("the password is asked again after a restart, and a discard goes without it", async () => {
  const database = { ...FOUND.database!, which: "typed", agreed: true } as const;
  const d = await strip(waits("login", { step: "load", hand: { ...HAND, database } }));
  expect(within(d).getByRole("alert")).toHaveTextContent("Type it again to go on.");
  expect(within(d).getByRole("button", { name: "Continue" })).toBeDisabled();
  fireEvent.change(within(d).getByLabelText("Password of the database"), { target: { value: "s3cret" } });
  press(d, "Continue");
  expect(calls("restore_password")).toEqual([{ id: 3, password: "s3cret" }]);
  await now([waits("login", { step: "discard", hand: { ...HAND, database } })]);
  expect(d).toHaveTextContent("tables that begin with wpshqn_");
  press(d, "Discard without it");
  expect(calls("restore_discard")).toEqual([{ id: 3 }]);
});

test("after the switch the sign-in is offered in the same place, and keep and undo go without it", async () => {
  const ready = { step: "check", state: "ready", waits: "", switched_at: NOW } as const;
  const d = await strip(waits("", ready));
  expect(within(d).getByRole("button", { name: "Sign in again" })).toBeEnabled();
  expect(within(d).getByRole("button", { name: "Undo the restore" })).toBeEnabled();
  expect(within(d).getByRole("button", { name: "Keep it" })).toBeEnabled();
  await now([waits("", { ...ready, signed_out: false })]);
  expect(within(d).queryByRole("button", { name: "Sign in again" })).toBeNull();
});

test("one that waits is on the strip, and never says that visitors noticed nothing", async () => {
  for (const w of ["upload", "confirm", "login"] as const) expect(restoreSaid(waits(w))).toMatchObject({ tone: "warning", pct: null });
  expect(restoreSaid(waits("", { state: "stopped" })).detail).toBe("The site is as it was.");
});

test("a file that couldn't delete itself is named at the end", async () => {
  await strip(waits("", { step: "keep", state: "running" }));
  await now([waits("", { step: "keep", state: "kept", ended_at: NOW, message: `The file ${FILE} couldn't delete itself. Delete it from the site's folder.` })]);
  expect(await screen.findByText(new RegExp(`${FILE} couldn't delete itself`))).toBeInTheDocument();
});
