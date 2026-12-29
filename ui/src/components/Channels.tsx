// SPDX-License-Identifier: GPL-3.0-or-later
// Alerts outside the app: where they go, how that went, and the dialogs to add or change a place.
import { useEffect, useId, useRef, useState } from "react";
import { api, useChannels, type Channel, type ChannelKind } from "../api";
import { ago, day, time } from "../format";
import { Menu, TagInput } from "./controls";
import { Skeleton, toast } from "./feedback";
import type { GlyphName } from "./ui";
import { Button, Glyph, Status } from "./ui";
import { Sheet } from "./Sheet";
import { TelegramSteps } from "./Telegram";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });

const SERVICE: Record<ChannelKind, { name: string; icon: GlyphName }> = {
  email: { name: "Email", icon: "mail" },
  slack: { name: "Slack", icon: "message" },
  discord: { name: "Discord", icon: "message" },
  telegram: { name: "Telegram", icon: "send" },
};

/** What can be chosen, and the core's alert kinds behind each. All of them is saved as "all", so later kinds come too. */
const GROUPS: [string, string[]][] = [
  ["Down and back up", ["down"]],
  ["Vulnerabilities", ["vulnerability"]],
  ["Certificates and domains", ["certificate", "domain"]],
  ["Sign-in needed", ["sign_in"]],
  ["Updates", ["broke", "missed", "looks"]],
  ["Backups", ["backup"]],
  ["Client reports", ["report"]],
];

const WEBHOOK = {
  slack: {
    begins: "https://hooks.slack.com/services/",
    how: "On Slack's apps page, make an app from scratch and turn on Incoming Webhooks. Add a webhook to your workspace, pick a channel, and copy the address.",
    more: "https://docs.slack.dev/messaging/sending-messages-using-incoming-webhooks/",
  },
  discord: {
    begins: "https://discord.com/api/webhooks/",
    how: "In Discord, open Server Settings, then Integrations, then Webhooks. Make one, pick a channel, and copy its URL.",
    more: "https://support.discord.com/hc/en-us/articles/228383668-Intro-to-Webhooks",
  },
};

type Provider = { host: string; port: number; note: string; link?: string };
const PROVIDERS: [RegExp, Provider][] = [
  [/^(gmail|googlemail)\.com$/, { host: "smtp.gmail.com", port: 465, note: "Google needs an app password here, not your normal one.", link: "https://support.google.com/accounts/answer/185833" }],
  [/^(icloud|me|mac)\.com$/, { host: "smtp.mail.me.com", port: 587, note: "Apple needs an app-specific password here, not your normal one." }],
  [/^(yahoo\.[a-z.]+|ymail\.com)$/, { host: "smtp.mail.yahoo.com", port: 465, note: "Yahoo needs an app password here, not your normal one." }],
  [/^fastmail\.(com|fm)$/, { host: "smtp.fastmail.com", port: 465, note: "Fastmail needs an app password here, not your normal one." }],
  [/^(outlook|hotmail|live|msn)\.com$/, { host: "smtp-mail.outlook.com", port: 587, note: "Outlook.com no longer lets apps like this one sign in with a password. Use another mail server, Slack, Discord or Telegram." }],
];
// A business address doesn't show whose server it is; the server's name does.
const MICROSOFT_365: Provider = { host: "smtp.office365.com", port: 587, note: "Microsoft 365 is ending password sign-in for sending mail. It works only if whoever runs yours still allows it." };
const providerOf = (from: string) => {
  const domain = from.split("@")[1]?.trim().toLowerCase() ?? "";
  return PROVIDERS.find(([is]) => is.test(domain))?.[1];
};

const list = (l: string[]) => (l.length > 1 ? `${l[0]} and ${l.length - 1} more` : (l[0] ?? ""));
const where = (c: Channel) => {
  if (c.kind === "email") return `to ${list(c.settings.to)}`;
  const service = SERVICE[c.kind].name;
  // Its name says it already.
  const first = c.name.startsWith(service) ? "" : `${service}, `;
  return c.kind === "telegram" ? `${first}to ${c.settings.chat_name || c.settings.chat}` : `${first}ends in …${c.settings.ends}`;
};

