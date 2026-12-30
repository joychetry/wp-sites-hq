// SPDX-License-Identifier: GPL-3.0-or-later
// AI: agents' plans you confirm or decline, agent access per site, and the activity log.
import { render, screen, fireEvent, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import { Ai } from "./Ai";
import { choose, site } from "../test-fixtures";
import type { Entry, Job } from "../api";
import { HeadSlot } from "../components/ui";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => mockInvoke.mockReset());

const PLAN: Job = {
  id: 7,
  title: "Update WooCommerce on 2 sites",
  created_at: Math.floor(Date.now() / 1000) - 120,
  finished_at: null,
  proposed_by: "agent",
  agent_app: "Claude",
  confirmed_at: null,
  declined_at: null,
  expired: false,
  items: [
    { id: 1, site_id: 1, site_name: "Alpha", action: { do: "update_plugin", plugin: "woocommerce/woocommerce.php" }, label: "Update WooCommerce", from_version: "10.2.0", to_version: "10.3.0", state: "waiting", message: "" },
    { id: 2, site_id: 2, site_name: "Beta", action: { do: "update_plugin", plugin: "woocommerce/woocommerce.php" }, label: "Update WooCommerce", from_version: "10.1.0", to_version: "10.3.0", state: "waiting", message: "" },
  ],
};
const ALPHA = site({ id: 1, name: "Alpha" });
const BETA = site({ id: 2, name: "Beta", agent_access: true });
const BASIC = site({ id: 3, name: "Gamma", mode: "basic", capabilities: {} });

function core(over: Record<string, (a: Record<string, unknown>) => unknown> = {}) {
  const calls: [string, Record<string, unknown>][] = [];
  mockInvoke.mockImplementation(async (cmd: string, args?: unknown) => {
    const a = (args ?? {}) as Record<string, unknown>;
    calls.push([cmd, a]);
    if (over[cmd]) return over[cmd](a);
    switch (cmd) {
      case "plan_confirm":
        return { ...PLAN, confirmed_at: 1 };
      case "plan_decline":
        return { ...PLAN, declined_at: 1 };
      case "agent_access_on":
        return { ...ALPHA, agent_access: true };
      case "agent_access_off":
        return { ...BETA, agent_access: false };
      default:
        return null;
    }
  });
  return calls;
}

test("a plan shows every change and runs only when you confirm it", async () => {
  const calls = core();
  const onWatch = vi.fn();
  render(<Ai sites={[ALPHA, BETA]} plans={[PLAN]} onWatch={onWatch} />);
  expect(screen.getByRole("tab", { name: /^Plans to confirm\s?1$/ })).toHaveAttribute("aria-selected", "true");
  const card = screen.getByRole("region", { name: PLAN.title });
  expect(within(card).getByText(/asked 2 min ago/)).toBeInTheDocument();
  expect(within(card).getByText("Claude")).toBeInTheDocument();
  expect(within(card).getByText(/2 changes on 2 sites\./)).toBeInTheDocument();
  expect(within(card).getAllByRole("listitem")).toHaveLength(2);
  expect(within(card).getAllByRole("listitem")[1]).toHaveTextContent("SiteBBetaWUpdate WooCommerce10.1.0to10.3.0");
  expect(calls.some(([c]) => c === "plan_confirm")).toBe(false);

  fireEvent.click(screen.getByRole("button", { name: `Confirm and make 2 changes: ${PLAN.title}` }));
  await waitFor(() => expect(onWatch).toHaveBeenCalledWith(expect.objectContaining({ id: 7, confirmed_at: 1 })));
  expect(calls).toContainEqual(["plan_confirm", { id: 7 }]);
});

test("the AI page can open on its Activity tab", () => {
  mockInvoke.mockResolvedValue([]);
  render(<Ai sites={[]} plans={[PLAN]} onWatch={() => {}} tab="activity" />);
  expect(screen.getByRole("tab", { name: /Activity/ })).toHaveAttribute("aria-selected", "true");
});

