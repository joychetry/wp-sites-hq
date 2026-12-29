// SPDX-License-Identifier: GPL-3.0-or-later
// Settings > Alerts elsewhere: every state of a place, its dialogs, and that a secret isn't kept or shown.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { invoke } from "@tauri-apps/api/core";
import type { Channel, ChannelKind } from "./api";
import { Channels } from "./components/Channels";
import { Toaster } from "./components/feedback";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(() => Promise.resolve(() => {})) }));
const mockInvoke = vi.mocked(invoke);
afterEach(() => void mockInvoke.mockReset());

const NOW = Math.floor(Date.now() / 1000);
const place = (id: number, kind: ChannelKind, over: Partial<Channel> = {}): Channel => ({
  id, kind, name: { email: "Email", slack: "Slack", discord: "Discord", telegram: "Telegram" }[kind], kinds: ["all"], on: true, last_ok: null, error: "", next_at: null, offline: false,
  settings: { host: "smtp.example.com", port: 587, user: "joe@example.com", from: "joe@example.com", to: ["joe@example.com"], sign: true, ends: kind === "slack" || kind === "discord" ? "x4Tq" : "", chat: "", chat_name: "", bot: "", ...(kind === "telegram" ? { chat: "-4242", chat_name: "Shop team", bot: "shop_alerts_bot" } : {}) },
  ...over,
});

/** The card with these places; `answers` replace a command's answer. Gives the calls of a command back. */
async function show(list: Channel[], answers: Record<string, () => unknown> = {}) {
  mockInvoke.mockImplementation(async (cmd: string) => (answers[cmd] ? answers[cmd]() : cmd === "channels_list" ? list : null));
  render(
    <>
      <Channels />
      <Toaster />
    </>,
  );
  await screen.findByRole("button", { name: "Add email" });
  return (cmd: string) => mockInvoke.mock.calls.filter(([c]) => c === cmd).map(([, a]) => a as Record<string, unknown>);
}
const type = (name: string, value: string) => fireEvent.change(screen.getByLabelText(name), { target: { value } });
const click = (name: string | RegExp) => fireEvent.click(screen.getByRole("button", { name }));
const pick = (who: RegExp, item: string) => (click(who), fireEvent.click(screen.getByRole("menuitem", { name: item })));
const addTo = (address: string) => (type("To", address), fireEvent.keyDown(screen.getByLabelText("To"), { key: "Enter" }));
/** A toast is drawn, and read out in its live region. */
const told = async (words: string | RegExp) => expect((await screen.findAllByText(words)).length).toBeGreaterThan(0);
const saving = () => screen.getByRole("button", { name: "Save and send a test" });

test("each state in its own words", async () => {
  const at = new Date();
  at.setHours(23, 59, 0, 0);
  const cases: [Partial<Channel>, string][] = [
    [{ last_ok: NOW - 2 * 3600 - 5 }, "Works, last sent 2 hours ago"],
    [{}, "Not tried yet"],
    [{ error: "Slack didn't answer.", next_at: at.getTime() / 1000 }, "Trying again at 23:59. Slack didn't answer."],
    [{ on: false, error: "Slack doesn't know this address. Make a new one." }, "Stopped: Slack doesn't know this address. Make a new one."],
    [{ on: false }, "Off"],
    [{ offline: true, error: "Slack didn't answer.", next_at: NOW }, "Waits until this computer is online."],
    [{ last_ok: NOW, error: "The mail server refused the address a@example.com. The others got it." }, "The mail server refused the address a@example.com. The others got it."],
  ];
  await show(cases.map(([over], i) => place(i + 1, "slack", over)));
  const rows = within(screen.getByRole("list", { name: "Where alerts go" })).getAllByRole("listitem");
  cases.forEach(([, words], i) => expect(rows[i]).toHaveTextContent(words));
  expect(rows[0]).toHaveTextContent("ends in …x4Tq");
});

