// SPDX-License-Identifier: GPL-3.0-or-later
// Pictures before and after updates: the review's switch, a line per site, the comparison and the Settings card.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { JobSheet } from "./JobSheet";
import { PictureSettings, takenLine } from "./Pictures";
import { NO_RULES } from "../demo";
import { site } from "../test-fixtures";
import type { Item, Job, Kept, PicturePage, SiteInventory, SitePictures } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => {
  cleanup();
  mockInvoke.mockReset();
});

const WOO = "woocommerce/woocommerce.php";
const NOW = Math.floor(new Date().setHours(14, 10, 0, 0) / 1000);
const A = site({ id: 1, name: "Alpha", capabilities: { operator: true, abilities: ["update-plugin", "rollback-plugin", "update-theme", "restore-previous-version"] } });
const B = site({ id: 2, name: "Beta", capabilities: A.capabilities });
const ROWS = [A, B].map((s) => ({ change: { site_id: s.id, action: { do: "update_plugin" as const, plugin: WOO } }, site: s.name, label: "Update WooCommerce", from: "2.3", to: "2.4" }));
const inv = (kept_version: string | null) => new Map([[1, { site_id: 1, fetched_at: NOW, inventory: { wordpress: "7.1.3", wordpress_update: null, plugins: [{ id: WOO, name: "WooCommerce", version: "2.4", active: true, auto_update: false, update: null, kept_version } as Item], themes: [], translations: 0, updates_known: true, needs_credentials: false } } as SiteInventory]]);
const page = (over: Partial<PicturePage> = {}): PicturePage => ({ id: 10, path: "/", looks: "same", note: "", areas: [], before: true, after: true, before_at: NOW, taken_at: NOW + 360, gone: "", ...over });
const box = { before: [0, 0, 80, 40], after: [0, 0, 80, 40] } as PicturePage["areas"][0];
const pics = (over: Partial<SitePictures> = {}): SitePictures => ({ site_id: 1, site_name: "Alpha", step: "done", looks: "same", pages: [page()], ...over });
const job = (over: Partial<Job> = {}): Job => ({
  id: 9, title: "Updates", created_at: NOW, finished_at: NOW, proposed_by: "human", agent_app: null, confirmed_at: NOW, declined_at: null, expired: false,
  items: ROWS.map((r, i) => ({ id: i + 1, site_id: r.change.site_id, site_name: r.site, action: r.change.action, label: r.label, from_version: "2.3", to_version: "2.4", state: "done" as const, message: "Updated." })),
  ...over,
});
const CHROME: Kept = { browser: { name: "Google Chrome", version: "143" }, bytes: 0 };

/** The core's answers by command; everything else is null. */
function core(answers: Record<string, unknown>) {
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = answers[cmd];
    return typeof a === "function" ? (a as (x: unknown) => unknown)(args) : (a ?? null);
  });
  return (cmd: string) => mockInvoke.mock.calls.filter(([c]) => c === cmd).map(([, args]) => args as Record<string, unknown>);
}
const data = (a: unknown) => `data:image/png;base64,${JSON.stringify(a).length}${(a as { after: boolean }).after ? "after" : "before"}`;
const open = (list: SitePictures[], over: Record<string, unknown> = {}, kept: string | null = null) => {
  const calls = core({ job_get: job(), pictures_of: list, picture: data, ...over });
  render(<JobSheet state={{ title: "Updates", jobId: 9 }} sites={[A, B]} inventory={inv(kept)} onClose={vi.fn()} />);
  return calls;
};
const review = () => render(<JobSheet state={{ title: "Updates", rows: ROWS, start: "confirm" }} sites={[A, B]} onClose={vi.fn()} />);

