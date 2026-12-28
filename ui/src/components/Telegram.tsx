// SPDX-License-Identifier: GPL-3.0-or-later
// The steps to alerts in Telegram: a bot of the person's own, and the chat it writes in.
import { useEffect, useId, useRef, useState } from "react";
import { api, type ChannelSettings, type TelegramBlocked, type TelegramBot } from "../api";
import { toast } from "./feedback";
import { Button, Glyph } from "./ui";

const BOTFATHER = "https://t.me/BotFather";
const BLOCKED: Record<TelegramBlocked, string> = {
  webhook: "This bot already hands its messages to another program (a webhook), so WP Sites HQ can't see which chat you pick. Nothing about the bot was changed. Type the chat's ID, or use a bot made only for this.",
  full: "Many messages for another program wait at this bot, so WP Sites HQ can't see yours without taking them away. Type the chat's ID, or use a bot made only for this.",
};
type Way = "me" | "group" | "hand";
type Chat = Pick<ChannelSettings, "chat" | "chat_name">;
type Mine = Pick<ChannelSettings, "chat" | "chat_name" | "bot">;
type Look = { is: "idle" | "waiting" | "late" } | { is: "failed"; why: string } | ({ is: "found"; group: boolean } & Chat);
const NONE: Chat = { chat: "", chat_name: "" };
const openLink = (url: string) => api.openLink(url).catch((e) => toast(String(e), { tone: "danger" }));