function How({ c }: { c: Channel }) {
  if (!c.on) return c.error ? <Status tone="danger">Stopped: {c.error}</Status> : <Status tone="unknown">Off</Status>;
  if (c.offline) return <Status tone="unknown">Waits until this computer is online.</Status>;
  if (c.next_at) {
    const soon = new Date(c.next_at * 1000).toDateString() === new Date().toDateString();
    return (
      <Status tone="warning">
        Trying again at {soon ? time(c.next_at) : `${time(c.next_at)} on ${day(c.next_at)}`}. {c.error}
      </Status>
    );
  }
  if (c.error) return <Status tone="warning">{c.error}</Status>;
  return c.last_ok ? <Status tone="ok">Works, last sent {ago(c.last_ok)}</Status> : <Status tone="unknown">Not tried yet</Status>;
}

export function Channels() {
  const { data, error, reload } = useChannels();
  const [form, setForm] = useState<Channel | ChannelKind | null>(null);
  const [gone, setGone] = useState<Channel | null>(null);
  const [busy, setBusy] = useState<number | null>(null);
  const act = async (c: Channel, what: () => Promise<unknown>, done: string) => {
    setBusy(c.id);
    await what().then(() => toast(done), fail);
    reload();
    setBusy(null);
  };
  return (
    <>
      <p className="hint">
        Get the same alerts by email, Slack, Discord or Telegram. They leave from this computer, so it must be on with WP Sites HQ running. For alerts day
        and night, use an outside monitor too.
      </p>
      {error && !data ? (
        <div className="row acts-row" role="alert">
          <span className="err">This list didn&rsquo;t load. {error}</span>
          <Button small onClick={reload}>
            Try again
          </Button>
        </div>
      ) : !data ? (
        <Skeleton label="Reading where alerts go…" rows={1} />
      ) : (
        <>
          {data.length > 0 && (
            <ul className="chans" aria-label="Where alerts go">
              {data.map((c) => (
                <li key={c.id}>
                  <Glyph name={SERVICE[c.kind].icon} />
                  <div>
                    <b>{c.name}</b>
                    <span>{where(c)}</span>
                    <How c={c} />
                  </div>
                  <input
                    type="checkbox"
                    role="switch"
                    aria-label={`Send alerts to ${c.name}, ${where(c)}`}
                    checked={c.on}
                    disabled={busy === c.id}
                    onChange={(e) => {
                      const on = e.target.checked;
                      act(c, () => api.setChannelOn(c.id, on), on ? `New alerts go to ${c.name} from now on.` : `No more alerts to ${c.name}.`);
                    }}
                  />
                  <Menu
                    small
                    className="icon-btn"
                    label={`More for ${c.name}, ${where(c)}`}
                    items={[
                      { label: "Edit", run: () => setForm(c) },
                      { label: "Send a test", disabled: busy === c.id, run: () => act(c, () => api.testChannel(c.id), `A test went out to ${c.name}.`) },
                      { label: "Delete", danger: true, run: () => setGone(c) },
                    ]}
                  />
                </li>
              ))}
            </ul>
          )}
          <div className="row acts-row">
            {(Object.keys(SERVICE) as ChannelKind[]).map((k) => (
              <Button small key={k} onClick={() => setForm(k)}>
                Add {k === "email" ? "email" : SERVICE[k].name}
                <Glyph name={SERVICE[k].icon} />
              </Button>
            ))}
          </div>
        </>
      )}
      {form && <Form of={form} onClose={() => setForm(null)} onSaved={reload} />}
      {gone && (
        <Sheet
          dialog
          title={`Stop sending alerts to ${gone.name}?`}
          onClose={() => setGone(null)}
          footer={
            <>
              <Button onClick={() => setGone(null)}>Keep it</Button>
              <Button
                kind="danger"
                onClick={() => {
                  setGone(null);
                  act(gone, () => api.deleteChannel(gone.id), `Deleted ${gone.name}.`);
                }}
              >
                Delete
              </Button>
            </>
          }
        >
          <p className="help-text">{gone.kind === "email" ? "The mail server's password is deleted from this computer." : gone.kind === "telegram" ? "The bot's token is deleted from this computer. The bot itself stays in Telegram." : "The address is deleted."}</p>
        </Sheet>
      )}
    </>
  );
}