test("the review's switch follows Settings, and only a change made there goes with the job", async () => {
  const calls = core({ pictures_browser: CHROME, app_settings_get: { ...NO_RULES, pictures: false }, job_start: job(), job_get: job() });
  review();
  const sw = await screen.findByRole("switch", { name: "Take pictures before and after" });
  await waitFor(() => expect(sw).not.toBeChecked());
  expect(sw).toHaveAccessibleDescription("Adds about 1 minute per site.");
  fireEvent.click(sw);
  expect(sw).toBeChecked();
  fireEvent.click(screen.getByRole("button", { name: "Update 2 now" }));
  await waitFor(() => expect(calls("job_start")[0]).toMatchObject({ pictures: true }));
  cleanup();
  review();
  await screen.findByRole("switch", { name: "Take pictures before and after" });
  fireEvent.click(screen.getByRole("button", { name: "Update 2 now" }));
  await waitFor(() => expect(calls("job_start")).toHaveLength(2));
  expect(calls("job_start")[1].pictures).toBeUndefined();
});

test("with no browser the switch is off and says what is needed", async () => {
  core({ pictures_browser: { browser: null, bytes: 0 }, app_settings_get: NO_RULES });
  review();
  const sw = await screen.findByRole("switch", { name: "Take pictures before and after" });
  expect(sw).toBeDisabled();
  expect(sw).not.toBeChecked();
  expect(sw).toHaveAccessibleDescription("Needs Chrome, Edge, Chromium or Brave on this computer. The other checks still run.");
});

test("a change that is no update has no switch", async () => {
  core({ pictures_browser: CHROME });
  render(<JobSheet state={{ title: "Turn off", rows: [{ ...ROWS[0], change: { site_id: 1, action: { do: "deactivate_plugin", plugin: WOO } } }], start: "confirm" }} sites={[A]} onClose={vi.fn()} />);
  await screen.findByRole("dialog");
  expect(screen.queryByRole("switch")).toBeNull();
});

test("a line per site: the pictures being taken, the word, and why there is none", async () => {
  open(
    [
      pics({ step: "before", looks: null, pages: [] }),
      pics({ site_id: 2, site_name: "Beta", step: "between", looks: null, pages: [page({ looks: null, after: false })] }),
      pics({ site_id: 3, site_name: "Gamma", looks: null, pages: [page({ looks: null, before: false, after: false, note: "No pictures: this site is behind a folder password." })] }),
      pics({ site_id: 4, site_name: "Delta" }),
    ],
    { job_get: job({ finished_at: null }) },
  );
  const rows = within(await screen.findByRole("region", { name: "Before and after" })).getAllByRole("listitem");
  expect(rows[0]).toHaveTextContent("AlphaTaking pictures");
  expect(rows[1]).toHaveTextContent("The after pictures follow when its updates are done.");
  expect(rows[2]).toHaveTextContent("GammaNo pictures: this site is behind a folder password.");
  expect(rows[2]).not.toHaveTextContent(/Looks/);
  expect(rows[3]).toHaveTextContent("Looks the same");
  // Compare is there once there is something to compare.
  expect(screen.getAllByRole("button", { name: /^Compare/ }).map((b) => b.getAttribute("aria-label"))).toEqual(["Compare: Delta"]);
});

test("a site that looks the same on one page still says which page wasn't compared", async () => {
  open([pics({ pages: [page(), page({ id: 11, path: "/shop/", looks: null, after: false, note: "The after picture didn't work: the page answered 403." })] })]);
  const row = within(await screen.findByRole("region", { name: "Before and after" })).getByRole("listitem");
  expect(row).toHaveTextContent("Looks the same");
  expect(row).toHaveTextContent("/shop/: The after picture didn't work: the page answered 403.");
});

test("when the job is over, what looks different comes first", async () => {
  open([pics({ site_id: 4, site_name: "Delta" }), pics({ site_id: 2, site_name: "Beta", looks: "small" }), pics({ looks: "different" })]);
  const rows = within(await screen.findByRole("region", { name: "Before and after" })).getAllByRole("listitem");
  expect(rows.map((r) => r.textContent!.slice(0, 5))).toEqual(["Alpha", "BetaS", "Delta"]);
});

test("a job without pictures has no such lines", async () => {
  open([]);
  await screen.findByText("Finished. All 2 changes done.");
  expect(screen.queryByRole("region", { name: "Before and after" })).toBeNull();
});

