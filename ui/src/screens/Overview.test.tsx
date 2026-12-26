// SPDX-License-Identifier: GPL-3.0-or-later
import { fireEvent, render, screen, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { Overview, said, summary } from "./Overview";
import { site } from "../test-fixtures";
import type { Entry, Job, SiteInventory } from "../api";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
beforeEach(() => mockInvoke.mockResolvedValue([]));
afterEach(() => mockInvoke.mockReset());

test("the sentence counts down sites and sites that need a look", () => {
  expect(summary([])).toEqual({ lead: "Welcome to WP Sites HQ.", rest: "Add your first site to get started." });
  expect(summary([site()]).lead).toBe("Your one site is healthy.");
  const many = [
    site({ id: 1, health: "down" }),
    site({ id: 2, health: "down" }),
    site({ id: 3, health: "warning" }),
    site({ id: 4, sign_in_again: true }),
    site({ id: 5 }),
  ];
  expect(summary(many)).toEqual({ lead: "Two sites are down. Two need a look.", rest: "The other one is fine." });
  expect(summary([site(), site({ id: 2 }), site({ id: 3 })]).lead).toBe("All three sites are healthy.");
  expect(summary([site({ health: "unknown", checked_at: null })]).lead).toBe("Checking your sites.");
});

test("a site on an older Classic Monks needs a look in the sentence too, as in the attention chip", () => {
  expect(summary([site(), site({ id: 2, capabilities: { degraded: true } })])).toEqual({ lead: "One needs a look.", rest: "The other one is fine." });
});

test("needs attention offers the right next step", () => {
  const sites = [
    site({ id: 1, name: "Down site", health: "down", health_detail: "Couldn't reach this site." }),
    site({ id: 2, name: "Locked", sign_in_again: true }),
    site({ id: 3, name: "Old CM", capabilities: { degraded: true } }),
    site({ id: 4, name: "Fine" }),
  ];
  render(<Overview sites={sites} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={vi.fn()} />);
  const panel = screen.getByRole("region", { name: "To do" });
  expect(panel).toHaveTextContent("Couldn't reach this site.");
  expect(panel).toHaveTextContent("Update it to use every feature");
  expect(panel).not.toHaveTextContent("Fine");
  expect(screen.getByRole("button", { name: "Check again" })).toBeInTheDocument();
  expect(screen.getByRole("button", { name: "Sign in again" })).toBeInTheDocument();
});

test("a connection with no tools says so and offers to sign in again; slow is only a note", () => {
  const onSignInAgain = vi.fn();
  const sites = [
    site({ id: 1, name: "Empty grant", capabilities: { abilities: [], hq_status: false, degraded: true } }),
    site({ id: 2, name: "Slow site", health_detail: "Slow: the home page took 4.2 s." }),
  ];
  render(<Overview sites={sites} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={onSignInAgain} onAdd={vi.fn()} />);
  const panel = screen.getByRole("region", { name: "To do" });
  expect(panel).toHaveTextContent("Connected, but WP Sites HQ was given no permissions. Sign in again and allow what it may do.");
  screen.getByRole("button", { name: "Sign in again" }).click();
  expect(onSignInAgain).toHaveBeenCalledWith(1);
  expect(panel).toHaveTextContent("Slow site is slow: the home page took 4.2 s. It still works.");
});

test("a new user gets three steps, then next steps that can be hidden for good", () => {
  const onAdd = vi.fn();
  const onGo = vi.fn();
  const { rerender } = render(<Overview sites={[]} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={onAdd} onGo={onGo} />);
  const start = screen.getByRole("region", { name: "Getting started" });
  fireEvent.click(within(start).getByRole("button", { name: /^Add a site/ }));
  expect(start).toHaveTextContent("Press Ctrl K to search or run a command from any page.");
  expect(onAdd).toHaveBeenCalled();

  localStorage.removeItem("mc-tips-hidden");
  rerender(<Overview sites={[site()]} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={onAdd} onGo={onGo} />);
  const next = screen.getByRole("region", { name: "Next steps" });
  expect(next).toHaveTextContent("Add more sites: not done yet");
  fireEvent.click(within(next).getByRole("button", { name: "Connect an AI app" }));
  expect(onGo).toHaveBeenCalledWith("AI");
  fireEvent.click(within(next).getByRole("button", { name: "Hide these steps" }));
  expect(screen.queryByRole("region", { name: "Next steps" })).toBeNull();
  expect(localStorage.getItem("mc-tips-hidden")).toBe("1");
  localStorage.removeItem("mc-tips-hidden");
  rerender(<Overview sites={[site(), site({ id: 2 }), site({ id: 3 })]} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={onAdd} onGo={onGo} />);
  expect(screen.queryByRole("region", { name: "Next steps" })).toBeNull();
});

test("updates, plans and vulnerabilities each get one fix, and the latest changes split by who", async () => {
  const entry = (id: number, actor: Entry["actor"], what: string): Entry => ({ id, at: 1, actor, site_id: 1, site_name: "Alpha", what, outcome: "done", detail: "" });
  mockInvoke.mockImplementation(async (cmd: string) => (cmd === "activity_list" ? [entry(2, "agent", "update-post"), entry(1, "human", "Turned on AI agent access")] : null));
  const onGo = vi.fn();
  const plan = { id: 9, title: "Update WooCommerce on 3 sites", created_at: 1, expired: false } as Job;
  const waiting = [{ kind: "Plugin", site: "Alpha", label: "Update Akismet", change: { site_id: 1, action: { do: "update_translations" } } }] as never;
  const reports = [{ site_id: 1, checked_at: 1, vulnerabilities: [{ kind: "plugin", id: "f", name: "Forms", installed: "2.3.1", title: "XSS", severity: null, fixed_in: "2.3.2", link: null }], abandoned: [], checksums: null, notes: [] }] as never;
  render(<Overview sites={[site({ name: "Alpha" })]} waiting={waiting} plans={[plan]} reports={reports} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={vi.fn()} onGo={onGo} />);
  const fixes = screen.getByRole("region", { name: "To do" });
  expect(fixes).toHaveTextContent("Forms 2.3.1 has a known vulnerability");
  expect(fixes).toHaveTextContent("On Alpha. Fixed in 2.3.2.");
  fireEvent.click(within(fixes).getByRole("button", { name: "Open AI" }));
  fireEvent.click(within(fixes).getByRole("button", { name: "Open Updates" }));
  expect(onGo.mock.calls).toEqual([["AI"], ["Updates"]]);
  const feed = screen.getByRole("region", { name: "Latest changes" });
  expect(await within(feed).findByText("Update post")).toBeInTheDocument();
  fireEvent.click(within(feed).getByRole("button", { name: "You" }));
  expect(within(feed).queryByText("Update post")).toBeNull();
  expect(within(feed).getByText(/^You turned on AI agent access/)).toBeInTheDocument();
  fireEvent.click(within(feed).getByRole("button", { name: "See all activity" }));
  expect(onGo).toHaveBeenLastCalledWith("Activity");
});

test("a change that names a plugin the site runs carries its tile, just before the name", () => {
  const inv: SiteInventory = {
    site_id: 1,
    fetched_at: 0,
    inventory: { wordpress: null, wordpress_update: null, plugins: [{ id: "classic-editor/classic-editor.php", name: "Classic Editor", version: "1", active: true, auto_update: null, update: null }], themes: [], translations: 0, updates_known: true, needs_credentials: false },
  };
  const entry = (what: string, site_id: number | null = 1): Entry => ({ id: 1, at: 0, actor: "human", site_id, site_name: "MC A", what, outcome: "done", detail: "" });
  const html = (e: Entry) => render(<p>{said(e, new Map([[1, inv]]))}</p>).container.innerHTML;
  expect(html(entry("Update Classic Editor"))).toMatch(/ran <span class="ptile xs"[^>]*>C<\/span><b>Update Classic Editor<\/b>/);
  expect(html(entry("Confirmed the plan: Update Classic Editor on MC A", null))).toMatch(/confirmed the plan: Update <span class="ptile xs"[^>]*>C<\/span>Classic Editor on MC A/);
  expect(html(entry("Update Yoast SEO"))).not.toContain("ptile");
});

test("Security fixes counts plugins, not the advisories against them", () => {
  const v = (id: string) => ({ kind: "plugin", id: "elementor", name: "Elementor", installed: "4.3.5", title: id, severity: null, fixed_in: "4.3.6", link: null });
  const reports = [{ site_id: 1, checked_at: 1, vulnerabilities: [v("a"), v("b"), v("c")], abandoned: [], checksums: null, notes: [] }] as never;
  render(<Overview sites={[site({ name: "Alpha" })]} reports={reports} onOpen={vi.fn()} onCheck={vi.fn()} onSignInAgain={vi.fn()} onAdd={vi.fn()} onGo={vi.fn()} />);
  expect(screen.getByRole("region", { name: "Security fixes" })).toHaveTextContent("1 needed");
  expect(screen.getByRole("region", { name: "To do" })).toHaveTextContent("3 security problems");
});

test("a vulnerable WordPress is one thing to do, with what to do in the core's words", () => {
  const wp = { kind: "wordpress", id: "", name: "WordPress", installed: "7.1.3", title: "x", severity: null, fixed_in: null, link: null, count: 46, urgent: true, offer: { version: "7.2", left: 0 }, todo: "Update to 7.2, which has none known." };
  const reports = (over: object) => [{ site_id: 1, checked_at: 1, vulnerabilities: [wp], abandoned: [], checksums: null, notes: [], ...over }] as never;
  const props = { sites: [site({ name: "Alpha" })], onOpen: vi.fn(), onCheck: vi.fn(), onSignInAgain: vi.fn(), onAdd: vi.fn(), onGo: vi.fn() };
  const { rerender } = render(<Overview {...props} reports={reports({})} />);
  expect(screen.getByRole("region", { name: "Security fixes" })).toHaveTextContent("1 needed");
  expect(screen.getByRole("region", { name: "To do" })).toHaveTextContent("WordPress 7.1.3 has 46 known vulnerabilitiesOn Alpha. Update to 7.2, which has none known.");
  // Nothing found is only good news when somebody answered for everything.
  rerender(<Overview {...props} reports={reports({ vulnerabilities: [], unanswered: 1 })} />);
  expect(screen.getByText("None found, but not everything could be checked.")).toBeInTheDocument();
  rerender(<Overview {...props} reports={[]} />);
  expect(screen.getByText("Not scanned yet.")).toBeInTheDocument();
});

test("irregular past-tense phrases read as sentences, not as a tool the person ran", () => {
  const entry = (what: string): Entry => ({ id: 1, at: 0, actor: "human", site_id: 1, site_name: "MC A", what, outcome: "done", detail: "" });
  const text = (e: Entry) => render(<p>{said(e)}</p>).container.textContent;
  expect(text(entry("Set Preload delay to 7"))).toBe("You set Preload delay to 7");
  expect(text(entry("Undid Classic Monks change #225"))).toBe("You undid Classic Monks change #225");
});