function Form({ of, onClose, onSaved }: { of: Channel | ChannelKind; onClose: () => void; onSaved: () => void }) {
  const was = typeof of === "string" ? null : of;
  const kind = was?.kind ?? (of as ChannelKind);
  const mail = kind === "email";
  const { name: service, icon } = SERVICE[kind];
  const [name, setName] = useState(was?.name ?? service);
  const [s, setS] = useState(() => {
    const { port, ...rest } = was?.settings ?? { host: "", port: 465, user: "", from: "", to: [], sign: true, ends: "", chat: "", chat_name: "", bot: "" };
    return { ...rest, port: String(port || 465) };
  });
  const [groups, setGroups] = useState(() => GROUPS.map(([, kinds]) => !was || was.kinds.includes("all") || kinds.some((k) => was.kinds.includes(k))));
  // Only here, and gone with the dialog.
  const [secret, setSecret] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [tried, setTried] = useState(false);
  const says = useRef<HTMLParagraphElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  const id = useId();
  useEffect(() => {
    if (!error) return;
    // The button was off while it sent, so it lost its focus.
    go.current?.focus({ preventScroll: true });
    says.current?.scrollIntoView?.({ block: "nearest" });
  }, [error]);

  const provider = !mail ? undefined : s.host.trim().toLowerCase() === MICROSOFT_365.host ? MICROSOFT_365 : providerOf(s.from);
  // The server and user name follow the address until someone types their own.
  const from = (v: string) => {
    const before = providerOf(s.from);
    const next = providerOf(v);
    const own = s.host !== "" && s.host !== before?.host;
    setS({
      ...s,
      from: v,
      user: s.user === "" || s.user === s.from ? v : s.user,
      ...(own ? {} : { host: next?.host ?? "", port: String(next?.port ?? (before ? 465 : s.port)) }),
    });
  };
  const moved = !!was && mail && (s.host.trim().toLowerCase() !== was.settings.host || s.user.trim() !== was.settings.user);
  const local = ["localhost", "127.0.0.1", "::1"].includes(s.host.trim().toLowerCase());
  const missing = !groups.some(Boolean)
    ? "Choose at least one kind of alert."
    : mail
      ? !s.from.trim() || !s.to.length || !s.host.trim() || !s.port.trim() || (!local && !s.user.trim()) || (!secret && (!was || moved) && !(local && !s.user.trim()))
      : kind === "telegram"
        ? !s.chat.trim()
        : !secret.trim() && !was;

  const save = async (test: boolean) => {
    setBusy(true);
    setError("");
    const kinds = groups.every(Boolean) ? ["all"] : GROUPS.flatMap(([, k], i) => (groups[i] ? k : []));
    // A port that is no number is refused by the core, in words.
    const port = /^\d{1,5}$/.test(s.port.trim()) && Number(s.port) < 65536 ? Number(s.port) : 0;
    try {
      await api.saveChannel({ id: was?.id ?? null, kind, name, settings: { ...s, port }, kinds }, secret || null, test);
      onSaved();
      toast(test ? `Saved. A test went out to ${mail ? list(s.to) : (kind === "telegram" && s.chat_name) || name.trim() || service}.` : "Saved.");
      onClose();
    } catch (e) {
      setError(String(e));
      setTried(true);
      setBusy(false);
    }
  };

  const kept = !was || moved ? null : "Saved. Type a new one to change it.";
  const lock = (
    <small className="lockline" id={`${id}-kept`}>
      <Glyph name="lock" />
      <span>
        {kept && <b>{kept} </b>}
        Kept in this computer&rsquo;s keychain.
      </span>
    </small>
  );
  const named = (
    <label className="field">
      <span>Name</span>
      <input className="input" maxLength={40} value={name} onChange={(e) => setName(e.target.value)} />
    </label>
  );
  const box = { className: "input", spellCheck: false, autoComplete: "off", autoCapitalize: "none" } as const;
  return (
    <Sheet
      dialog
      title={was ? `Edit ${was.name}` : mail ? "Alerts by email" : `Alerts in ${service}`}
      icon={
        <span className="tile neutral">
          <Glyph name={icon} />
        </span>
      }
      intro={mail ? "Sent through your own mail server." : kind === "telegram" ? "Sent by a Telegram bot of your own." : `Sent to a ${service} channel you choose.`}
      onClose={onClose}
      footer={
        <>
          <Button onClick={onClose}>Close without saving</Button>
          {tried && (
            <Button disabled={busy || !!missing} onClick={() => save(false)}>
              Save without a test
            </Button>
          )}
          <Button ref={go} kind="primary" arrow disabled={busy || !!missing} onClick={() => save(true)}>
            {busy ? "Sending a test…" : "Save and send a test"}
          </Button>
        </>
      }
    >
      <div className="chanf">
        {mail ? (
          <>
            <label className="field">
              <span>From</span>
              <input {...box} type="email" placeholder="you@example.com" value={s.from} onChange={(e) => from(e.target.value)} />
            </label>
            <div className="field">
              <span id={`${id}-to`}>To</span>
              <TagInput label="To" noun="address" placeholder={s.to.length ? "Add another" : "Type an address and press Enter"} describedBy={`${id}-to-d`} value={s.to} onChange={(to) => setS({ ...s, to: to.slice(0, 10) })} />
              <small id={`${id}-to-d`}>Up to 10. Each of them sees the others.</small>
            </div>
            <div className="chanf-server">
              <label className="field">
                <span>Server</span>
                <input {...box} placeholder="smtp.example.com" value={s.host} onChange={(e) => setS({ ...s, host: e.target.value })} />
              </label>
              <div className="field">
                <label className="field">
                  <span>Port</span>
                  <input {...box} inputMode="numeric" aria-describedby={`${id}-port`} value={s.port} onChange={(e) => setS({ ...s, port: e.target.value })} />
                </label>
                <small id={`${id}-port`}>465 or 587</small>
              </div>
            </div>
            <label className="field">
              <span>User name</span>
              <input {...box} placeholder="Often the same as From" value={s.user} onChange={(e) => setS({ ...s, user: e.target.value })} />
            </label>
            {provider && (
              <p className="callout">
                <Glyph name="info" />
                <span>
                  {provider.note}{" "}
                  {provider.link && (
                    <button type="button" className="golink" onClick={() => api.openLink(provider.link!).catch(fail)}>
                      How to make one
                      <Glyph name="external" />
                    </button>
                  )}
                </span>
              </p>
            )}
            <div className="field">
              <label className="field">
                <span>Password</span>
                <input {...box} type="password" autoComplete="new-password" aria-describedby={`${id}-kept`} value={secret} onChange={(e) => setSecret(e.target.value)} />
              </label>
              {lock}
              {moved && <small role="status">Type the password again: the server or the user name is another one now.</small>}
            </div>
          </>
        ) : kind === "telegram" ? (
          <>
            <TelegramSteps of={was?.id ?? null} value={s} onChange={(to) => setS((now) => ({ ...now, ...to }))} />
            {named}
          </>
        ) : (
          <>
            {named}
            <div className="field">
              <label className="field">
                <span>Webhook address</span>
                <input {...box} type="password" autoComplete="new-password" placeholder={kept ? "" : `${WEBHOOK[kind].begins}…`} aria-describedby={`${id}-kept`} value={secret} onChange={(e) => setSecret(e.target.value)} />
              </label>
              {lock}
            </div>
            <div className="callout">
              <Glyph name="info" />
              <span>
                <b>Where do I make one?</b> {WEBHOOK[kind].how}{" "}
                <button type="button" className="golink" onClick={() => api.openLink(WEBHOOK[kind].more).catch(fail)}>
                  Read {service}&rsquo;s steps
                  <Glyph name="external" />
                </button>
              </span>
            </div>
          </>
        )}
        <fieldset className="field">
          <legend>Which alerts</legend>
          <div className="chanf-kinds">
            {GROUPS.map(([label], i) => (
              <label className="row check" key={label}>
                <input type="checkbox" checked={groups[i]} onChange={(e) => setGroups(groups.map((g, n) => (n === i ? e.target.checked : g)))} />
                <span>{label}</span>
              </label>
            ))}
          </div>
        </fieldset>
        <label className="row check">
          <input type="checkbox" checked={s.sign} onChange={(e) => setS({ ...s, sign: e.target.checked })} />
          <span>End each message with this computer&rsquo;s name</span>
        </label>
        <p className="err reserve" role="alert" ref={says}>
          {error || (typeof missing === "string" ? missing : "")}
        </p>
      </div>
    </Sheet>
  );
}