test("Compare opens the page that changed most, says it in words, and tells the core it was looked at", async () => {
  const calls = open([pics({ looks: "different", pages: [page(), page({ id: 11, path: "/shop/", looks: "different", areas: [box, box, box, box] })] })]);
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  const sheet = screen.getByRole("dialog", { name: "Alpha: before and after" });
  expect(within(sheet).getByRole("tab", { name: "/shop/" })).toHaveAttribute("aria-selected", "true");
  expect(sheet).toHaveTextContent("Looks different4 areas changed");
  expect(sheet).toHaveTextContent("Taken 14:10 and 14:16.");
  await within(sheet).findByRole("img", { name: "/shop/ before the update" });
  await within(sheet).findByRole("img", { name: "/shop/ after the update. Looks different, 4 areas changed" });
  expect(calls("pictures_seen")).toEqual([{ job: 9, site: 1 }]);
  fireEvent.click(within(sheet).getByRole("tab", { name: "Home" }));
  await within(sheet).findByRole("img", { name: "Home page before the update" });
  fireEvent.click(within(sheet).getByRole("button", { name: /^Open the page/ }));
  expect(calls("picture_open_page")).toEqual([{ id: 10 }]);
});

test("Changes outlines the parts, and Slide moves its line with a range the arrow keys work on", async () => {
  open([pics({ looks: "small", pages: [page({ looks: "small", areas: [box, { ...box, after: [0, 0, 0, 0] }] })] })]);
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  await screen.findByRole("img", { name: "Home page before the update" });
  expect(document.querySelectorAll(".shot-area")).toHaveLength(0);
  fireEvent.click(screen.getByRole("button", { name: "Changes" }));
  // What is only in one of the pictures is outlined there.
  await waitFor(() => expect(document.querySelectorAll(".shot-area")).toHaveLength(3));
  const scroller = document.querySelector(".content:has(> .cmp)")!;
  scroller.scrollTop = 300;
  fireEvent.click(screen.getByRole("button", { name: "Slide" }));
  expect(scroller.scrollTop).toBe(0);
  const line = await screen.findByRole("slider", { name: "Line between before and after" });
  expect(line).toHaveAttribute("aria-valuetext", "50% before, 50% after");
  fireEvent.change(line, { target: { value: "30" } });
  expect(line).toHaveAttribute("aria-valuetext", "30% before, 70% after");
  expect((document.querySelector(".shot-slide") as HTMLElement).style.getPropertyValue("--at")).toBe("30%");
});

test("one picture alone is shown with the reason, and no view to compare in", async () => {
  open([pics({ looks: null, pages: [page({ looks: null, after: false, note: "The after picture didn't work: the page took longer than 45 seconds." })] })]);
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  const sheet = screen.getByRole("dialog", { name: "Alpha: before and after" });
  await within(sheet).findByRole("img", { name: "Home page before the update" });
  expect(sheet).toHaveTextContent("The after picture didn't work: the page took longer than 45 seconds.");
  expect(sheet).toHaveTextContent("Taken 14:10.");
  expect(sheet).not.toHaveTextContent(/Looks|areas? changed/);
  expect(within(sheet).queryByRole("group", { name: "View" })).toBeNull();
});

test.each([
  ["age", "The pictures from this job were deleted after 30 days."],
  ["room", "The pictures from this job were deleted to make room for newer ones."],
  ["person", "You deleted the pictures from this job."],
])("deleted pictures say why (%s)", async (gone, says) => {
  const calls = open([pics({ looks: "different", pages: [page({ looks: "different", before: false, after: false, gone })] })]);
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  expect(screen.getByRole("dialog", { name: "Alpha: before and after" })).toHaveTextContent(says);
  expect(calls("picture")).toEqual([]);
});

test("a picture that can't be read any more says so", async () => {
  open([pics()], { picture: null });
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  expect(await screen.findAllByText("This picture can't be read any more.".replace("'", "\u2019"))).toHaveLength(2);
});

