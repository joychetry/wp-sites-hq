// SPDX-License-Identifier: GPL-3.0-or-later
// Classic Monks Pro's lists as the core gives them (crates/core/src/site_tools.rs), made up. ?fixture=st-empty, st-off
// (one site has every part off), st-all-off, st-fail (one site doesn't answer), st-all-fail, st-loading, st-slow (one
// site never answers), st-many, st-odd (text that tries to be more), st-lost, st-no-pro, st-sign-in.
import type { EmailRow, LinkRow, Site, SnippetRow, TaskRow } from "../src/api";

export const PRO_TOOLS = ["get-broken-links", "replace-broken-link", "rescan-post-links", "get-email-logs", "get-email-stats", "resend-email", "list-cron-events", "run-cron-event", "delete-cron-event", "list-snippets"];

type Rows = { links: LinkRow[]; emails: EmailRow[]; tasks: TaskRow[]; snippets: SnippetRow[] };
let last = 0;
const id = () => ++last;
const pad = (n: number) => String(n).padStart(2, "0");
/** So many minutes ago, as a site writes it. */
const at = (min: number) => {
  const d = new Date(Date.now() - min * 60_000);
  return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${pad(d.getHours())}:${pad(d.getMinutes())}:00`;
};
const unix = (min: number) => Math.floor(Date.now() / 1000) + min * 60;

function made(s: Site, fixture: string): Rows {
  const link = (url: string, path: string, code: number, min: number, over: Partial<LinkRow> = {}): LinkRow => ({ id: id(), url, page: s.url + path, code, error: "", warning: false, checked: at(min), ...over });
  const email = (to: string, subject: string, status: string, min: number, over: Partial<EmailRow> = {}): EmailRow => ({ id: id(), to, subject, status, error: status === "failed" ? "SMTP connect() failed. The mail server refused the login." : "", at: at(min), can_send: status === "failed", ...over });
  const task = (hook: string, min: number, schedule: string, interval: number, args = "", late = false): TaskRow => ({ id: id(), hook, args, at: unix(min), schedule, interval, late });
  const code = (file: string, name: string, kind: string, on: boolean, runs: string, description = ""): SnippetRow => ({ file, name, description, kind, on, runs });
  if (fixture === "st-empty") return { links: [], emails: [], tasks: [], snippets: [] };
  if (fixture === "st-odd")
    return {
      links: [link("javascript:alert(document.cookie)", "/<script>alert(1)</script>/", 0, 30, { error: "<img src=x onerror=alert(1)>" }), { ...link("https://example.com/" + "very-long-".repeat(30), "/shop/", 404, 40), page: "javascript:alert(2)" }],
      emails: [email("<script>alert(3)</script>@example.com", "<b>Bold</b> <script>alert(4)</script>", "failed", 20, { error: "<script>alert(5)</script>" }), email("", "", "weird", 60)],
      tasks: [task("<img src=x onerror=alert(6)>", 30, "hourly", 3600, '["<script>alert(7)</script>"]'), task("a_hook_with_no_end_".repeat(12), 60, "", 0, `["${"é".repeat(190)}…`)],
      snippets: [code("a.php", "<script>alert(8)</script>", "PHP", true, "init", "<i>x</i>"), code("b.php", "", "", false, "", "")],
    };
  const many = fixture === "st-many" || fixture === "fleet300";
  const more = <T>(f: (i: number) => T) => (many ? Array.from({ length: s.id === 1 ? 240 : 40 }, (_, i) => f(i)) : []);
  if (s.id === 2 && !many)
    return {
      links: [link("https://flourandwater.example/recipes/sourdough", "/blog/our-sourdough/", 410, 300), link("https://maps.example/corner-bakery", "/contact/", 403, 310, { warning: true })],
      emails: [email("orders@corner-bakery.example", "Your order is ready", "failed", 95, { can_send: false }), email("mira@example.com", "Welcome to Corner Bakery", "sent", 200)],
      tasks: [task("woocommerce_cleanup_sessions", 210, "twicedaily", 43200), task("wp_version_check", 400, "twicedaily", 43200)],
      snippets: [code("opening-hours.css", "Opening hours box", "CSS", true, "wp_head")],
    };
  return {
    links: [
      link("https://old-supplier.example/flour", "/shop/bread-flour/", 404, 45),
      link("http://festival.example/2024/programme.pdf", "/news/summer-festival/", 0, 46, { error: "The address doesn't exist any more" }),
      link("https://partner.example/a/very/long/address/that/goes/on/for/quite/a/while?campaign=spring&source=newsletter", "/partners/", 500, 50),
      link("https://social.example/profile", "/about/", 429, 60, { warning: true }),
      ...more((i) => link(`https://gone.example/${i}`, `/post-${i}/`, 404, 100 + i)),
    ],
    emails: [
      email("anna@example.com", "Your order #1042", "failed", 12),
      email("a-very-long-name-for-an-address@a-long-company-name.example, second@example.com", "Password reset for your account at the shop on the corner of the market square", "failed", 130),
      email("tom@example.com", "Your order #1041", "sent", 180),
      email("lee@example.com", "New comment on Hello world", "suppressed", 240),
      ...more((i) => email(`person${i}@example.com`, `Newsletter ${i}`, i % 3 ? "sent" : "failed", 300 + i)),
    ],
    tasks: [
      task("action_scheduler_run_queue", fixture === "st-stuck" ? -900 : -25, "every_minute", 60, '["WP Cron"]', true),
      task("woocommerce_cleanup_sessions", 35, "twicedaily", 43200),
      task("my_newsletter_send", 90, "", 0, '{"list":"summer","ids":[7,12],"test":false}'),
      task("wp_scheduled_delete", 600, "daily", 86400),
      task("backup_every_so_often", 700, "custom_rhythm", 5000.5),
      ...more((i) => task(`cleanup_job_${i}`, 800 + i, "hourly", 3600)),
    ],
    snippets: [
      code("free-shipping-notice.php", "Free shipping notice", "PHP", true, "frontend", "Shows how much is left until shipping is free."),
      code("header-tag.html", "Newsletter form", "HTML", true, "wp_body_open"),
      code("old-banner.js", "Old summer banner", "JavaScript", false, "wp_footer"),
      ...more((i) => code(`rule-${i}.css`, `Rule ${i}`, "CSS", i % 4 > 0, "wp_head")),
    ],
  };
}