test("with nothing yet there are four buttons and what to know", async () => {
  await show([]);
  expect(screen.getByText(/They leave from this computer, so it must be on/)).toBeInTheDocument();
  expect(screen.getAllByRole("button").map((b) => b.textContent)).toEqual(["Add email", "Add Slack", "Add Discord", "Add Telegram"]);
  expect(screen.queryByRole("list", { name: "Where alerts go" })).toBeNull();
});

test("a list that doesn't load says so and can be asked again", async () => {
  let busy = true;
  mockInvoke.mockImplementation(async () => {
    if (busy) throw "The database is busy.";
    return [];
  });
  render(<Channels />);
  expect(await screen.findByText(/The database is busy/)).toBeInTheDocument();
  busy = false;
  click("Try again");
  await screen.findByRole("button", { name: "Add Slack" });
});

test("a known mail provider fills the server in, and what was typed by hand stays", async () => {
  await show([]);
  click("Add email");
  type("From", "joe@gmail.com");
  expect(screen.getByLabelText("Server")).toHaveValue("smtp.gmail.com");
  expect(screen.getByLabelText("Port")).toHaveValue("465");
  expect(screen.getByLabelText("User name")).toHaveValue("joe@gmail.com");
  expect(screen.getByText(/Google needs an app password here, not your normal one/)).toBeInTheDocument();
  click(/How to make one/);
  expect(mockInvoke).toHaveBeenCalledWith("link_open", expect.objectContaining({ url: "https://support.google.com/accounts/answer/185833" }));
  type("From", "joe@icloud.com");
  expect(screen.getByLabelText("Server")).toHaveValue("smtp.mail.me.com");
  expect(screen.getByLabelText("Port")).toHaveValue("587");
  type("From", "joe@example.com");
  expect(screen.getByLabelText("Server")).toHaveValue("");
  type("Server", "mail.example.com");
  type("From", "joe@gmail.com");
  expect(screen.getByLabelText("Server")).toHaveValue("mail.example.com");
});

test("Microsoft's end of password sign-in is said before anything is sent", async () => {
  await show([]);
  click("Add email");
  type("From", "joe@hotmail.com");
  expect(screen.getByLabelText("Server")).toHaveValue("smtp-mail.outlook.com");
  expect(screen.getByText(/Outlook.com no longer lets apps like this one sign in with a password/)).toBeInTheDocument();
  type("From", "joe@example.com");
  expect(screen.queryByText(/Outlook.com/)).toBeNull();
  type("Server", "SMTP.office365.com ");
  expect(screen.getByText(/works only if whoever runs yours still allows it/)).toBeInTheDocument();
});

test("email is saved after its test, with all kinds as all", async () => {
  const calls = await show([]);
  click("Add email");
  expect(saving()).toBeDisabled();
  type("From", "joe@gmail.com");
  addTo("ann@example.com");
  addTo("bob@example.com");
  expect(saving()).toBeDisabled();
  type("Password", "abcd efgh");
  fireEvent.click(saving());
  await told("Saved. A test went out to ann@example.com and 1 more.");
  expect(calls("channel_save")).toEqual([
    {
      channel: { id: null, kind: "email", name: "Email", kinds: ["all"], settings: { host: "smtp.gmail.com", port: 465, user: "joe@gmail.com", from: "joe@gmail.com", to: ["ann@example.com", "bob@example.com"], sign: true, ends: "", chat: "", chat_name: "", bot: "" } },
      secret: "abcd efgh",
      test: true,
    },
  ]);
  expect(screen.queryByRole("dialog")).toBeNull();
  click("Add email");
  expect(screen.getByLabelText("Password")).toHaveValue("");
});

test("a refused test keeps the dialog open, says why, and only then can it be saved without one", async () => {
  let refuse = true;
  const calls = await show([], {
    channel_save: () => {
      if (refuse) throw "Slack doesn't know this address. Make a new one.";
    },
  });
  click("Add Slack");
  expect(screen.getByLabelText("Webhook address")).toHaveAttribute("type", "password");
  expect(screen.queryByRole("button", { name: "Save without a test" })).toBeNull();
  type("Webhook address", "https://hooks.slack.com/services/T/B/x");
  fireEvent.click(saving());
  await waitFor(() => expect(within(screen.getByRole("dialog")).getByRole("alert")).toHaveTextContent("Slack doesn't know this address. Make a new one."));
  await waitFor(() => expect(saving()).toHaveFocus());
  refuse = false;
  click("Save without a test");
  await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
  expect(calls("channel_save").map((c) => c.test)).toEqual([true, false]);
});

