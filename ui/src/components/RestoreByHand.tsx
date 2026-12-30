// SPDX-License-Identifier: GPL-3.0-or-later
// A restore of a site that can't be asked, while it waits for a person: to upload its file, to agree to what that found,
// or to type the password of a database again.
import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import { api, type DbChosen, type DbLogin, type DbTyped, type HandLook, type Restore } from "../api";
import { LET_FINISH, restoreSaid, until, untouched, when } from "../backups";
import { Skeleton, toast } from "./feedback";
import { NotBack } from "./LeaveOut";
import { Admins, Lost } from "./Restore";
import { Sheet } from "./Sheet";
import { Button, Glyph } from "./ui";

export const GUIDE = "https://github.com/joychetry/wp-sites-hq/blob/main/docs/restore-by-hand.md";
const fail = (e: unknown) => toast(String(e), { tone: "danger" });

export const Guide = ({ children = "How to restore by hand" }: { children?: ReactNode }) => (
  <button type="button" className="golink" onClick={() => api.openLink(GUIDE).catch(fail)}>
    {children}
  </button>
);

type Part = { restore: Restore; intro: string; onClose: () => void };

export function WaitingSheet(p: Part) {
  const { restore: r } = p;
  // A button is pressed once, until the core says what became of it.
  const [sent, setSent] = useState(false);
  useEffect(() => setSent(false), [r]);
  const press = (f: () => Promise<unknown>) => {
    setSent(true);
    f().then(
      () => setSent(false),
      (e) => (setSent(false), fail(e)),
    );
  };
  const more = { ...p, sent, press };
  return r.waits === "confirm" ? <Confirm {...more} /> : r.waits === "login" ? <Password {...more} /> : <Upload {...more} />;
}

type Press = Part & { sent: boolean; press: (f: () => Promise<unknown>) => void };

const Discard = ({ restore: r, sent, press }: Press) =>
  untouched(r) && (
    <Button className="ghost danger-text" disabled={sent} onClick={() => press(() => api.restoreDiscard(r.id))}>
      Discard
    </Button>
  );

const Said = ({ text }: { text: string }) =>
  text && (
    <div className="callout warning" role="alert">
      <Glyph name="alert" />
      <span className="rs-long">{text}</span>
    </div>
  );

function Upload(p: Press) {
  const { restore: r, sent, press } = p;
  const hand = r.hand!;
  const saved = !!hand.file;
  const inside = decodeURIComponent(new URL(hand.base).pathname).replace(/^\/+|\/+$/g, "");
  return (
    <Sheet
      dialog
      title={`Restore ${r.site_name}`}
      intro={p.intro}
      onClose={p.onClose}
      footer={
        <>
          <Discard {...p} />
          <Button kind="primary" arrow disabled={!saved || sent} onClick={() => press(() => api.restoreUploaded(r.id))}>
            I uploaded it
          </Button>
        </>
      }
    >
      <div className="rs">
        <Said text={r.message} />
        <p>
          <b>The site needs one file from you.</b> WP Sites HQ makes it, and you put it into the site&rsquo;s folder at your hosting.
        </p>
        <ol className="rs-todo">
          <li>
            <b>Save the restore file</b>
            {saved ? (
              <p>
                <span className="mono">{hand.file}</span>
                {hand.path && <> is in <span className="mono">{hand.path.slice(0, -hand.file.length - 1)}</span></>}. Its name must not change. If something like &ldquo;(1)&rdquo; gets added, save it again.
              </p>
            ) : (
              <p>Its name must not change afterwards.</p>
            )}
            <Button small kind={saved ? undefined : "primary"} disabled={sent} onClick={() => press(() => api.restoreSaveFile(r.id))}>
              {saved ? "Save the file again" : "Save the file"}
            </Button>
            {saved && <p className="dim-2">Saving it again makes a new one. Delete the one before from the site then.</p>}
          </li>
          <li>
            <b>Open the files of your hosting</b>
            <p>In cPanel, Plesk or hPanel that is the File Manager. An FTP program does it too.</p>
          </li>
          <li>
            <b>Go to the folder of the site</b>
            {hand.config_up ? (
              <p>
                It isn&rsquo;t the folder wp-config.php is in, but the one in it with <span className="mono">wp-admin</span> and <span className="mono">wp-includes</span>, or where those were.
              </p>
            ) : (
              <p>
                It is the one where <span className="mono">wp-config.php</span> is, or was. Often it is called <span className="mono">public_html</span>.
              </p>
            )}
            {inside && (
              <p>
                WordPress has a folder of its own on this site: <span className="mono">{inside}</span>.
              </p>
            )}
          </li>
          <li>
            <b>Upload the file there</b>
            {saved && (
              <p>
                Then it is at <span className="mono">{`${hand.base}/${hand.file}`}</span>.
              </p>
            )}
          </li>
        </ol>
        <p className="dim-2">
          The file works only with this app, for this site and this restore. When the restore is finished it deletes itself, and WP Sites HQ deletes the copy it saved.
          {saved && ` Until ${until(r.until)} it can be used to begin.`} <Guide />
        </p>
      </div>
    </Sheet>
  );
}