/** `value.chat` is empty until a chat is chosen. The token goes to the core once, and is kept there until the dialog closes. */
export function TelegramSteps({ of, value, onChange }: { of: number | null; value: Mine; onChange: (to: Partial<Mine>) => void }) {
  // Editing begins with what is saved.
  const [saved, setSaved] = useState(of !== null);
  const [bot, setBot] = useState<TelegramBot | null>(null);
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [way, setWay] = useState<Way>("me");
  const [look, setLook] = useState<Look>({ is: "idle" });
  const id = useId();
  const next = useRef<HTMLDivElement>(null);
  // An answer to what was asked before the last change says nothing any more.
  const turn = useRef(0);
  const open = useRef(false);
  useEffect(() => {
    open.current = true;
    return () => {
      open.current = false;
      turn.current++;
      api.telegramStop().catch(() => {});
    };
  }, []);
  // The button that was pressed is gone: focus goes on to what is there now.
  const [moved, setMoved] = useState(0);
  useEffect(() => {
    if (moved) next.current?.querySelector<HTMLElement>("[data-next]")?.focus();
  }, [moved]);

  const start = async (typed: string | null) => {
    const mine = ++turn.current;
    setBusy(true);
    setError("");
    try {
      const b = await api.telegramStart(typed, of);
      if (!open.current) return void api.telegramStop().catch(() => {});
      if (mine !== turn.current) return;
      setToken("");
      setSaved(false);
      setBot(b);
      setLook({ is: "idle" });
      if (b.blocked) setWay("hand");
      onChange({ ...NONE, bot: b.bot });
      setMoved((n) => n + 1);
    } catch (e) {
      if (mine === turn.current) setError(String(e));
    } finally {
      if (mine === turn.current) setBusy(false);
    }
  };
  const wait = async () => {
    const mine = ++turn.current;
    setLook({ is: "waiting" });
    try {
      const r = await api.telegramWait();
      if (mine !== turn.current || r.state === "stopped") return;
      if (r.state === "found") {
        setLook({ is: "found", chat: r.chat, chat_name: r.chat_name, group: r.group });
        setMoved((n) => n + 1);
      } else if (r.state === "blocked") {
        setBot((b) => b && { ...b, blocked: r.why });
        setWay("hand");
        setLook({ is: "idle" });
      } else setLook({ is: "late" });
    } catch (e) {
      if (mine === turn.current) setLook({ is: "failed", why: String(e) });
    }
  };
  const choose = (w: Way) => {
    turn.current++;
    setWay(w);
    setLook({ is: "idle" });
    onChange(NONE);
  };
  const otherBot = () => {
    turn.current++;
    setSaved(false);
    setBot(null);
    setError("");
    onChange({ ...NONE, bot: "" });
    setMoved((n) => n + 1);
  };

  const chosen = value.chat && way !== "hand";
  const link = bot && (way === "group" ? bot.group_link : bot.link);
  const box = { className: "input", spellCheck: false, autoComplete: "off", autoCapitalize: "none" } as const;

  if (saved)
    return (
      <div className="field">
        <span>Where alerts go</span>
        <p className="tg-is">
          <span>
            <b>{value.chat_name || value.chat}</b>
            {value.bot && `, sent by @${value.bot}`}
          </span>
        </p>
        <div className="row acts-row">
          <Button small disabled={busy} onClick={() => start(null)}>
            {busy ? "Asking Telegram…" : "Choose another chat"}
          </Button>
          <Button small disabled={busy} onClick={otherBot}>
            Use another bot
          </Button>
        </div>
        <p className="err" role="alert">
          {error}
        </p>
      </div>
    );
  return (
    <div ref={next}>
      <ol className="tg">
        <li>
          <h3>Make a bot</h3>
          {bot ? (
            <p className="tg-is">
              <Glyph name="check-circle" />
              <span>
                <b>{bot.name}</b>, @{bot.bot}{" "}
                <button type="button" className="golink" onClick={otherBot}>
                  Use another bot
                </button>
              </span>
            </p>
          ) : (
            <>
              <p>
                In Telegram, write <b>/newbot</b> to @BotFather and answer its questions. It gives you a token: paste it here.{" "}
                <button type="button" className="golink" onClick={() => openLink(BOTFATHER)}>
                  Open @BotFather
                  <Glyph name="external" />
                </button>
              </p>
              <div className="field">
                <label htmlFor={`${id}-t`}>Bot token</label>
                <div className="tg-token">
                  <input
                    {...box}
                    data-next
                    id={`${id}-t`}
                    type="password"
                    autoComplete="new-password"
                    aria-invalid={!!error}
                    aria-describedby={`${id}-k ${id}-e`}
                    value={token}
                    onChange={(e) => setToken(e.target.value)}
                    onKeyDown={(e) => e.key === "Enter" && token.trim() && !busy && start(token)}
                  />
                  <Button disabled={busy || !token.trim()} onClick={() => start(token)}>
                    {busy ? "Checking…" : "Check the token"}
                  </Button>
                </div>
                <small className="lockline" id={`${id}-k`}>
                  <Glyph name="lock" />
                  Kept in this computer&rsquo;s keychain.
                </small>
                <p className="err" role="alert" id={`${id}-e`}>
                  {error}
                </p>
              </div>
            </>
          )}
        </li>
        <li className={bot ? undefined : "later"}>
          <h3 id={`${id}-w`}>Choose the chat</h3>
          {bot && (
            <>
              {bot.blocked && (
                <p className="callout warning" role="status">
                  <Glyph name="alert" />
                  <span>{BLOCKED[bot.blocked]}</span>
                </p>
              )}
              {!bot.blocked && (
                <div className="tg-ways" role="radiogroup" aria-labelledby={`${id}-w`}>
                  {(
                    [
                      ["me", "Only me"],
                      ["group", "A group"],
                      ["hand", "A channel, or by its ID"],
                    ] as [Way, string][]
                  ).map(([w, label]) => (
                    <label className="row check" key={w}>
                      <input type="radio" name={`${id}-way`} data-next={way === w && look.is === "idle" ? true : undefined} checked={way === w} onChange={() => choose(w)} />
                      <span>{label}</span>
                    </label>
                  ))}
                </div>
              )}
              {way === "hand" ? (
                <div className="field">
                  <label htmlFor={`${id}-c`}>Chat ID</label>
                  <input {...box} id={`${id}-c`} data-next={bot.blocked ? true : undefined} placeholder="-1001234567890 or @mychannel" aria-describedby={`${id}-cd`} value={value.chat} onChange={(e) => onChange({ chat: e.target.value, chat_name: "" })} />
                  <small id={`${id}-cd`}>For a channel, its public name works too, and the bot must be an administrator there. In a group, add the bot first. For a chat with you, press Start there first.</small>
                </div>
              ) : (
                <>
                  {!chosen && look.is !== "found" && (
                    <>
                      <p>{way === "group" ? "Telegram asks which group to add the bot to." : "Press Start in the chat that opens."} This dialog then shows the chat.</p>
                      <Button
                        disabled={look.is === "waiting"}
                        onClick={() => {
                          openLink(link!);
                          wait();
                        }}
                      >
                        Open Telegram
                        <Glyph name="external" />
                      </Button>
                    </>
                  )}
                  <div role="status" className="tg-look">
                    {look.is === "waiting" && (
                      <p className="tg-is">
                        <Glyph name="clock" />
                        <span>
                          Waiting for {way === "group" ? "the group" : "you to press Start"}, for up to 3 minutes.{" "}
                          <button type="button" className="golink" onClick={() => openLink(link!)}>
                            Open Telegram again
                          </button>
                        </span>
                      </p>
                    )}
                    {(look.is === "late" || look.is === "failed") && (
                      <div className="callout warning">
                        <Glyph name="alert" />
                        <span>
                          {look.is === "failed" ? look.why : "Nothing came from Telegram. If another program uses this bot too, it may have taken the message: then type the chat's ID."}{" "}
                          <button type="button" className="golink" onClick={wait}>
                            Try again
                          </button>
                        </span>
                      </div>
                    )}
                    {look.is === "found" && !chosen && (
                      <div className="callout">
                        <Glyph name={look.group ? "users" : "user"} />
                        <div>
                          <p>
                            Found <b>{look.chat_name || look.chat}</b>
                            {look.group ? ", a group" : ", a chat with one person"}. Should alerts go there?
                          </p>
                          <div className="row acts-row">
                            <Button
                              small
                              data-next
                              onClick={() => {
                                onChange({ chat: look.chat, chat_name: look.chat_name });
                                setMoved((n) => n + 1);
                              }}
                            >
                              Yes, use this chat
                            </Button>
                            <Button small disabled={busy} onClick={() => start(null)}>
                              No, choose again
                            </Button>
                          </div>
                        </div>
                      </div>
                    )}
                    {chosen && (
                      <p className="tg-is">
                        <Glyph name="check-circle" />
                        <span>
                          Alerts go to <b>{value.chat_name || value.chat}</b>.{" "}
                          <button type="button" className="golink" data-next disabled={busy} onClick={() => start(null)}>
                            Choose another chat
                          </button>
                        </span>
                      </p>
                    )}
                  </div>
                  <p className="err" role="alert">
                    {error}
                  </p>
                </>
              )}
            </>
          )}
        </li>
      </ol>
    </div>
  );
}