test("declining says nothing changed, and an error is shown in words", async () => {
  const calls = core();
  render(<Ai sites={[]} plans={[PLAN]} onWatch={() => {}} />);
  fireEvent.click(screen.getByRole("button", { name: `Decline ${PLAN.title}` }));
  expect(await screen.findByText(`Declined “${PLAN.title}”. Nothing changed.`)).toBeInTheDocument();
  expect(calls).toContainEqual(["plan_decline", { id: 7 }]);

  core({ plan_confirm: () => Promise.reject("This plan isn't waiting any more: it was confirmed or declined already.") });
  fireEvent.click(screen.getByRole("button", { name: `Confirm and make 2 changes: ${PLAN.title}` }));
  expect(await screen.findByText(/isn't waiting any more/)).toBeInTheDocument();
});

test("an expired plan says it never runs and can only be removed", async () => {
  const calls = core();
  const old = { ...PLAN, id: 8, title: "Old plan", created_at: PLAN.created_at - 8 * 86400, expired: true, agent_app: null };
  render(<Ai sites={[]} plans={[old, PLAN]} onWatch={() => {}} />);
  expect(screen.getByRole("tab", { name: /^Plans to confirm\s?1$/ })).toBeInTheDocument();
  const card = screen.getByRole("region", { name: "Old plan" });
  expect(within(card).getByText("Expired")).toBeInTheDocument();
  expect(within(card).getByText("AI agent")).toBeInTheDocument();
  expect(within(card).getByText(/so it will never run/)).toBeInTheDocument();
  expect(within(card).queryByRole("button", { name: /Confirm/ })).toBeNull();
  fireEvent.click(within(card).getByRole("button", { name: "Remove Old plan" }));
  expect(await screen.findByText('Removed “Old plan”. Nothing changed.')).toBeInTheDocument();
  expect(calls).toContainEqual(["plan_decline", { id: 8 }]);
});

test("no plans says nothing runs without you", () => {
  core();
  render(<Ai sites={[]} plans={[]} onWatch={() => {}} />);
  expect(screen.getByRole("heading", { name: "No plans waiting" })).toBeInTheDocument();
  expect(screen.getAllByRole("button", { name: "Connect an AI app" })).toHaveLength(1);
  expect(screen.getByText(/no AI app can confirm it for you/)).toBeInTheDocument();
});

test("agent access per site: read only, on with approval, Basic mode needs the plugin", async () => {
  const calls = core();
  render(<Ai sites={[ALPHA, BETA, BASIC]} plans={[]} onWatch={() => {}} />);
  fireEvent.click(screen.getByRole("tab", { name: "Agent access" }));
  const rows = within(screen.getByRole("list", { name: "Agent access" })).getAllByRole("listitem");
  expect(rows[0]).toHaveTextContent(/^AAlphaCan read only$/);
  expect(rows[1]).toHaveTextContent(/^BBetaCan change; the site asks before it replaces or deletes$/);
  expect(rows[2]).toHaveTextContent("GammaNeeds the WP Sites HQ plugin");
  expect(within(rows[2]).getByRole("switch")).toBeDisabled();
  expect(within(rows[2]).getByRole("button", { name: "Get the plugin" })).toBeInTheDocument();

  fireEvent.click(screen.getByRole("switch", { name: "Access for Alpha" }));
  expect(screen.getByText(/Finish in your browser: sign in to Alpha and press Connect/)).toBeInTheDocument();
  expect(await screen.findByText("AI agents can change Alpha now. The site asks you before one replaces or deletes something.")).toBeInTheDocument();
  // The browser steps go once it worked.
  expect(screen.queryByText(/Finish in your browser/)).toBeNull();
  fireEvent.click(screen.getByRole("switch", { name: "Access for Beta" }));
  expect(await screen.findByText("AI agents can only read Beta now.")).toBeInTheDocument();
  expect(calls.map(([c]) => c)).toEqual(["agent_access_on", "agent_access_off"]);
});

test("the activity log says who did what, and loads older entries", async () => {
  const at = Math.floor(Date.now() / 1000) - 30;
  const row = (id: number, actor: Entry["actor"], outcome: Entry["outcome"], site_name = "Alpha"): Entry => ({ id, at, actor, site_id: 1, site_name, what: `thing ${id}`, outcome, detail: "" });
  const added: Entry = { ...row(61, "human", "done", ""), site_id: null, what: "Added https://mc-b.local" };
  const first = [added, row(60, "human", "done"), row(59, "agent", "waiting"), row(58, "agent_confirmed", "failed", ""), ...Array.from({ length: 46 }, (_, i) => row(57 - i, "agent", "refused"))];
  const calls = core({ activity_list: (a) => (a.before ? [row(1, "human", "done")] : first) });
  render(<Ai sites={[]} plans={[]} onWatch={() => {}} />);
  fireEvent.click(screen.getByRole("tab", { name: "Activity" }));
  const list = await screen.findByRole("list", { name: "Activity" });
  const rows = within(list).getAllByRole("listitem");
  // Adding a site is your own change with no site yet: not "on several sites".
  expect(rows[0]).toHaveTextContent(/^YouYou added https:\/\/mc-b\.local\.Today/);
  expect(rows[1]).toHaveTextContent(/^YouYou ran thing 60 on Alpha\..*Done$/);
  expect(rows[2]).toHaveTextContent(/AI agent asked to thing 59 on Alpha\..*Waiting for approval on the site$/);
  expect(rows[3]).toHaveTextContent(/AI agent, confirmed by you, ran thing 58 on several sites\..*Failed$/);
  fireEvent.click(screen.getByRole("button", { name: "Show older activity" }));
  await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(51));
  expect(calls).toContainEqual(["activity_list", { before: 12 }]);
  expect(screen.queryByRole("button", { name: "Show older activity" })).toBeNull();
});

test("connect shows the command to add WP Sites HQ to an AI app", async () => {
  core();
  const writeText = vi.fn(() => Promise.resolve());
  Object.assign(navigator, { clipboard: { writeText } });
  render(
    <HeadSlot.Provider value={document.body}>
      <Ai sites={[]} plans={[]} onWatch={() => {}} />
    </HeadSlot.Provider>,
  );
  // The head's, and the empty plans list's.
  fireEvent.click(screen.getAllByRole("button", { name: "Connect an AI app" })[0]);
  expect(screen.getByText("claude mcp add wp-sites-hq -- wpshq mcp")).toBeInTheDocument();
  expect(screen.getByText(/has to find the/)).toHaveTextContent(/The \.deb and \.rpm see to that\. .*put it on your PATH first\. How to install the command$/);
  fireEvent.click(screen.getAllByRole("button", { name: "Copy" })[0]);
  expect(await screen.findByText("Copied the Claude Code command.")).toBeInTheDocument();
  expect(writeText).toHaveBeenCalledWith("claude mcp add wp-sites-hq -- wpshq mcp");
  // Each app has its own steps, and the dialog says when an app reached WP Sites HQ.
  choose(screen.getByRole("combobox", { name: "Your AI app" }), "cursor");
  expect(screen.getByText(/open Settings, then MCP/)).toBeInTheDocument();
  expect(screen.getByText(/Waiting for the app/)).toBeInTheDocument();
  fireEvent.click(screen.getByRole("button", { name: "Done" }));
  expect(screen.queryByRole("dialog")).toBeNull();
});

test("a change waiting on its site offers the site's approval page, not the text meant for the AI app", async () => {
  const at = Math.floor(Date.now() / 1000) - 30;
  const detail = "Ask the user to open https://alpha.test/wp-admin/admin.php?page=cm-ai-approve&op=31 and approve it, then call the same tool again.";
  const calls = core({ activity_list: () => [{ id: 1, at, actor: "agent", site_id: 1, site_name: "Alpha", what: "update-post", outcome: "waiting", detail }] });
  render(<Ai sites={[]} plans={[]} onWatch={() => {}} />);
  fireEvent.click(screen.getByRole("tab", { name: "Activity" }));
  const list = await screen.findByRole("list", { name: "Activity" });
  expect(list).toHaveTextContent(/An AI agent asked to Update post on Alpha\./);
  expect(list).not.toHaveTextContent(/Ask the user/);
  fireEvent.click(within(list).getByRole("button", { name: "Approve or decline on the site" }));
  await waitFor(() => expect(calls).toContainEqual(["cm_approval_open", { id: 1, op: 31 }]));
});