const kept = new Map<number, Rows>();
const undo = new Map<number, () => void>();
const PARTS: Record<string, keyof Rows> = { links_list: "links", emails_list: "emails", tasks_list: "tasks", snippets_list: "snippets" };

/** Sites as the fixture wants them: in most, one of them has no Pro. */
export function proSites(sites: Site[], fixture: string): Site[] {
  const without = (s: Site): Site => ({ ...s, capabilities: { ...s.capabilities, abilities: ["get-posts", ...((s.capabilities.abilities as string[]) ?? []).filter((t) => !PRO_TOOLS.includes(t))], plugin: { name: "WP Sites HQ", version: "1.0.6" }, connector: { version: "1.1.0", hosts: [] } } });
  if (fixture === "st-no-pro") return sites.map((s) => ({ ...without(s), sign_in_again: false }));
  if (fixture === "st-sign-in") return sites.map((s) => (s.id === 6 ? without(s) : { ...s, sign_in_again: true }));
  return sites.map((s) => (s.id === 6 ? { ...s, capabilities: { ...s.capabilities, abilities: ((s.capabilities.abilities as string[]) ?? []).filter((t) => !PRO_TOOLS.includes(t)) } } : s));
}

/** The answer to one of the page's commands; undefined when it isn't one. */
export function siteTools(cmd: string, a: Record<string, unknown>, sites: Site[], fixture: string): Promise<unknown> | undefined {
  const wait = (v: unknown, ms = 150) => new Promise((ok) => setTimeout(() => ok(v), ms));
  if (cmd === "site_tools_left") return Promise.resolve(null);
  const part = PARTS[cmd];
  if (part) {
    const s = sites.find((x) => x.id === a.site)!;
    if (fixture === "st-loading" || (fixture === "st-slow" && s.id === 2)) return new Promise(() => {});
    if (fixture === "st-all-fail" || (fixture === "st-fail" && s.id === 2)) return Promise.reject("The site didn't answer within 30 seconds.");
    const off = part !== "tasks" && (fixture === "st-all-off" || (fixture === "st-off" && s.id === 2)) ? "Turn it on under Core first." : null;
    if (off) return Promise.resolve({ rows: [], total: null, off, sent_rate: null });
    if (!kept.has(s.id)) kept.set(s.id, made(s, fixture));
    const q = String(a.search ?? "").toLowerCase();
    const all = (kept.get(s.id)![part] as (LinkRow & EmailRow & TaskRow & SnippetRow)[]).filter((r) =>
      part === "links" ? r.warning === a.warnings : part === "emails" ? (!a.status || r.status === a.status) && `${r.to} ${r.subject}`.toLowerCase().includes(q) : `${r.hook ?? ""}${r.name ?? ""}`.toLowerCase().includes(q),
    );
    const from = Number(a.offset ?? 0);
    const rows = all.slice(from, from + 100);
    // The numbers the core gives: every change uses one up, and what is left keeps its own.
    return wait({
      rows,
      total: part === "emails" ? null : all.length,
      off: null,
      sent_rate: fixture === "st-empty" ? null : s.id === 2 ? 91.4 : 98.2,
      stuck: fixture === "st-stuck" && s.id === 1,
    });
  }
  const find = (): [Rows, keyof Rows, number] | null => {
    for (const rows of kept.values())
      for (const p of ["links", "emails", "tasks"] as const) {
        const i = rows[p].findIndex((r) => r.id === a.id);
        if (i >= 0) return [rows, p, i];
      }
    return null;
  };
  const drop = () => {
    const [rows, p, i] = find()!;
    const list = rows[p] as unknown[];
    const [row] = list.splice(i, 1);
    const n = id();
    undo.set(n, () => list.splice(i, 0, { ...(row as object), id: id() }));
    return n;
  };
  if (["link_replace", "links_rescan", "email_resend", "task_run", "task_delete"].includes(cmd)) {
    if (!find()) return Promise.reject("Read the list again.");
    if (fixture === "st-lost") return Promise.reject(cmd === "email_resend" ? "No answer. Look at the log before you send it again." : "No answer. The site may have done it. Look at the list before you try again.");
    if (fixture === "st-wait") return new Promise(() => {});
    const [rows, p, i] = find()!;
    if (cmd === "links_rescan") return wait(rows.links.filter((l) => l.page === rows.links[i].page).length);
    if (cmd === "email_resend") Object.assign(rows.emails[i], { status: "sent", can_send: false, error: "", id: id() });
    if (cmd === "task_run") rows[p][i] = { ...rows.tasks[i], id: id() } as never;
    return wait(cmd === "link_replace" || cmd === "task_delete" ? { places: cmd === "link_replace" ? 2 : 1, undo: drop() } : null);
  }
  if (cmd === "link_undo" || cmd === "task_undo") {
    undo.get(Number(a.undo))?.();
    return wait(null);
  }
}