test("the kinds that are ticked are the ones asked for, and none is not allowed", async () => {
  const calls = await show([place(3, "discord", { kinds: ["certificate", "domain", "broke", "missed"] })]);
  pick(/^More for Discord/, "Edit");
  const box = (name: string) => screen.getByRole("checkbox", { name });
  expect(box("Down and back up")).not.toBeChecked();
  expect(box("Certificates and domains")).toBeChecked();
  fireEvent.click(box("Updates"));
  fireEvent.click(box("Certificates and domains"));
  expect(screen.getByText("Choose at least one kind of alert.")).toBeInTheDocument();
  expect(saving()).toBeDisabled();
  fireEvent.click(box("Down and back up"));
  fireEvent.click(box("Updates"));
  fireEvent.click(saving());
  await told(/^Saved\. A test/);
  expect(calls("channel_save")[0]).toMatchObject({ channel: { id: 3, kinds: ["down", "broke", "missed", "looks"] }, secret: null });
});

test("editing never shows the secret, and another server asks for the password again", async () => {
  await show([place(1, "email")]);
  pick(/^More for Email/, "Edit");
  expect(screen.getByLabelText("Password")).toHaveValue("");
  expect(screen.getByText("Saved. Type a new one to change it.")).toBeInTheDocument();
  expect(saving()).toBeEnabled();
  type("Server", "mail.evil.example");
  expect(screen.getByText(/Type the password again/)).toBeInTheDocument();
  expect(saving()).toBeDisabled();
  type("Password", "new");
  expect(saving()).toBeEnabled();
});

test("the switch, a test and delete", async () => {
  const calls = await show([place(2, "slack")], {
    channel_test: () => {
      throw "Slack didn't answer.";
    },
  });
  fireEvent.click(screen.getByRole("switch", { name: "Send alerts to Slack, ends in …x4Tq" }));
  await told("No more alerts to Slack.");
  expect(calls("channel_set_on")).toEqual([{ id: 2, on: false }]);
  await waitFor(() => expect(screen.getByRole("switch")).toBeEnabled());
  pick(/^More for Slack/, "Send a test");
  await told("Slack didn't answer.");
  pick(/^More for Slack/, "Delete");
  const ask = screen.getByRole("dialog", { name: "Stop sending alerts to Slack?" });
  expect(ask).toHaveTextContent("The address is deleted.");
  expect(calls("channel_delete")).toEqual([]);
  await act(async () => void fireEvent.click(within(ask).getByRole("button", { name: "Delete" })));
  expect(calls("channel_delete")).toEqual([{ id: 2 }]);
});

const BOT = { name: "Shop alerts", bot: "shop_alerts_bot", link: "https://t.me/shop_alerts_bot?start=c0de", group_link: "https://t.me/shop_alerts_bot?startgroup=c0de", blocked: null };
const TOKEN = "123456789:s3cret-Telegram_Token-AAAA";
const check = async () => {
  type("Bot token", TOKEN);
  await act(async () => click("Check the token"));
};

