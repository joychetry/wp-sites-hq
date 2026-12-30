// SPDX-License-Identifier: GPL-3.0-or-later
// What backups leave out: the two lists, for all sites or one, and what they left out of a backup.
import "../styles/screens/backups.css";
import { useEffect, useRef, useState } from "react";
import { api, type Backups, type LeaveOut as Lists, type LeftBy, type LeftOut, type Site } from "../api";
import { filesOf, folderName, goneWords, listsOf, notWhole, sameLists } from "../backups";
import { fileSize } from "../format";
import { toast } from "./feedback";
import { Button, Glyph } from "./ui";

const fail = (e: unknown) => toast(String(e), { tone: "danger" });
const NEXT = "A change counts from the next backup on, and backups you already have stay as they are.";

const KIND = {
  types: { label: "File types", none: "No file type is left out.", help: "The end of a file's name, for example .mp4.", noun: "file type" },
  folders: { label: "Folders", none: "No folder is left out.", help: "As it is seen from the WordPress folder, for example wp-content/uploads/videos.", noun: "folder" },
} as const;
type Kind = keyof typeof KIND;

const Name = ({ entry }: { entry: string }) => <bdi className="mono">{folderName(entry)}</bdi>;

/** One list: what is on it, each with a way off, and a box to add to it. `save` answers with the list as it is kept, or throws why not. */
function One({ kind, value, save }: { kind: Kind; value: string[]; save: (next: string[]) => Promise<string[]> }) {
  const { label, none, help, noun } = KIND[kind];
  const [text, setText] = useState("");
  const [said, setSaid] = useState<{ text: string; bad?: boolean } | null>(null);
  const busy = useRef(false);
  const box = useRef<HTMLDivElement>(null);
  const input = useRef<HTMLInputElement>(null);
  // What was taken off takes its button with it: focus goes to the one in its place, or to the box.
  const off = useRef<number | null>(null);
  useEffect(() => {
    if (off.current == null) return;
    const all = box.current!.querySelectorAll<HTMLElement>("li button");
    (all[Math.min(off.current, all.length - 1)] ?? input.current)?.focus();
    off.current = null;
  }, [value]);
  const id = `lo-${kind}-said`;
  const change = async (next: string[], done: (now: string[]) => void) => {
    if (busy.current) return;
    busy.current = true;
    try {
      done(await save(next));
    } catch (e) {
      off.current = null;
      setSaid({ text: String(e), bad: true });
    }
    busy.current = false;
  };
  const add = () => {
    if (!text.trim()) return;
    void change([...value, text], (now) => {
      const fresh = now.filter((x) => !value.includes(x)).map(folderName);
      setSaid({ text: fresh.length ? `Added ${fresh.join(", ")}.` : "That is on the list already." });
      setText("");
      input.current?.focus();
    });
  };
  return (
    <div className="lo-one" ref={box}>
      <span className="field-label">{label}</span>
      {value.length ? (
        <ul aria-label={`${label} left out`} className={kind === "types" ? "lo-types" : "lo-folders"}>
          {value.map((x, i) => (
            <li key={x} className={kind === "types" ? "tag" : undefined}>
              <span>
                <Name entry={x} />
                {kind === "folders" && notWhole(x) && <small>{notWhole(x)}</small>}
              </span>
              <button
                type="button"
                className={kind === "types" ? undefined : "icon-btn"}
                aria-label={`Take ${folderName(x)} off the list`}
                onClick={() => {
                  if (busy.current) return;
                  off.current = i;
                  void change(value.filter((y) => y !== x), () => setSaid({ text: `${folderName(x)} is off the list.` }));
                }}
              >
                {kind === "types" ? "×" : <Glyph name="x" />}
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <p className="dim-2">{none}</p>
      )}
      <form
        className="lo-add"
        onSubmit={(e) => {
          e.preventDefault();
          add();
        }}
      >
        <input ref={input} className="input" aria-label={`A ${noun} to leave out`} aria-describedby={id} aria-invalid={said?.bad || undefined} value={text} autoComplete="off" spellCheck={false} onChange={(e) => (setText(e.target.value), setSaid(null))} />
        <Button small type="submit" disabled={!text.trim()} aria-label={`Add the ${noun}`}>
          Add
        </Button>
      </form>
      <p id={id} className={said?.bad ? "err reserve" : "lo-said"} role="status">
        {said?.text ?? help}
      </p>
    </div>
  );
}

/** Without a site: the lists of all of them. With one: "Same as for all sites", or its own. `onChange`: they are kept. */
export function LeaveOut({ data, site, onChange }: { data: Backups; site?: Site; onChange?: () => void }) {
  const given = listsOf(data, site?.id);
  const givenOwn = !!site && site.id in data.leave_out_of;
  const [now, setNow] = useState({ lists: given, own: givenOwn });
  useEffect(() => setNow({ lists: given, own: givenOwn }), [JSON.stringify(given), givenOwn]);
  const box = useRef<HTMLDivElement>(null);
  const turned = useRef(false);
  useEffect(() => {
    // The button that was pressed is gone.
    if (turned.current) box.current?.querySelector<HTMLElement>(now.own ? "input" : "button")?.focus();
    turned.current = false;
  }, [now.own]);
  const save = async (lists: Lists) => {
    const kept = await (site ? api.leaveOutOf(site.id, lists) : api.leaveOut(lists));
    setNow({ lists: kept, own: !!site });
    onChange?.();
    return kept;
  };
  const turn = async (own: boolean) => {
    const before = now.lists;
    try {
      const lists = await api.leaveOutOf(site!.id, own ? before : null);
      turned.current = true;
      setNow({ lists, own });
      onChange?.();
      if (!own && !sameLists(lists, before)) toast(`${site!.name} goes by the lists for all sites again.`, { undo: () => api.leaveOutOf(site!.id, before).then(() => onChange?.(), fail) });
    } catch (e) {
      fail(e);
    }
  };
  const { types, folders } = now.lists;
  return (
    <div className="lo" ref={box}>
      {site && !now.own ? (
        <>
          <p>
            <b>Same as for all sites.</b>{" "}
            {types.length + folders.length === 0 && "Nothing is left out."}
          </p>
          {types.length + folders.length > 0 && (
            <ul className="lo-types" aria-label="Left out, as for all sites">
              {[...types, ...folders].map((x) => (
                <li key={x} className="tag">
                  <Name entry={x} />
                </li>
              ))}
            </ul>
          )}
          <div>
            <Button small onClick={() => turn(true)}>
              Give this site its own lists
            </Button>
          </div>
        </>
      ) : (
        <>
          {site && <p>This site has its own lists. Those for all sites don&rsquo;t count here.</p>}
          <One kind="types" value={types} save={(t) => save({ types: t, folders }).then((l) => l.types)} />
          <One kind="folders" value={folders} save={(f) => save({ types, folders: f }).then((l) => l.folders)} />
          {site && (
            <div>
              <Button small onClick={() => turn(false)}>
                Use the lists for all sites
              </Button>
            </div>
          )}
        </>
      )}
      <p className="dim-2">{NEXT}</p>
    </div>
  );
}

/** What of the lists left out how much. */
export const LeftRows = ({ by }: { by: LeftBy[] }) => (
  <ul className="lo-by" aria-label="Left out by your lists">
    {by.map((b) => (
      <li key={b.entry}>
        <span>
          <bdi className="mono">{b.name}</bdi>
          {notWhole(b.entry) && <small>{notWhole(b.entry)}</small>}
        </span>
        <span>{filesOf(b.files, b.bytes)}</span>
      </li>
    ))}
  </ul>
);

/** Said once for a site, of its first backup: its uploads have .zip files, and those stay out. The switch takes them in, for this site only. */
export function ZipHint({ files, bytes, site, data, later, onChange }: { files: number; bytes: number; site: Site; data: Backups; /** The backup is made already. */ later?: boolean; onChange?: () => void }) {
  const lists = listsOf(data, site.id);
  const [busy, setBusy] = useState(false);
  const [on, setOn] = useState(!lists.types.includes(".zip"));
  useEffect(() => setOn(!lists.types.includes(".zip")), [lists.types.includes(".zip")]);
  const had = useRef(site.id in data.leave_out_of);
  const turn = async (take: boolean) => {
    setBusy(true);
    setOn(take);
    const rest = lists.types.filter((t) => t !== ".zip");
    const next = { ...lists, types: take ? rest : [...rest, ".zip"].sort() };
    try {
      await api.leaveOutOf(site.id, !had.current && sameLists(next, data.leave_out) ? null : next);
      onChange?.();
    } catch (e) {
      setOn(!take);
      fail(e);
    }
    setBusy(false);
  };
  const what = `${files.toLocaleString("en")} .zip ${files === 1 ? "file" : "files"} in the uploads (${fileSize(bytes)})`;
  const [is, them] = files === 1 ? ["is", "it"] : ["are", "them"];
  return (
    <div className="callout" role="group" aria-label=".zip files in the uploads">
      <Glyph name="info" />
      <div className="lo-zip">
        <p>
          <b>
            {what} {is}
            {on && !later ? " in the backup." : "n’t in the backup."}
          </b>{" "}
          {later && on ? `The next backup has ${them}.` : "Downloads that a shop sells, or documents, may be among them."}
        </p>
        <div className="lo-switch">
          <input type="checkbox" role="switch" id="lo-zips" checked={on} disabled={busy} onChange={(e) => turn(e.target.checked)} />
          <label htmlFor="lo-zips">Take .zip files into the backups of this site</label>
        </div>
      </div>
    </div>
  );
}

/** The names of what the lists left out of a backup: a hundred at a time here, and all of them as a file. `gone`: only those that weren't on the site any more. */
export function LeftNames({ id, gone = false }: { id: number; gone?: boolean }) {
  const [got, setGot] = useState<{ total: number; files: { path: string; bytes: number }[] } | null>(null);
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const more = async () => {
    setBusy(true);
    try {
      const next = await api.leftFiles(id, got?.files.length ?? 0, gone);
      setGot({ total: next.total, files: [...(got?.files ?? []), ...next.files] });
      setOpen(true);
    } catch (e) {
      fail(e);
    }
    setBusy(false);
  };
  const rest = got ? got.total - got.files.length : 0;
  return (
    <div className="lo-names">
      <div className="row">
        <Button small aria-expanded={open} onClick={() => (got ? setOpen(!open) : busy || more())}>
          Show the names
          <Glyph name="chevron-down" />
        </Button>
        <Button small onClick={() => api.leftSave(id, gone).then((ok) => ok && toast("Saved the names."), fail)}>
          Save the names
          <Glyph name="download" />
        </Button>
      </div>
      {open && got && (
        <>
          <div className="lo-files" role="region" aria-label={gone ? "Files that aren’t on the site any more" : "Files the lists left out"} tabIndex={0}>
            <ul>
              {got.files.map((f, i) => (
                <li key={i}>
                  <bdi className="mono">{folderName(f.path)}</bdi>
                  <span>{fileSize(f.bytes)}</span>
                </li>
              ))}
            </ul>
          </div>
          {rest > 0 && (
            <div className="row">
              <Button small onClick={() => busy || more()}>
                Show {Math.min(rest, 100)} more
              </Button>
              <span className="dim-2" role="status">
                {got.files.length.toLocaleString("en")} of {got.total.toLocaleString("en")}
              </span>
            </div>
          )}
        </>
      )}
    </div>
  );
}

/** Before a restore: what the lists left out of the backup stays where it is, and what of it isn't there won't come back. */
export function NotBack({ left, backup, late, short }: { left: LeftOut | null; backup: number | null; late: string; short?: boolean }) {
  if (!left) return null;
  return (
    <div className={left.gone ? "callout warning" : "callout"}>
      <Glyph name={left.gone ? "alert" : "info"} />
      <div className="lo-zip">
        <p>
          <b>
            {left.files.toLocaleString("en")} {left.files === 1 ? "file" : "files"} ({fileSize(left.bytes)}) {left.files === 1 ? "isn’t" : "aren’t"} in this backup.
          </b>{" "}
          Your lists left {left.files === 1 ? "it" : "them"} out when it was made. {goneWords(left, late)}
        </p>
        {!short && backup != null && <LeftNames id={backup} gone={!!left.gone} />}
      </div>
    </div>
  );
}