const FROM: Record<DbChosen["which"], string> = {
  site: "Named in the wp-config.php on the site.",
  backup: "Named in the wp-config.php of the backup.",
  typed: "You typed its login in.",
};

function Confirm(p: Press) {
  const { restore: r, sent, press } = p;
  const [look, setLook] = useState<HandLook | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [form, setForm] = useState(false);
  const [asking, setAsking] = useState(false);
  const ask = async (which: DbChosen["which"] | null = null, typed: DbTyped | null = null) => {
    setAsking(true);
    setError(null);
    try {
      const l = await api.restoreHandLook(r.id, which, typed);
      setLook(l);
      setForm(!l.database && !(l.site?.opens && l.backup?.opens));
    } catch (e) {
      setError(String(e));
    }
    setAsking(false);
  };
  useEffect(() => void ask(), [r.id, r.message]);
  const d = look?.database;
  const files = r.what === "files";
  const both = look?.site?.opens && look.backup?.opens && (look.site.name !== look.backup.name || look.site.host !== look.backup.host);
  const stop = !files && !!look?.files_only;
  return (
    <Sheet
      dialog
      title={`Restore ${r.site_name}`}
      intro={p.intro}
      onClose={p.onClose}
      footer={
        <>
          <Discard {...p} />
          <Button kind="danger" disabled={!d || form || asking || stop || sent} onClick={() => press(() => api.restoreConfirm(r.id, d!.name, d!.host))}>
            Restore {r.site_name}
          </Button>
        </>
      }
    >
      <div className="rs">
        <Said text={r.message} />
        {error && (
          <div className="callout danger with-act" role="alert">
            <Glyph name="alert" />
            <span>{error}</span>
            <Button small onClick={() => ask()}>
              Try again
            </Button>
          </div>
        )}
        {!look ? (
          !error && <Skeleton label="Looking at what is on the site" rows={4} />
        ) : (
          <>
            <p>
              <b>The file works. This is what it found.</b> Nothing is changed yet. If somebody broke into the site, make sure that this is your database.
            </p>
            <section className="rs-db" aria-label="The database">
              <h3>The database it goes into</h3>
              {both && (
                <fieldset className="rs-what">
                  <legend>The site and the backup name different ones. Which is right?</legend>
                  {(["site", "backup"] as const).map((k) => (
                    <label key={k}>
                      <input type="radio" name="restore-db" checked={d?.which === k} disabled={asking} onChange={() => ask(k)} />
                      <span>
                        <Db login={look[k]!} />
                        <small>
                          {FROM[k]} {look[k]!.tables ? `${look[k]!.tables.toLocaleString("en")} tables of the site are in it.` : "No tables of the site are in it."}
                        </small>
                      </span>
                    </label>
                  ))}
                </fieldset>
              )}
              {d && (!both || d.which === "typed") && (
                <div>
                  <Db login={d} />
                  <small>{FROM[d.which]}</small>
                </div>
              )}
              {look.error && <Said text={look.error} />}
              {form ? (
                <LoginForm look={look} busy={asking} onSend={(t) => ask("typed", t)} onBack={d ? () => setForm(false) : undefined} />
              ) : (
                <Button small disabled={asking} onClick={() => setForm(true)}>
                  Use another database
                </Button>
              )}
            </section>
            {d && !form && !asking && <Found look={look} d={d} r={r} />}
            {asking && <p role="status">Asking the database</p>}
          </>
        )}
      </div>
    </Sheet>
  );
}

const Db = ({ login: d }: { login: Pick<DbLogin, "name" | "host" | "user"> }) => (
  <b className="rs-long">
    <span className="mono">{d.name}</span> on <span className="mono">{d.host}</span>
  </b>
);