test("Telegram: the token is checked and dropped, the chat is found and confirmed, then saved", async () => {
  let found = (_: unknown) => {};
  const calls = await show([], { telegram_start: () => BOT, telegram_wait: () => new Promise((ok) => (found = ok)) });
  click("Add Telegram");
  expect(screen.getByLabelText("Bot token")).toHaveAttribute("type", "password");
  await check();
  expect(calls("telegram_start")).toEqual([{ token: TOKEN, id: null }]);
  await waitFor(() => expect(screen.getByRole("radio", { name: "Only me" })).toHaveFocus());
  expect(screen.queryByLabelText("Bot token")).toBeNull();
  expect(document.body.innerHTML).not.toContain("s3cret");
  expect(saving()).toBeDisabled();
  fireEvent.click(screen.getByRole("radio", { name: "A group" }));
  click("Open Telegram");
  expect(calls("link_open")[0]).toMatchObject({ url: BOT.group_link });
  expect(screen.getByText(/Waiting for the group/)).toBeInTheDocument();
  await act(async () => found({ state: "found", chat: "-4242", chat_name: "Shop team", group: true }));
  // Found is not chosen.
  expect(screen.getByText("Shop team")).toBeInTheDocument();
  expect(saving()).toBeDisabled();
  await waitFor(() => expect(screen.getByRole("button", { name: "Yes, use this chat" })).toHaveFocus());
  click("Yes, use this chat");
  fireEvent.click(saving());
  await told("Saved. A test went out to Shop team.");
  expect(calls("channel_save")).toEqual([
    {
      channel: { id: null, kind: "telegram", name: "Telegram", kinds: ["all"], settings: expect.objectContaining({ chat: "-4242", chat_name: "Shop team", bot: "shop_alerts_bot", sign: true }) },
      secret: null,
      test: true,
    },
  ]);
  await waitFor(() => expect(calls("telegram_stop").length).toBeGreaterThan(0));
});

test("Telegram: a wrong token says so, and a late answer to a closed or changed step changes nothing", async () => {
  let answer: () => unknown = () => {
    throw "Telegram doesn't know this bot token.";
  };
  let found = (_: unknown) => {};
  await show([], { telegram_start: () => answer(), telegram_wait: () => new Promise((ok) => (found = ok)) });
  click("Add Telegram");
  await check();
  expect(screen.getByText("Telegram doesn't know this bot token.")).toBeInTheDocument();
  expect(screen.getByLabelText("Bot token")).toHaveAttribute("aria-invalid", "true");
  answer = () => BOT;
  await check();
  click("Open Telegram");
  fireEvent.click(screen.getByRole("radio", { name: "A channel, or by its ID" }));
  await act(async () => found({ state: "found", chat: "1", chat_name: "Late", group: false }));
  expect(screen.queryByText("Late")).toBeNull();
  type("Chat ID", "@bakery_news");
  expect(saving()).toBeEnabled();
});

test("Telegram: nothing came, and it can be tried again; a webhook leaves the chat ID", async () => {
  const looks: unknown[] = [{ state: "timed_out" }, { state: "blocked", why: "webhook" }];
  const calls = await show([], { telegram_start: () => BOT, telegram_wait: () => looks.shift() });
  click("Add Telegram");
  await check();
  await act(async () => click("Open Telegram"));
  expect(screen.getByText(/Nothing came from Telegram/)).toBeInTheDocument();
  await act(async () => click("Try again"));
  expect(calls("telegram_wait")).toHaveLength(2);
  expect(screen.getByText(/already hands its messages to another program/)).toBeInTheDocument();
  expect(screen.queryByRole("button", { name: "Open Telegram" })).toBeNull();
  expect(screen.getByLabelText("Chat ID")).toBeInTheDocument();
});

test("Telegram: a row says which chat, and editing keeps the bot or finds another chat with it", async () => {
  const calls = await show([place(4, "telegram"), place(5, "telegram", { name: "On call", settings: { ...place(5, "telegram").settings, chat: "@news", chat_name: "" } })], { telegram_start: () => BOT });
  const rows = within(screen.getByRole("list", { name: "Where alerts go" })).getAllByRole("listitem");
  expect(rows[0]).toHaveTextContent("Telegramto Shop team");
  expect(rows[1]).toHaveTextContent("On callTelegram, to @news");
  pick(/^More for Telegram, to Shop team/, "Edit");
  expect(screen.getByText(/sent by @shop_alerts_bot/)).toBeInTheDocument();
  expect(saving()).toBeEnabled();
  await act(async () => click("Choose another chat"));
  expect(calls("telegram_start")).toEqual([{ token: null, id: 4 }]);
  expect(saving()).toBeDisabled();
  click("Close without saving");
  pick(/^More for Telegram, to Shop team/, "Delete");
  expect(screen.getByRole("dialog")).toHaveTextContent("The bot's token is deleted from this computer. The bot itself stays in Telegram.");
});