test("the old version is put back only from a kept copy, and only after asking", async () => {
  const calls = open([pics({ looks: "different" })], { job_start: job({ id: 10 }) }, "2.3");
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  fireEvent.click(screen.getByRole("button", { name: "Roll back to 2.3" }));
  expect(calls("job_start")).toEqual([]);
  const ask = screen.getByRole("dialog", { name: "Roll back WooCommerce to 2.3?" });
  fireEvent.click(within(ask).getByRole("button", { name: "Roll back to 2.3" }));
  await waitFor(() => expect(calls("job_start")).toMatchObject([{ title: "Roll back WooCommerce on Alpha", changes: [{ site_id: 1, action: { do: "rollback_plugin", plugin: WOO, version: "2.3" } }] }]));
  cleanup();
  // A copy from another update, or none, isn't this job's to put back.
  for (const kept of ["2.2", null]) {
    open([pics({ looks: "different" })], {}, kept);
    fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
    expect(screen.queryByRole("button", { name: /^Put/ })).toBeNull();
    cleanup();
  }
});

test("two versions to put back are one button with one arrow, and a line each", async () => {
  const two = job();
  two.items.push({ ...two.items[0], id: 7, action: { do: "update_plugin", plugin: "a/a.php" } });
  const both = inv("2.3");
  both.get(1)!.inventory.plugins.push({ ...both.get(1)!.inventory.plugins[0], id: "a/a.php", name: "Akismet" });
  core({ job_get: two, pictures_of: [pics({ looks: "different" })], picture: data });
  render(<JobSheet state={{ title: "Updates", jobId: 9 }} sites={[A, B]} inventory={both} onClose={vi.fn()} />);
  fireEvent.click(await screen.findByRole("button", { name: "Compare: Alpha" }));
  const back = screen.getByRole("button", { name: "Roll back" });
  expect(back.querySelectorAll("svg")).toHaveLength(1);
  fireEvent.click(back);
  expect(screen.getAllByRole("menuitem").map((m) => m.textContent)).toEqual(["Roll back WooCommerce to 2.3", "Roll back Akismet to 2.3"]);
});

test("when the pictures were taken, with the day when it wasn't today", () => {
  expect(takenLine(NOW, NOW + 360)).toBe("Taken 14:10 and 14:16.");
  expect(takenLine(NOW, null)).toBe("Taken 14:10.");
  expect(takenLine(null, null)).toBe("");
  expect(takenLine(NOW - 90 * 86400, NOW)).toMatch(/^Taken .+, \d\d:\d\d and .+, 14:10\.$/);
});

test("Settings names the browser and the room used, and asks before it deletes", async () => {
  const calls = core({ pictures_browser: { ...CHROME, bytes: 19_293_798 }, pictures_delete: CHROME });
  const onChange = vi.fn();
  render(<PictureSettings on busy={false} onChange={onChange} />);
  await screen.findByText("Uses Google Chrome 143 on this computer.");
  expect(screen.getByText("They use 18.4 MB. Each is kept for 30 days, 500 MB at most.")).toBeInTheDocument();
  fireEvent.click(screen.getByRole("switch", { name: "Take pictures before and after" }));
  expect(onChange).toHaveBeenCalledWith(false);
  fireEvent.click(screen.getByRole("button", { name: "Delete the pictures" }));
  expect(calls("pictures_delete")).toEqual([]);
  fireEvent.click(within(screen.getByRole("dialog", { name: "Delete the pictures?" })).getByRole("button", { name: "Delete the pictures" }));
  await screen.findByText("There are no pictures now.");
  expect(screen.getByRole("button", { name: "Delete the pictures" })).toBeDisabled();
});

test("Settings says what is needed when there is no browser", async () => {
  core({ pictures_browser: { browser: null, bytes: 0 } });
  render(<PictureSettings on busy={false} onChange={vi.fn()} />);
  expect(await screen.findByText("Needs Chrome, Edge, Chromium or Brave on this computer. The other checks still run.")).toBeInTheDocument();
});