/** What a restore into this database takes away, puts there and leaves. */
function Found({ look, d, r }: { look: HandLook; d: DbChosen; r: Restore }) {
  const files = r.what === "files";
  const shown = look.others.slice(0, 5);
  if (!files && look.files_only) return <Said text={`${look.files_only} Discard this restore, and begin again with only the files.`} />;
  return (
    <>
      {files || look.tables > 0 ? (
        <Lost what={r.what} gained={look.gained} since={when(r.backup_at)} listed={look.left_out != null} />
      ) : (
        <p className="callout">
          <Glyph name="info" />
          <span>There are no tables of the site in this database, so nothing in it is lost.</span>
        </p>
      )}
      <NotBack left={r.what === "database" ? null : look.left_out} backup={r.backup_id} late="How many that is, you see when the restore is done." />
      <ul className="rs-list">
        {d.config !== "keep" && (
          <li>
            <b>A wp-config.php is put on the site.</b>{" "}
            {d.config === "backup"
              ? "It is the one of the backup. The one on the site is missing, or doesn't open this database."
              : d.config === "changed"
                ? "It is the one of the backup, with this login in it. That is the only place the password is written to."
                : "It is the one of the backup as it is: it takes its login from somewhere else on the server. Make sure that this is the same database."}
          </li>
        )}
        {look.outside.length > 0 && (
          <li>
            <b>{look.outside.length === 1 ? "A folder outside the WordPress folder is written to:" : "Folders outside the WordPress folder are written to:"}</b>{" "}
            <span className="mono rs-long">{look.outside.join(", ")}</span>. Make sure that nothing else belongs in there.
          </li>
        )}
        {!files && (
          <li>
            <Admins names={look.admins} there={look.tables > 0} />
          </li>
        )}
        {look.others.length > 0 && (
          <li>
            Tables that aren&rsquo;t this site&rsquo;s stay:{" "}
            <span className="mono rs-long">
              {shown.join(", ")}
              {look.others.length > shown.length && ` and ${look.others.length - shown.length} more`}
            </span>
            .
          </li>
        )}
        {!files && <li>Everybody signs in again, passwords for apps too, and WP Sites HQ as well.</li>}
      </ul>
      {!files && <p>{LET_FINISH}</p>}
      <p className="dim-2">At the end visitors see a maintenance page for a short time. After that you have 24 hours to undo it.</p>
    </>
  );
}

function LoginForm({ look, busy, onSend, onBack }: { look: HandLook; busy: boolean; onSend: (t: DbTyped) => void; onBack?: () => void }) {
  const known = look.typed ?? look.backup ?? look.site;
  const [t, setT] = useState<DbTyped>({ name: known?.name ?? "", user: known?.user ?? "", password: "", host: known?.host ?? "localhost" });
  const tried = (["typed", "site", "backup"] as const).filter((k) => look[k] && !look[k]!.opens);
  const field = (key: keyof DbTyped, label: string, type = "text") => (
    <label className="field">
      <span className="field-label">{label}</span>
      <input className="input" type={type} value={t[key]} autoComplete="off" spellCheck={false} onChange={(e) => setT({ ...t, [key]: e.target.value })} />
    </label>
  );
  const ready = t.name.trim() && t.user.trim() && !busy;
  return (
    <form
      className="rs-login"
      onSubmit={(e: FormEvent) => {
        e.preventDefault();
        if (ready) onSend(t);
      }}
    >
      {tried.length > 0 && (
        <div className="callout warning" role="alert">
          <Glyph name="alert" />
          <div className="rs-who">
            {tried.map((k) => (
              <p key={k}>
                <b>{k === "typed" ? "What you typed in" : k === "site" ? "The wp-config.php on the site" : "The wp-config.php of the backup"}:</b> {look[k]!.why}
              </p>
            ))}
          </div>
        </div>
      )}
      <p>Your hosting shows these under Databases or MySQL. You can make a new, empty database there, and give a user a new password.</p>
      {field("name", "Database name")}
      {field("user", "User")}
      {field("password", "Password", "password")}
      {field("host", "Server")}
      <p className="dim-2">On most hostings the server is localhost. WP Sites HQ doesn&rsquo;t save the password.</p>
      <div className="row">
        {onBack && (
          <Button small back onClick={onBack}>
            Back
          </Button>
        )}
        <Button small kind="primary" type="submit" disabled={!ready}>
          {busy ? "Asking the database" : "Try this login"}
        </Button>
      </div>
    </form>
  );
}

function Password(p: Press) {
  const { restore: r, sent, press } = p;
  const [password, setPassword] = useState("");
  const d = r.hand!.database;
  const discards = r.step === "discard" && r.switched_at == null;
  const go = () => press(() => api.restorePassword(r.id, password));
  return (
    <Sheet
      dialog
      title={`Restore ${r.site_name}`}
      intro={p.intro}
      onClose={p.onClose}
      footer={
        <>
          {discards ? (
            <Button className="ghost danger-text" disabled={sent} onClick={() => press(() => api.restoreDiscard(r.id))}>
              Discard without it
            </Button>
          ) : (
            <Discard {...p} />
          )}
          <Button kind="primary" disabled={!password || sent} onClick={go}>
            Continue
          </Button>
        </>
      }
    >
      <form
        className="rs"
        onSubmit={(e) => {
          e.preventDefault();
          if (password && !sent) go();
        }}
      >
        <Said text={r.message || restoreSaid(r).detail} />
        {d && (
          <p>
            It is the password of the user <b className="mono rs-long">{d.user}</b> for the database <Db login={d} />.
          </p>
        )}
        <label className="field">
          <span className="field-label">Password of the database</span>
          <input className="input" type="password" autoFocus value={password} autoComplete="off" onChange={(e) => setPassword(e.target.value)} />
        </label>
        {discards && <p className="dim-2">Without it, what was sent stays: its folder, its file, and tables that begin with wpshqn_. WP Sites HQ says which, and you can delete them at your hosting.</p>}
      </form>
    </Sheet>
  );
}
