// SPDX-License-Identifier: GPL-3.0-or-later
// Typed calls to the core through Tauri commands (the window is the operator).
import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke, listen } from "./core";
import { ago } from "./format";

export { ago };

export type CoreStatus = {
  version: string;
  pid: number;
  role: "operator" | "agent";
  headless: boolean;
  home: string;
  /** When an AI app last asked WP Sites HQ for something, unix seconds; 0 for never. */
  agent_seen?: number;
};

export type Health = "unknown" | "ok" | "warning" | "down";

export type Note = { id: number; body: string; added_at: number };

export type Site = {
  id: number;
  url: string;
  name: string;
  mode: "classic_monks" | "basic";
  api_url: string;
  username: string | null;
  wp_version: string | null;
  php_version: string | null;
  cm_version: string | null;
  capabilities: Record<string, unknown>;
  sign_in_again: boolean;
  health: Health;
  health_detail: string;
  checked_at: number | null;
  group: string | null;
  tags: string[];
  notes: Note[];
  added_at: number;
  /** AI agents may change this site, each change approved on the site. */
  agent_access: boolean;
  client_id: number | null;
  client: string | null;
  /** Changes when the cached favicon does (see `api.siteIcon`); null: no icon. */
  icon: string | null;
  /** The username of the hosting's folder password, when the site has one. */
  folder_user: string | null;
  /** Pages loaded before and after each update, besides the home page: paths like /shop/. */
  check_pages: string[];
  /** This site's own wait in days and update window; null or missing: as in Settings. */
  update_wait?: number | null;
  update_window?: UpdateWindow | null;
  /** Its monitors, joined in by the app (see `withMonitors`), so every page says the same about it. */
  monitor?: Monitor;
};

/** When updates may start, in this computer's time zone. Days: 1 is Monday. */
export type UpdateWindow = { on: boolean; days: number[]; from: string; to: string };
/** One thing a person decided about a plugin, a theme or a version of WordPress (crates/core/src/rules.rs). */
export type Rule = {
  id: number;
  /** null: every site. */
  site_id: number | null;
  kind: "plugin" | "theme" | "core";
  package: string;
  rule: "ignore" | "no_wait";
  /** null: every version. */
  version: string | null;
  name: string;
  created_at: number;
};
/** `opens`: by site, when its update window opens; a site that can update now isn't in it. */
export type Rules = { rules: Rule[]; opens: Record<string, number> };
/** Why an update isn't run now, in the core's own words. */
export type Held = { by: "ignored" | "waits" | "unknown"; reason: string; until?: string; note?: string; fixes: boolean; rules?: number[] };
/** What changed between two versions, newest first. Plain text. */
export type Changes = { releases: { version: string; date: string; text: string }[]; note: string; link: string | null };

/** The hosting's folder password (HTTP Basic auth in front of the whole site). */
export type CheckLevel = "ok" | "note" | "problem" | "skipped";
/** A button that solves a problem the connection check found (crates/core/src/check.rs). */
export type CheckAct = { do: "use_address" | "folder" | "basic" | "sign_in" | "connect_plugin" | "download_plugin"; label: string; value: string | null };
export type CheckFix = { title: string; why: string; steps: string[]; message: string | null; acts: CheckAct[] };
export type CheckStep = { id: string; group: "computer" | "site"; title: string; level: CheckLevel | null; detail: string; fix: CheckFix | null };
/** A connection check as far as it got: every step is in it from the start. */
export type Check = {
  id: number;
  state: "running" | "done" | "stopped";
  /** Where it stands, in one line. */
  said: string;
  now: number | null;
  /** The site's address; null when only this computer is checked. */
  host: string | null;
  site_id: number | null;
  steps: CheckStep[];
  found: {
    home_status: number | null;
    home_ms: number | null;
    wordpress: boolean | null;
    version: string | null;
    plugin: string | null;
    plugin_version: string | null;
    connector_version: string | null;
    folder: "none" | "needed" | "wrong" | "accepted" | null;
    firewall: boolean;
    way: "plugin" | "install_plugin" | "switch_on" | "basic" | null;
  };
};
/** What to check: a new site's address, a site in WP Sites HQ, or (neither) only this computer. */
export type CheckAsk = { url?: string; siteId?: number; folder?: Folder; basic?: boolean };

export type Folder = { username: string; password: string };

/** The WP Sites HQ plugin saved on this computer. */
/** Where a person is in the first steps (crates/core/src/onboarding.rs). */
export type Step = "welcome" | "site" | "read" | "found" | "watch" | "brand" | "done";
export type Onboarding = {
  step: Step;
  url: string;
  site_id: number | null;
  /** An earlier version made this data folder, and "What's new" was not read yet. */
  news: boolean;
  /** The setup list on Overview is hidden. */
  hidden: boolean;
  /** Pages whose first-visit note was read. */
  seen: string[];
  /** An AI app has reached WP Sites HQ. The core's own answer. */
  agent: boolean;
};
/** One line of a list of sites: never more than these columns of the file. */
export type ListLine = { line: number; url: string; name: string; tags: string[]; client: string; fit: "ready" | "here" | "twice" | "not_address" };

export type PluginZip = { version: string; path: string };

export type Client = { id: number; name: string; email: string; notes: string };
export type Every = "month" | "year" | "once";
/** A cost (hosting, a domain, a licence) or a charge (what the client pays), in cents. */
export type Cost = {
  id: number;
  site_id: number | null;
  client_id: number | null;
  kind: "cost" | "charge";
  label: string;
  cents: number;
  currency: string;
  every: Every;
  renews_on: string | null;
};
export type ChannelKind = "email" | "slack" | "discord" | "telegram";
export type ChannelSettings = {
  host: string;
  port: number;
  user: string;
  from: string;
  to: string[];
  /** "Sent by WP Sites HQ on <this computer>" as the last line. */
  sign: boolean;
  /** Slack, Discord: the last letters of the address. */
  ends: string;
  /** Telegram: the chat's ID or @name, what it is called, and the bot's name without the @. */
  chat: string;
  chat_name: string;
  bot: string;
};
/** Why the chat can't be found by a code: another program reads this bot's messages. */
export type TelegramBlocked = "webhook" | "full";
/** A checked bot. Its token stays in the core. */
export type TelegramBot = { name: string; bot: string; link: string; group_link: string; blocked: TelegramBlocked | null };
export type TelegramLooked =
  | { state: "found"; chat: string; chat_name: string; group: boolean }
  | { state: "blocked"; why: TelegramBlocked }
  | { state: "timed_out" | "stopped" };
/** What a save sends. `kinds` are alert kinds, or just "all". */
export type ChannelEdit = { id: number | null; kind: ChannelKind; name: string; settings: ChannelSettings; kinds: string[] };
/** A place alerts are sent to. Its password, webhook address or bot token never comes back from the core. */
export type Channel = ChannelEdit & {
  id: number;
  on: boolean;
  last_ok: number | null;
  /** While off: why it stopped by itself. */
  error: string;
  /** Something waits, and is tried again then. */
  next_at: number | null;
  offline: boolean;
};

export type AppSettings = {
  report_name: string;
  report_footer: string;
  report_accent: string;
  white_label: boolean;
  search_console: boolean;
  agentedseo: boolean;
  auto_update: boolean;
  /** Which kinds a desktop notice is shown for. Off: listed under Alerts, not told. */
  notices: { down: boolean; vulnerability: boolean; certificate: boolean; domain: boolean; sign_in: boolean; backup: boolean; report: boolean; looks: boolean };
  /** Days a new version waits before it is run, 0 to 30. */
  update_wait: number;
  /** Fixes for known vulnerabilities wait too. */
  update_wait_fixes: boolean;
  update_window: UpdateWindow;
  /** Pictures of a site's pages before and after its updates, unless the review says otherwise. */
  pictures: boolean;
};
/** One problem from when it opened to when it was over. The words are the core's own. */
export type Alert = {
  id: number;
  /** down, vulnerability, certificate, domain, sign_in, backup, report or looks; a newer core may know more. */
  kind: string;
  site_id: number | null;
  site: string | null;
  severity: "danger" | "warning" | "info";
  title: string;
  body: string;
  opened_at: number;
  resolved_at: number | null;
  hidden: boolean;
  seen: boolean;
  /** The job it is about (looks). */
  job?: number | null;
};
/** A newer WP Sites HQ; `notes` is plain text from the release's CHANGELOG section. */
export type AppUpdateFound = { version: string; notes: string; date: number | null };
export type AppUpdate = {
  current: string;
  checked_at: number | null;
  found: AppUpdateFound | null;
  /** Downloaded and its signature checked. */
  ready: boolean;
  /** Bytes so far and the total, while downloading. */
  progress: [number, number | null] | null;
};
/** What backups leave out. types: ends of file names, like ".zip". folders: seen from the WordPress folder; "b64:..." when the name isn't UTF-8. */
export type LeaveOut = { types: string[]; folders: string[] };
/** What the lists left out of a backup. gone: so many of them aren't on the site now; null: not known. */
export type LeftOut = { files: number; bytes: number; gone: number | null; gone_bytes: number | null };
/** entry: as it is on the lists. name: to read. */
export type LeftBy = { entry: string; name: string; files: number; bytes: number };
/** Something a backup doesn't hold, in the core's words. bad: the site can't be rebuilt without it. */
export type BackupNote = { level: "bad" | "miss" | "info"; title: string; why: string; names: string[]; more: number };
export type Backup = {
  id: number;
  /** null: the site was removed, its backups stay. */
  site_id: number | null;
  site_name: string;
  site_url: string;
  /** The site's own folder on this computer. */
  folder: string;
  why: "you" | "schedule" | "update";
  state: "running" | "stopped" | "failed" | "complete" | "incomplete";
  files: number;
  tables: number;
  rows: number;
  /** Of the site, and what it added to the folder. */
  bytes: number;
  new_bytes: number;
  started_at: number;
  ended_at: number | null;
  /** Every part of it was read back then or later. Before `ended_at`: only its new part was read when it was made. null: not known. */
  checked_at: number | null;
  /** Parts of it didn't read back. */
  damaged: boolean;
  /** You marked it: it is never deleted by itself. */
  keep: boolean;
  /** This computer's clock and the site's didn't agree, so its date may be wrong. */
  odd_clock: boolean;
  notes: BackupNote[];
  /** Why it failed. */
  message: string;
  /** The lists it was begun with. One that goes on goes on with them. */
  leave_out: LeaveOut;
};
/** A backup or a check that runs now. */
export type BackupBusy = {
  id: number;
  site_id: number | null;
  doing: "waiting" | "start" | "list" | "files" | "rows" | "again" | "save" | "check" | "move";
  done: number;
  total: number;
  /** Why it waits. */
  message: string;
  stopping: boolean;
  /** About so many seconds more; null while there isn't enough to tell. */
  left: number | null;
  scheduled: boolean;
};
/** When a site is backed up by itself. weekday: 1 is Monday, only for "week". */
export type BackupPlan = { every: "off" | "day" | "week"; hour: number; weekday: number };
/** How many stay: all of so many days, then one a week and one a month; those from before an update for so many days. */
export type BackupKeep = { days: number; weeks: number; months: number; updates: number };
/** Before an update: without a complete backup of the last 24 hours, always, or never. */
export type BackupFirst = "day" | "always" | "never";
/** A backup folder of another computer, as far as its key opens it. */
export type OpenedBackups = {
  folder: string;
  sites: { name: string; url: string; opens: boolean; backups: { started_at: number; complete: boolean; bytes: number }[] }[];
  /** Backups that don't open though their site does. */
  unreadable: number;
  /** It is the one WP Sites HQ uses already. */
  mine: boolean;
};
/** What one site's panel shows. */
export type SiteBackups = Pick<Backups, "backups" | "used">;
export type Backups = {
  folder: string;
  /** False: the folder isn't there (a disk that is away). */
  ready: boolean;
  /** Another folder may be chosen now. */
  can_choose: boolean;
  free: number | null;
  has_key: boolean;
  /** When a person said the recovery key is somewhere safe. */
  key_saved_at: number | null;
  /** Newest first. */
  backups: Backup[];
  busy: BackupBusy[];
  /** How many files a look before a backup has listed so far, by site. */
  looks: Record<string, number>;
  plans: (BackupPlan & { site_id: number; next: number | null })[];
  keep: BackupKeep;
  first: BackupFirst;
  /** For all sites, and of the sites with lists of their own. */
  leave_out: LeaveOut;
  leave_out_of: Record<string, LeaveOut>;
  /** .zip files in the uploads of a site that its first backup left out and nobody was told of. 0 files: never say it. */
  zip_hints: Record<string, { files: number; bytes: number }>;
  /** Why the folder wasn't moved the last time. */
  message: string;
  /** Bytes on the disk by site folder. */
  used: Record<string, number>;
};
export type RestoreWhat = "everything" | "files" | "database";
/** What a site got since a moment. orders is null without a shop. */
export type Gained = { /** New ones, pages too. */ posts: number; /** New files. */ media: number; /** Posts, pages and media files that were there before. */ changed: number; comments: number; orders: number | null; users: number; /** Administrators among the users. */ admins: string[] };
/** gained is null when the site couldn't count it. returning: who is an administrator again; null when the backup doesn't say. files_only: why only the files can be restored, or "". */
export type RestoreLook = { backup_id: number; site_name: string; at: number; files: number; tables: number; gained: Gained | null; returning: string[] | null; files_only: string;
  /** null: the lists left nothing out. */
  left_out: LeftOut | null;
  /** So many sites of a network, or 0. */
  network: number;
  /** The site can't be asked, so a person puts a file there. reason: why. sign_in: the site works, so signing in may be all it needs. */
  by_hand: boolean; reason: string; sign_in: boolean;
  /** The backup is from a plugin that didn't note what such a file has to know. */
  older: boolean;
  /** Seconds the site's clock is off, if by more than an hour. */
  clock: number };
/** One login of a database, as the site tried it. why: it doesn't open. */
export type DbLogin = { name: string; host: string; user: string; opens: boolean; tables: number; why: string };
/** The database a restore by hand goes into. config: what becomes of wp-config.php. */
export type DbChosen = { which: "site" | "backup" | "typed"; name: string; host: string; user: string; config: "keep" | "backup" | "changed" | "elsewhere"; agreed: boolean };
/** What a person agrees to before a restore by hand sends anything. database null: none opens, or two different ones do. */
export type HandLook = {
  site: DbLogin | null; backup: DbLogin | null; typed: DbLogin | null; database: DbChosen | null; error: string;
  tables: number; gained: Gained | null; admins: string[] | null; outside: string[]; others: string[]; files_only: string;
  left_out: LeftOut | null;
};
export type DbTyped = { name: string; user: string; password: string; host: string };
/** What an undo loses. gained null: the site couldn't count it. since: when it was switched, by the site's clock; 0 when not known. */
export type UndoLook = { gained: Gained | null; since: number };
export type Restore = {
  id: number;
  backup_id: number | null;
  backup_at: number;
  site_id: number;
  site_name: string;
  site_url: string;
  what: RestoreWhat;
  /** How far it is. Up to load the site is as it was; undo, keep and discard are the ways out. */
  step: "begin" | "look" | "compare" | "send" | "load" | "switch" | "check" | "undo" | "keep" | "discard";
  /** ready: restored, and a person has a look. waiting: for what `waits` says. The last four are its ends. */
  state: "running" | "stopped" | "waiting" | "ready" | "kept" | "undone" | "discarded" | "failed";
  /** The site was fine after the switch, so it is kept by itself at `until`. Otherwise it stays open. */
  well: boolean;
  /** Undo can be reached. */
  reach: boolean;
  until: number;
  started_at: number;
  switched_at: number | null;
  ended_at: number | null;
  message: string;
  /** upload: the restore file. confirm: what it found. login: the password of a database that was typed in. */
  waits: "" | "upload" | "confirm" | "login";
  /** It goes through a file a person puts into `base`. config_up: wp-config.php is one folder further up. path: its copy here. */
  hand: { base: string; config_up: boolean; file: string; path: string; database: DbChosen | null } | null;
  /** What became of the site's object cache at the last switch or undo. Empty: not known. */
  cache: "" | "cleared" | "nothing" | "failed";
  /** What the lists left out of the backup, so it wasn't brought back. null: nothing, or not known yet. */
  left_out: LeftOut | null;
  /** Folders that stayed, but lost a file that may have kept visitors out. */
  open_folders: string[];
  /** WP Sites HQ has to sign in to the site again. */
  signed_out: boolean;
  /** While it runs; doing is its step. */
  busy: { doing: string; done: number; total: number; message: string; stopping: boolean } | null;
};
/** What a site's backup would hold. least, most: seconds the first one may take. */
export type BackupLook = { files: number; bytes: number; tables: number; least: number; most: number; slow: boolean; big: boolean; left_out: BackupNote[]; free: number | null;
  /** The lists that count for this backup, and what they leave out of it. */
  leave_out: LeaveOut; left: { files: number; bytes: number; by: LeftBy[] };
  /** It goes on with one that isn't finished, and so with the lists of that one. */
  goes_on: boolean;
  /** The largest folders in it that could be left out. */
  biggest: LeftBy[];
  /** .zip files in the uploads, on the lists or not. */
  zips: number; zip_bytes: number };
export type BundlePlugin = { source: string; name: string };
export type Bundle = { id: number; name: string; plugins: BundlePlugin[] };
/** A zip kept in WP Sites HQ for an install job. */
export type Staged = { file: string; name: string; size: number };
export type ContentHit = { site_id: number; post_type: string; id: number; title: string; status: string; link: string };
export type ContentFound = { hits: ContentHit[]; failed: [number, string][] };
export type Product = {
  id: number;
  name: string;
  type: string;
  status: string;
  sku: string;
  price: string;
  regular_price: string;
  sale_price: string;
  stock_status: string;
  manage_stock: boolean;
  stock_quantity: number | null;
  permalink: string;
};
export type Products = { products: Product[]; total: number; pages: number; currency: string };
export type ProductQuery = { search?: string; status?: string; stock_status?: string; page?: number };
export type StoreOverview = {
  currency: string;
  from: string;
  to: string;
  orders: number;
  revenue: string;
  average_order: string;
  by_status: Record<string, number>;
  low_stock: { id: number; name: string; stock_quantity: number }[];
  out_of_stock: number;
  processing: number;
};
type Count = { value: string; attempts: number };
/** Classic Monks' own reports, as the site gives them; null when it hasn't that report. */
export type CmReports = {
  not_found: { count: number; urls: { id: number; url: string; hits: number; last_seen: string; status: string; referrer: string }[] } | null;
  searches: { total_searches: number; zero_result_searches: number; top_searches: { query: string; searches: number }[]; zero_result_queries: { query: string; searches: number }[] } | null;
  unused_media: { has_results: boolean; scanned_at: string; counts: Record<string, number>; listed_size: number; items: { id: number; title: string; filename: string; size: number }[] } | null;
  logins: { lockdown_enabled: boolean; period: Record<string, number>; top_ips: Count[]; top_usernames: Count[] } | null;
  two_factor: { stats: { total_users: number; users_with_2fa: number }; enforcement: { enabled: boolean; roles: string[] }; roles: { role: string; users: number; with_2fa: number; enforced: boolean }[] } | null;
  failed: [string, string][];
};
/** A client's sites, unless `site_ids` names some. `zone` is this computer's time zone by name. */
export type ReportAsk = { client_id: number | null; site_ids: number[]; month: string; zone: string };
/** The parts of a site in a report, in their usual order. */
export type ReportPart = "uptime" | "speed" | "updates" | "security" | "published" | "store" | "search";
/** What a person put in a report. `off` can also hold "figures", "note" and "next". */
export type ReportChoices = { off: string[]; order: string[]; note: string; next: { title: string; why: string }[]; letter: boolean };
/** `logo.data` is the cleaned file as base64. */
export type ReportLogo = { ext: "svg" | "png" | "jpg"; data: string };
export type ReportBranding = { name: string; contact: string; accent: string; white_label: boolean; logo: ReportLogo | null };
/** A report whose sites were read. `changed`: what the last report of this month said differently. */
export type OpenReport = {
  id: number;
  ask: ReportAsk;
  client: string | null;
  sites: string[];
  parts: { part: ReportPart; live: boolean; why: string }[];
  misses: { site: string; what: string; why: string }[];
  changed: [string, string, string][];
  /** [site, what]: files that differ from WordPress.org's copies. For the agency, not in the report. */
  differs: [string, string][];
  choices: ReportChoices;
  branding: ReportBranding;
  own: boolean;
};
/** Its pages by name: a page that didn't change keeps its name. `darker`: the accent as words use it. */
export type DrawnReport = { pages: string[]; missing: string; darker: string | null; summary: string[] };
export type ReportEdits = { choices: ReportChoices; branding: ReportBranding };
export type SavedReport = { id: number; pdf: string; html: string };
/** `here`: the PDF is still where it was saved. */
export type PastReport = { id: number; client_id: number | null; client: string; month: string; sites: number; made_at: number; pdf: string; html: string; here: boolean; sent_at: number | null; sent_to: string };
/** `copy`: also to the address it is sent from, which the client doesn't see. */
export type ReportMail = { to: string[]; copy: boolean; subject: string; message: string };
export type ScheduleEdit = { client_id: number; on: boolean; day: number; hour: number; /** Without a person. */ send: boolean; channel_id: number | null; mail: ReportMail };
/** When a client's report is made, or for a client without one what a new schedule starts from. */
export type ReportSchedule = ScheduleEdit & {
  client: string;
  email: string;
  sites: number;
  saved: boolean;
  /** A report was looked at and sent to these people from this account, so the next may go by itself. */
  reviewed: boolean;
  business: string;
  next: { month: string; at: number } | null;
  /** Months nothing was made for, newest first. */
  missed: string[];
  /** The month before this one, when nothing was made for it. */
  last_month: string | null;
  last_sent: number | null;
};
/** A client's report for a month that isn't settled yet. */
export type ReportRun = {
  id: number;
  client_id: number;
  client: string;
  month: string;
  state: "making" | "ready" | "sending" | "sent" | "unsure" | "failed" | "dismissed";
  /** It goes out, or is tried again, without anybody pressing. */
  goes: boolean;
  report_id: number | null;
  holes: string[];
  message: string;
  next_at: number | null;
  made_at: number | null;
  sent_at: number | null;
  sent_to: string;
  /** It may have been sent then: nobody knows. */
  maybe_at: number | null;
};
/** The file that will be sent, page by page, and the email it goes with. `stops`: why it can't go now. */
export type RunLook = { run: ReportRun; pages: string[]; summary: string[]; sha: string; mail: ReportMail; from: string | null; stops: string | null };
export type GscStatus = { on: boolean; client: boolean; connected: boolean };
export type Imported = { sites: number; clients: number; costs: number; update_rules?: number; not_connected: string[] };

export type Removed = { signed_out: boolean; message: string };

/** One plugin or theme on one site. `id` is the plugin file or the theme folder. */
export type Item = {
  id: string;
  name: string;
  version: string;
  active: boolean;
  auto_update: boolean | null;
  update: string | null;
  /** The version from before the last update, kept on the site: it can be put back. */
  kept_version?: string | null;
  /** An update rule holds this update. */
  held?: Held | null;
};

export type Inventory = {
  wordpress: string | null;
  wordpress_update: string | null;
  wordpress_held?: Held | null;
  plugins: Item[];
  themes: Item[];
  translations: number;
  updates_known: boolean;
  needs_credentials: boolean;
};

export type SiteInventory = { site_id: number; fetched_at: number; inventory: Inventory };

/** A change to one site, as the core runs it. */
export type Action =
  | { do: "update_plugin"; plugin: string }
  | { do: "rollback_plugin"; plugin: string; version: string }
  | { do: "activate_plugin"; plugin: string }
  | { do: "deactivate_plugin"; plugin: string }
  | { do: "delete_plugin"; plugin: string }
  | { do: "auto_update_plugin"; plugin: string; on: boolean }
  | { do: "install_plugin"; source: string; activate: boolean }
  | { do: "update_theme"; theme: string }
  | { do: "rollback_theme"; theme: string; version: string }
  | { do: "activate_theme"; theme: string }
  | { do: "delete_theme"; theme: string }
  | { do: "update_core" }
  | { do: "update_translations" }
  | { do: "install_zip"; file: string; name: string; kind: "plugin" | "theme"; activate: boolean; overwrite: boolean }
  | { do: "publish_post"; post_type: string; title: string; body: string; status: string; date?: string; terms?: Record<string, string[]> }
  | { do: "set_post_status"; post_type: string; post_id: number; title: string; status: string }
  | { do: "trash_post"; post_type: string; post_id: number; title: string }
  | { do: "untrash_post"; post_type: string; post_id: number; title: string }
  | { do: "update_product"; product_id: number; name: string; regular_price?: string; sale_price?: string; stock_quantity?: number };

export type Change = { site_id: number; action: Action };

export type JobItem = {
  id: number;
  site_id: number | null;
  site_name: string;
  action: Action;
  label: string;
  from_version: string | null;
  to_version: string | null;
  /** "skipped": never sent, because an earlier change broke a site or the app closed before it. */
  state: "waiting" | "running" | "done" | "failed" | "rolled_back" | "skipped";
  /** While it runs, the step it is at. */
  message: string;
  /** The plugin a broken WordPress update's error comes from, while it is still on. */
  blamed?: { plugin: string; name: string } | null;
  /** A failed update whose new version is installed all the same, so trying again does nothing. */
  landed?: boolean;
  /** Waits for its site's update window, which opens then. */
  queued_for?: number | null;
  /** An update rule holds it as things are now: it would not run. */
  held?: Held | null;
  /** Not run, as the backup before it failed. */
  no_backup?: boolean;
};

export type Job = {
  id: number;
  title: string;
  created_at: number;
  finished_at: number | null;
  /** "agent" for a plan an AI agent proposed; it runs only after you confirm it. */
  proposed_by: "human" | "agent";
  /** The AI app that proposed an agent's plan, as it names itself (Claude, Cursor). Plain text. */
  agent_app: string | null;
  confirmed_at: number | null;
  declined_at: number | null;
  /** An agent's plan nobody answered within 7 days. It never runs; you can only remove it. */
  expired: boolean;
  items: JobItem[];
};

/** How much of a page changed. Only said when two pictures of it were compared. */
export type Looks = "same" | "small" | "different";
type Box = [number, number, number, number];
/** One page of a site in a job. The boxes are pixels in each picture: left, top, width, height. */
export type PicturePage = {
  id: number;
  path: string;
  /** Null: not compared, and `note` says why. */
  looks: Looks | null;
  note: string;
  areas: { before: Box; after: Box }[];
  before: boolean;
  after: boolean;
  before_at: number | null;
  taken_at: number | null;
  /** The files were deleted: "age", "room" or "person". */
  gone: string;
};
/** A site's pages before and after a job. `looks`: of the page that changed most. */
export type SitePictures = { site_id: number; site_name: string; step: "before" | "between" | "after" | "done"; looks: Looks | null; pages: PicturePage[] };
/** The browser that takes the pictures, and the room they use. */
export type Kept = { browser: { name: string; version: string } | null; bytes: number };

/** Who started something done through WP Sites HQ. */
export type Actor = "human" | "agent" | "agent_confirmed";
export type Entry = {
  id: number;
  at: number;
  actor: Actor;
  site_id: number | null;
  site_name: string;
  what: string;
  outcome: "done" | "failed" | "refused" | "waiting";
  detail: string;
};

export type Vulnerability = {
  kind: "plugin" | "theme" | "wordpress";
  id: string;
  name: string;
  installed: string;
  title: string;
  severity: string | null;
  fixed_in: string | null;
  link: string | null;
  /** WordPress is one problem, however many its version has. Missing: one. */
  count?: number;
  /** WordPress: one of them is rated high or critical, or needs no account. */
  urgent?: boolean;
  /** WordPress: the update to it (`left`: how many that version has); null when the connection can't see updates. */
  offer?: { version: string | null; left: number | null } | null;
  /** WordPress: what to do, in the core's own words. */
  todo?: string;
};
/** One of the known vulnerabilities in a version of WordPress. */
export type Advisory = { title: string; severity: string | null; link: string | null; unauthenticated: boolean };
export type Abandoned = { id: string; name: string; version: string; last_updated: number | null; closed: boolean; reason: string | null };
export type Differs = { name: string; modified: string[]; missing: string[]; added: string[] };
export type SecurityReport = {
  site_id: number;
  checked_at: number;
  vulnerabilities: Vulnerability[];
  abandoned: Abandoned[];
  checksums: { checked: number; not_verifiable: string[]; changed: Differs[] } | null;
  notes: string[];
  /** How many things the site runs nobody could answer for: finding nothing there says nothing. */
  unanswered?: number;
};

export type PageSpeed = { score: number; lcp: string; cls: string; tbt: string; at: number };
export type Monitor = {
  site_id: number;
  public: boolean;
  checked_at: number | null;
  up: boolean | null;
  status: number;
  ms: number;
  /** Why it's down. */
  error: string;
  /** Up, but the server refused the check. */
  note: string;
  /** The last check failed and is being tried again; the rest is what was last settled. */
  checking_since: number | null;
  /** The last check didn't count: this computer was offline. */
  offline: boolean;
  down_since: number | null;
  uptime_day: number | null;
  uptime_month: number | null;
  /** The last 24 hours, an hour each, oldest first: null where no check ran. */
  day: ({ ms: number | null; up: boolean } | null)[];
  cert_expires: number | null;
  /** When the certificate's end was last read; the same for the domain's below. */
  cert_seen: number | null;
  domain: string | null;
  domain_expires: number | null;
  domain_seen: number | null;
  domain_note: string;
  pagespeed: PageSpeed | null;
};

export type Found = { slug: string; name: string; version: string; active_installs: number; summary: string };

export type PluginVersions = { installed?: string; versions?: { version: string; current?: boolean }[]; notice?: string };

export type Taxonomy = { name: string; label: string; hierarchical: boolean; can_add: boolean; rest_base: string };

export type PostType = {
  name: string;
  label: string;
  singular: string;
  hierarchical: boolean;
  supports: string[];
  can_publish: boolean;
  can_delete: boolean;
  taxonomies: Taxonomy[];
  rest_base: string;
};

export type Summary = { id: number; title: string; status: string; date: string; modified: string; author: string; link: string };
export type Listing = { posts: Summary[]; total: number; page: number; pages: number };
export type Query = { post_type: string; status?: string; search?: string; page?: number };
export type Term = { id: number; name: string };

/** One block of a body. Editable blocks carry their text as HTML; others a short preview. */
export type Block = { index: number; name: string; depth: number; editable: boolean; html: string; level?: number };

export type Post = {
  id: number;
  post_type: string;
  title: string;
  status: string;
  date: string;
  modified: string;
  link: string;
  featured_image: number;
  featured_url: string | null;
  terms: Record<string, Term[]>;
  /** Custom fields without an underscore (Classic Monks only). */
  meta: Record<string, unknown>;
  builder: string | null;
  blocks: Block[];
  locked: string | null;
  /** Where a signed-in editor sees it as it is now, drafts too. */
  preview_link: string;
  slug: string;
  excerpt: string;
  author_id: number;
  author: string;
  parent: number;
  menu_order: number;
  /** Page template file; empty for the default. */
  template: string;
  /** Visitors type it to read the entry; empty when public. */
  password: string;
  /** Whether the site takes slug, author, page attributes and the password. */
  page_fields: boolean;
  choices: { authors: { id: number; name: string }[]; parents: { id: number; title: string }[]; templates: Record<string, string> };
};

/** A term picked by id, or typed by name (the site adds it). */
export type TermRef = number | string;

export type Draft = {
  title?: string;
  status?: string;
  terms?: Record<string, TermRef[]>;
  featured_image?: number;
  body?: string;
  edits?: { index: number; html: string }[];
  seen_modified?: string;
  /** "2026-11-02 09:30:00" in the site's time zone; a future date with publish schedules it. */
  date?: string;
  /** Custom fields to set; null removes one. */
  meta?: Record<string, unknown>;
  excerpt?: string;
  slug?: string;
  author?: number;
  parent?: number;
  menu_order?: number;
  template?: string;
  /** Empty makes it public again. */
  password?: string;
};

export type Revision = { id: number; date: string; author: string; title: string };

export type Media = {
  id: number;
  title: string;
  url: string;
  mime: string;
  alt: string;
  date: string;
  caption: string;
  description: string;
  file_name: string;
  author: string;
  width: number;
  height: number;
  /** Bytes; 0 when not known. */
  size: number;
  thumb: string;
  /** Entries using it, when asked for and the site can tell. */
  usage: number | null;
};
/** One page of a media library, and what the site takes. */
export type Library = { items: Media[]; total: number; allowed: Record<string, string>; limit: number };
export type MediaQuery = { page?: number; search?: string; kind?: string; month?: string; usage?: boolean };
export type MediaDetails = { alt?: string; title?: string; caption?: string; description?: string };
export type Moved = { done: number[]; skipped: [number, string][] };
/** A `media-progress` event: bytes sent of all, for the upload with this key. */
export type MediaProgress = { key: string; sent: number; total: number };

export type User = { id: number; username: string; email: string; name: string; role: string; registered: string };
export type Role = { id: string; name: string };
export type Users = { users: User[]; total: number; roles: Role[]; can_reset: boolean };
export type NewUser = { username: string; email: string; role: string };

export type CommentState = "pending" | "approved" | "spam" | "trash";
export type Comment = {
  id: number;
  post_id: number;
  post_title: string;
  author: string;
  email: string;
  content: string;
  date: string;
  status: CommentState;
  parent: number;
};
export type Comments = { comments: Comment[]; total: number };
export type Moderation = "approve" | "unapprove" | "spam" | "trash";

/** `depends_on`: the switch that shows this control on the dashboard (empty or absent: always shown). */
export type Toggle = { name: string; label: string; description: string; on: boolean; locked: boolean; depends_on?: string };
export type Setting = {
  name: string;
  label: string;
  description: string;
  control: string;
  options: string[];
  min: number | null;
  max: number | null;
  step: number | null;
  value: unknown;
  depends_on?: string;
};
/** Classic Monks' dashboard on one site. `elsewhere`: fields on a card that change only in WordPress. */
export type CmCard = { title: string; toggles: Toggle[]; settings: Setting[]; elsewhere: number };
export type CmSubtab = { key: string; label: string; description: string; cards: CmCard[] };
export type CmTab = { key: string; label: string; subtabs: CmSubtab[] };
export type Controls = { tabs: CmTab[]; on: number; total: number };
export type ActivityRow = { id: number; time: string; who: string; tool: string; status: string; summary: string; can_undo: boolean };
export type Activity = { rows: ActivityRow[]; total: number; page: number; pages: number };
/** `input` is the tool's arguments; `preview` the site's view of its target (a post's title, a user's name), when the tool has one. */
export type Approval = { id: number; tool: string; who: string; time: string; expires_in: number; input?: Record<string, unknown> | null; preview?: Record<string, unknown> | null };

/** One of Classic Monks Pro's lists on a site (crates/core/src/site_tools.rs). Never saved. Each row's `id` works
 * for one change: the list is read again after it. `off`: that part of Pro is turned off there. */
export type SiteList<T> = { rows: T[]; total: number | null; off: string | null };
export type LinkRow = { id: number; url: string; page: string; code: number; error: string; warning: boolean; checked: string };
export type EmailRow = { id: number; to: string; subject: string; status: string; error: string; at: string; can_send: boolean };
export type EmailList = SiteList<EmailRow> & { sent_rate: number | null };
export type TaskRow = { id: number; hook: string; args: string; at: number; schedule: string; interval: number; late: boolean };
export type TaskList = SiteList<TaskRow> & { stuck: boolean };
export type SnippetRow = { file: string; name: string; description: string; kind: string; on: boolean; runs: string };
/** `undo` takes it back, when the site logged the change for certain. */
export type ToolChange = { places: number; undo: number | null };

// Reads a page asks for first, started early (a nav item's hover or focus, or when the app is idle) by `warm`.
// Each warmed answer is used once, within 30 s; any change made from here, or any change the core reports,
// drops them all, so a screen never shows an answer older than the last change.
const warmed = new Map<string, { at: number; p: Promise<unknown> }>();
const WARM_MS = 30_000;
let warming = false;
function read<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const key = cmd + JSON.stringify(args ?? {});
  const hit = warmed.get(key);
  const fresh = hit && Date.now() - hit.at < WARM_MS;
  if (warming) {
    if (fresh) return hit.p as Promise<T>;
    const p = invoke<T>(cmd, args);
    warmed.set(key, { at: Date.now(), p });
    p.catch(() => warmed.delete(key));
    return p;
  }
  warmed.delete(key);
  return fresh ? (hit.p as Promise<T>) : invoke<T>(cmd, args);
}
/** Starts the api reads `f` makes now, for the screen that will ask for them next. */
export function warm(f: () => unknown) {
  warming = true;
  try {
    Promise.resolve(f()).catch(() => {});
  } finally {
    warming = false;
  }
}
/** Drops every warmed answer (after a change). */
export const cool = () => warmed.clear();

export const api = {
  status: () => invoke<CoreStatus>("core_status"),
  sites: () => invoke<Site[]>("sites_list"),
  /** The site's favicon as a `data:` URL, or null. Load again when `Site.icon` changes. */
  siteIcon: (id: number) => invoke<string | null>("site_icon", { id }),
  packageIcons: () => invoke<Record<string, number>>("package_icons"),
  packageIcon: (kind: "plugin" | "theme", slug: string) => invoke<string | null>("package_icon", { kind, slug }),
  addOAuth: (url: string, folder?: Folder) => invoke<Site>("site_add_oauth", { url, folder }),
  addBasic: (url: string, username: string, password: string, folder?: Folder) =>
    invoke<Site>("site_add_basic", { url, username, password, folder }),
  /** Set the site's folder password, or remove it with null. */
  setFolder: (id: number, folder: Folder | null) => invoke<Site>("site_set_folder", { id, folder }),
  cancelSignIn: () => invoke<void>("sign_in_cancel"),
  /** Switch a Basic mode site to the plugin installed on it, through the browser sign-in. */
  connectPlugin: (id: number) => invoke<Site>("site_connect_plugin", { id }),
  /** The WP Sites HQ plugin's newest release, checksum checked, saved in Downloads. */
  downloadPlugin: (id?: number) => invoke<PluginZip>("plugin_download", { id }),
  /** Starts a connection check and gives its id; `onCheckStep` hears each step. */
  checkStart: (ask: CheckAsk) => invoke<number>("check_start", ask),
  checkStop: (id: number) => invoke<void>("check_stop", { id }),
  /** The finished check as text to copy: no passwords, names or query strings. */
  checkReport: (id: number) => read<string>("check_report", { id }),
  onCheckStep: (f: (c: Check) => void) => listen<Check>("check-step", (e) => f(e.payload)),
  signInAgain: (id: number, username?: string, password?: string) =>
    invoke<Site>("site_sign_in_again", { id, username, password }),
  remove: (id: number) => invoke<Removed>("site_remove", { id }),
  removeWithBackups: (id: number) => invoke<Removed>("site_remove_with_backups", { id }),
  backups: () => invoke<Backups>("backups_list"),
  backupsOf: (id: number) => invoke<SiteBackups>("backups_of", { id }),
  backupLook: (id: number) => invoke<BackupLook>("backup_look", { id }),
  /** The last look with the lists as they are now. The site isn't asked; refused when that look is too old. */
  backupLookAgain: (id: number) => invoke<BackupLook>("backup_look_again", { id }),
  /** Both answer with the lists as they are kept, or say why something can't be on them. */
  leaveOut: (lists: LeaveOut) => invoke<LeaveOut>("backups_leave_out", { lists }),
  /** null: the site goes by those of all sites again. */
  leaveOutOf: (id: number, lists: LeaveOut | null) => invoke<LeaveOut>("backup_leave_out", { id, lists }),
  zipsSaid: (id: number) => invoke<void>("backup_zips_said", { id }),
  /** The files the lists left out of a backup, a hundred from this one on. */
  /** The largest folders of the site's newest finished backup that its lists don't leave out yet. */
  bigFolders: (id: number) => invoke<{ started_at: number; folders: LeftBy[] }>("backup_big_folders", { id }),
  leftFiles: (backup: number, from: number, gone: boolean) => invoke<{ total: number; files: { path: string; bytes: number }[] }>("backup_left", { id: backup, from, gone }),
  /** Opens the system's save dialog; false when it was closed. */
  leftSave: (backup: number, gone: boolean) => invoke<boolean>("backup_left_save", { id: backup, gone }),
  /** Starts one, or goes on with the site's unfinished one. */
  backupLookStop: (id: number) => invoke<void>("backup_look_stop", { id }),
  backupStart: (id: number) => invoke<number>("backup_start", { id }),
  /** Stops a backup or a check. What a backup has stays. */
  backupStop: (id: number) => invoke<void>("backup_stop", { id }),
  backupCheck: (id: number) => invoke<void>("backup_check", { id }),
  backupDelete: (id: number) => invoke<void>("backup_delete", { id }),
  recoveryKey: () => invoke<string>("backup_recovery_key"),
  recoveryKeySaved: () => invoke<void>("backup_key_saved"),
  /** Opens the system's folder dialog; false when it was closed. The backups there are move to it. */
  backupChooseFolder: () => invoke<boolean>("backup_choose_folder"),
  /** `agreed`: how many the person knows will be deleted. With more than that nothing is saved. */
  backupPlan: (id: number, plan: BackupPlan, agreed: number) => invoke<void>("backup_plan", { id, plan, agreed }),
  /** Those that aren't finished, and those that ended in the last day. */
  allRestores: () => invoke<Restore[]>("restore_list"),
  restoreLook: (backup: number) => invoke<RestoreLook>("restore_look", { id: backup }),
  /** `config`: also wp-config.php. `name`: what the person typed; the core compares it with the site's name. */
  restoreStart: (backup: number, what: RestoreWhat, config: boolean, name: string, byHand: boolean) => invoke<number>("restore_start", { id: backup, what, config, name, byHand }),
  /** Opens the system's save dialog; false when it was closed. */
  restoreSaveFile: (id: number) => invoke<boolean>("restore_save_file", { id }),
  restoreUploaded: (id: number) => invoke<void>("restore_uploaded", { id }),
  restoreHandLook: (id: number, which: DbChosen["which"] | null, typed: DbTyped | null) => invoke<HandLook>("restore_hand_look", { id, which, typed }),
  /** `database` and `host`: what the person saw and agreed to. */
  restoreConfirm: (id: number, database: string, host: string) => invoke<void>("restore_confirm", { id, database, host }),
  restorePassword: (id: number, password: string) => invoke<void>("restore_password", { id, password }),
  restoreStop: (id: number) => invoke<void>("restore_stop", { id }),
  restoreContinue: (id: number) => invoke<void>("restore_continue", { id }),
  restoreUndo: (id: number) => invoke<void>("restore_undo", { id }),
  restoreKeep: (id: number) => invoke<void>("restore_keep", { id }),
  restoreDiscard: (id: number) => invoke<void>("restore_discard", { id }),
  /** What the site got since the switch, which Undo loses. */
  restoreUndoLook: (id: number) => invoke<UndoLook>("restore_undo_look", { id }),
  /** What changed since then and Undo leaves as it is. Lists every file of the site: minutes on a big one. */
  restoreUndoFiles: (id: number, since: number) => invoke<string[]>("restore_undo_files", { id, since }),
  /** Ends either of the two. */
  restoreUndoLookStop: (id: number) => invoke<void>("restore_undo_look_stop", { id }),
  backupKeep: (id: number, on: boolean) => invoke<void>("backup_keep", { id, on }),
  /** How many would be deleted with these numbers, or if this site had a schedule. */
  backupsToGo: (what: { keep?: BackupKeep; id?: number }) => invoke<number>("backups_to_go", what),
  backupsKeep: (keep: BackupKeep, agreed: number) => invoke<void>("backups_keep", { keep, agreed }),
  backupsBeforeUpdate: (first: BackupFirst) => invoke<void>("backups_before_update", { first }),
  /** Without a key it asks for the folder (null when that was closed); with one it opens the same folder. */
  openBackupFolder: (key?: string) => invoke<OpenedBackups | null>("backup_folder_open", { key }),
  takeOverBackups: () => invoke<void>("backup_folder_take"),
  check: (id?: number) => invoke<void>("site_check", { id }),
  open: (id: number) => invoke<void>("site_open", { id }),
  setGroup: (id: number, group: string | null) => invoke<Site>("site_set_group", { id, group }),
  /** Saves the pages to check; new ones that don't work are left out and said why. */
  setCheckPages: (id: number, pages: string[]) =>
    invoke<{ site: Site; not_added: { path: string; why: string }[] }>("site_set_check_pages", { id, pages }),
  setTags: (id: number, tags: string[]) => invoke<Site>("site_set_tags", { id, tags }),
  addNote: (id: number, body: string) => invoke<Site>("site_add_note", { id, body }),
  deleteNote: (id: number, noteId: number) => invoke<Site>("site_delete_note", { id, noteId }),
  inventory: () => invoke<SiteInventory[]>("inventory_list"),
  refreshInventory: (id?: number) => invoke<void>("inventory_refresh", { id }),
  pluginVersions: (id: number, plugin: string) => invoke<PluginVersions>("plugin_versions", { id, plugin }),
  searchPlugins: (query: string) => invoke<Found[]>("plugin_search", { query }),
  security: () => invoke<SecurityReport[]>("security_list"),
  wordpressProblems: (version: string) => invoke<Advisory[]>("security_wordpress", { version }),
  scanSecurity: (id?: number) => invoke<void>("security_scan", { id }),
  monitors: () => invoke<Monitor[]>("monitors_list"),
  checkMonitors: (id?: number) => invoke<void>("monitors_check", { id }),
  pageSpeed: (id: number) => invoke<PageSpeed>("pagespeed_run", { id }),
  /** Opens an https link from a feed in the browser. */
  /** `site`: the link came from that site, so it must point at it. */
  openLink: (url: string, site?: number) => invoke<void>("link_open", { url, site }),
  jobs: () => invoke<Job[]>("jobs_list"),
  /** `backup`: before an update; without it as Settings say. */
  startJob: (title: string, changes: Change[], backup?: BackupFirst, pictures?: boolean) => invoke<Job>("job_start", { title, changes, backup, pictures }),
  picturesOf: (job: number) => invoke<SitePictures[] | null>("pictures_of", { job }),
  /** A `data:` URL of a PNG, or null when it is gone. */
  picture: (id: number, after: boolean, small: boolean) => invoke<string | null>("picture", { id, after, small }),
  picturesBrowser: () => invoke<Kept | null>("pictures_browser"),
  /** Somebody looked at a site's comparison, so its alert is over. */
  picturesSeen: async (job: number, site: number) => invoke<void>("pictures_seen", { job, site }),
  deletePictures: () => invoke<Kept>("pictures_delete"),
  openPicturePage: (id: number) => invoke<void>("picture_open_page", { id }),
  job: (id: number) => invoke<Job>("job_get", { id }),
  postTypes: (id: number) => read<PostType[]>("content_types", { id }),
  posts: (id: number, query: Query) => invoke<Listing>("content_list", { id, query }),
  post: (id: number, postType: string, postId: number) => invoke<Post>("content_get", { id, postType, postId }),
  terms: (id: number, taxonomy: string, search = "") => invoke<Term[]>("content_terms", { id, taxonomy, search }),
  createPost: (id: number, postType: string, draft: Draft) => invoke<Post>("content_create", { id, postType, draft }),
  editPost: (id: number, postType: string, postId: number, draft: Draft) =>
    invoke<Post>("content_edit", { id, postType, postId, draft }),
  trashPost: (id: number, postType: string, postId: number) => invoke<void>("content_trash", { id, postType, postId }),
  revisions: (id: number, postId: number) => invoke<Revision[]>("content_revisions", { id, postId }),
  restoreRevision: (id: number, postId: number, revisionId: number) =>
    invoke<string>("content_restore_revision", { id, postId, revisionId }),
  untrash: (id: number, postId: number) => invoke<string>("content_untrash", { id, postId }),
  /** ACF groups and values (screens/AcfFields.tsx reads them); null without ACF. */
  acf: (id: number, postId: number) => invoke<unknown>("content_acf", { id, postId }),
  saveAcf: (id: number, postId: number, fields: Record<string, unknown>) => invoke<{ values: Record<string, unknown>; undo: number | null }>("content_acf_save", { id, postId, fields }),
  media: (id: number, query: MediaQuery) => invoke<Library>("media_list", { id, query }),
  mediaItem: (id: number, mediaId: number) => invoke<Media>("media_get", { id, mediaId }),
  /** `data` is the picked file as base64; progress comes as `media-progress` events with `key`. */
  uploadMedia: (id: number, key: string, name: string, data: string, details: MediaDetails) => invoke<Media>("media_upload", { id, key, name, data, details }),
  replaceMedia: (id: number, mediaId: number, key: string, name: string, data: string, keepName: boolean) => invoke<Media>("media_replace", { id, mediaId, key, name, data, keepName }),
  stopMedia: (key: string) => invoke<void>("media_stop", { key }),
  updateMedia: (id: number, mediaId: number, details: MediaDetails) => invoke<Media>("media_update", { id, mediaId, details }),
  restoreMediaFile: (id: number, mediaId: number) => invoke<Media>("media_restore_file", { id, mediaId }),
  trashMedia: (id: number, ids: number[], back: boolean) => invoke<Moved>("media_trash", { id, ids, back }),
  onMediaProgress: (f: (p: MediaProgress) => void) => listen<MediaProgress>("media-progress", (e) => f(e.payload)),
  importMedia: (id: number, url: string, alt: string) => invoke<Media>("media_import", { id, url, alt }),
  users: (id: number, search: string, page = 1) => read<Users>("users_list", { id, search, page }),
  createUser: (id: number, user: NewUser) => invoke<User>("user_create", { id, user }),
  setRole: (id: number, userId: number, role: string) => invoke<void>("user_set_role", { id, userId, role }),
  deleteUser: (id: number, userId: number, reassign: number) => invoke<void>("user_delete", { id, userId, reassign }),
  sendReset: (id: number, userId: number) => invoke<string>("user_reset", { id, userId }),
  comments: (id: number, status: CommentState) => read<Comments>("comments_list", { id, status }),
  moderate: (id: number, commentId: number, action: Moderation) => invoke<void>("comment_moderate", { id, commentId, action }),
  reply: (id: number, commentId: number, postId: number, text: string) => invoke<void>("comment_reply", { id, commentId, postId, text }),
  login: (id: number) => invoke<void>("site_login", { id }),
  controls: (id: number) => read<Controls>("cm_controls", { id }),
  // label: the control's own words, for the activity log ("Turned on Plugin download").
  setFeature: (id: number, name: string, on: boolean, label?: string) => invoke<number | null>("cm_set_feature", { id, name, on, label }),
  setSetting: (id: number, name: string, value: unknown, label?: string) => invoke<number | null>("cm_set_setting", { id, name, value, label }),
  activity: (id: number, page: number) => invoke<Activity>("cm_activity", { id, page }),
  undo: (id: number, row: number) => invoke<void>("cm_undo", { id, row }),
  // The Site tools page. Plain calls: nothing of these lists waits in `warmed`.
  linksList: (site: number, warnings: boolean, offset: number) => invoke<SiteList<LinkRow>>("links_list", { site, warnings, offset }),
  replaceLink: (id: number, newUrl: string) => invoke<ToolChange>("link_replace", { id, newUrl }),
  undoLink: (undo: number) => invoke<void>("link_undo", { undo }),
  /** How many broken links the page has now. */
  rescanLinks: (id: number) => invoke<number>("links_rescan", { id }),
  emailsList: (site: number, status: string, search: string) => invoke<EmailList>("emails_list", { site, status, search }),
  resendEmail: (id: number) => invoke<void>("email_resend", { id }),
  tasksList: (site: number, search: string) => invoke<TaskList>("tasks_list", { site, search }),
  runTask: (id: number) => invoke<void>("task_run", { id }),
  deleteTask: (id: number) => invoke<ToolChange>("task_delete", { id }),
  undoTask: (undo: number) => invoke<void>("task_undo", { undo }),
  snippetsList: (site: number, search: string) => invoke<SiteList<SnippetRow>>("snippets_list", { site, search }),
  openSnippet: (site: number, file: string) => invoke<void>("snippet_open", { site, file }),
  siteToolsLeft: () => invoke<void>("site_tools_left"),
  approvals: (id: number) => invoke<Approval[]>("cm_approvals", { id }),
  openApproval: (id: number, op: number) => invoke<void>("cm_approval_open", { id, op }),
  agentAccessOn: (id: number) => invoke<Site>("agent_access_on", { id }),
  agentAccessOff: (id: number) => invoke<Site>("agent_access_off", { id }),
  plansWaiting: () => invoke<Job[]>("plans_waiting"),
  runJobNow: (id: number) => invoke<Job>("job_run_now", { id }),
  cancelJob: (id: number) => invoke<Job>("job_cancel", { id }),
  rules: () => invoke<Rules>("rules_list"),
  addRule: (rule: Omit<Rule, "id" | "created_at">) => invoke<Rules>("rule_add", { rule }),
  removeRule: (id: number) => invoke<Rules>("rule_remove", { id }),
  setSiteRules: (id: number, wait: number | null, window: UpdateWindow | null) => invoke<Site>("site_set_rules", { id, wait, window }),
  packageChanges: (kind: Rule["kind"], pkg: string, from: string, to: string) => invoke<Changes>("package_changes", { kind, package: pkg, from, to }),
  confirmPlan: (id: number) => invoke<Job>("plan_confirm", { id }),
  declinePlan: (id: number) => invoke<Job>("plan_decline", { id }),
  activityLog: (before?: number) => read<Entry[]>("activity_list", { before }),
  clients: () => read<Client[]>("clients_list"),
  saveClient: (client: Client) => invoke<Client>("client_save", { client }),
  deleteClient: (id: number) => invoke<void>("client_delete", { id }),
  setClient: (id: number, client: number | null) => invoke<void>("site_set_client", { id, client }),
  costs: () => read<Cost[]>("costs_list"),
  saveCost: (cost: Cost) => invoke<Cost>("cost_save", { cost }),
  deleteCost: (id: number) => invoke<void>("cost_delete", { id }),
  appSettings: () => read<AppSettings>("app_settings_get"),
  /** The newer version on GitHub Releases, or null when this one is the newest. */
  updateStatus: () => invoke<AppUpdate>("app_update_status"),
  updateCheck: () => invoke<AppUpdate>("app_update_check"),
  /**
   * Downloads if needed, checks the signature, installs and restarts. `whenIdle` (installing by itself) goes ahead
   * only with the setting on, the download done and no site work running; `false` means not now.
   */
  updateInstall: (whenIdle = false) => invoke<boolean>("app_update_install", { whenIdle }),
  /** Whether the system starts WP Sites HQ with this computer: its own answer, read each time. */
  autostart: () => invoke<boolean>("autostart_get"),
  setAutostart: (on: boolean) => invoke<boolean>("autostart_set", { on }),
  saveAppSettings: (settings: AppSettings) => invoke<AppSettings>("app_settings_save", { settings }),
  alerts: (past: boolean) => invoke<Alert[]>("alerts_list", { past }),
  alertsSeen: () => invoke<void>("alerts_seen"),
  hideAlert: (id: number, on: boolean) => invoke<void>("alert_hide", { id, on }),
  channels: () => invoke<Channel[]>("channels_list"),
  /** With `test` it is saved only when a test went out. No `secret` keeps the saved one. */
  saveChannel: (channel: ChannelEdit, secret: string | null, test: boolean) => invoke<void>("channel_save", { channel, secret, test }),
  testChannel: (id: number) => invoke<void>("channel_test", { id }),
  setChannelOn: (id: number, on: boolean) => invoke<void>("channel_set_on", { id, on }),
  deleteChannel: (id: number) => invoke<void>("channel_delete", { id }),
  /** Without a token: the bot being set up, or the one saved for this channel. */
  telegramStart: (token: string | null, id: number | null) => invoke<TelegramBot>("telegram_start", { token, id }),
  telegramWait: () => invoke<TelegramLooked>("telegram_wait"),
  telegramStop: () => invoke<void>("telegram_stop"),
  /** Rejects with what to do when the system shows no notices. */
  testNotice: () => invoke<void>("notice_test"),
  /** Whether the system's notification settings can be opened from here; `open` opens them. */
  noticeSettings: (open: boolean) => invoke<boolean>("notice_settings_open", { open }),
  /** Saves into Downloads; returns the file's path. */
  exportSites: (csv: boolean) => invoke<string>("sites_export", { csv }),
  importSites: (text: string) => invoke<Imported>("sites_import", { text }),
  /** What a CSV file or a MainWP export holds; nothing is added yet. */
  readSiteList: (text: string) => invoke<ListLine[]>("site_list_read", { text }),
  addSiteList: (list: ListLine[]) => invoke<number>("site_list_add", { list }),
  onboarding: () => invoke<Onboarding | null>("onboarding_get"),
  saveOnboarding: (at: Onboarding) => invoke<Onboarding | null>("onboarding_save", { at }),
  showFile: (path: string) => invoke<void>("file_show", { path }),
  bundles: () => invoke<Bundle[]>("bundles_list"),
  saveBundle: (bundle: Bundle) => invoke<Bundle>("bundle_save", { bundle }),
  deleteBundle: (id: number) => invoke<void>("bundle_delete", { id }),
  /** `data` is the file as base64. */
  stageZip: (name: string, data: string) => invoke<Staged>("zip_stage", { name, data }),
  searchContent: (query: string) => invoke<ContentFound>("content_search", { query }),
  products: (id: number, query: ProductQuery) => invoke<Products>("store_products", { id, query }),
  storeOverview: (id: number, days: number) => invoke<StoreOverview>("store_overview", { id, days }),
  cmReports: (id: number, days: number) => invoke<CmReports>("cm_reports", { id, days }),
  /** Reads the sites. `again`: the past report to make once more. "report-reading" says how far it is. */
  openReport: (ask: ReportAsk, again: number | null) => invoke<OpenReport>("report_open", { ask, again }),
  /** Lays it out with these edits; `keep` keeps them for the client's next report. */
  drawReport: (id: number, edits: ReportEdits, keep: boolean) => invoke<DrawnReport>("report_draw", { id, edits, keep }),
  /** One page as SVG. */
  reportPage: (id: number, page: string) => invoke<string>("report_page", { id, page }),
  saveReport: (id: number, edits: ReportEdits, documents: boolean) => invoke<SavedReport>("report_save", { id, edits, documents }),
  pastReports: () => invoke<PastReport[]>("reports_list"),
  schedules: () => invoke<ReportSchedule[]>("schedules_list"),
  saveSchedule: (edit: ScheduleEdit) => invoke<ReportSchedule>("schedule_save", { edit }),
  /** The reports that aren't settled: being made, to look at, or not sent. */
  runs: () => invoke<ReportRun[]>("runs_list"),
  lookAtRun: (id: number) => invoke<RunLook>("run_look", { id }),
  /** `sha` names the file that was looked at. `again`: they know it was sent before, or may have been. */
  sendRun: (id: number, press: { mail: ReportMail; sha: string; again: boolean }) => invoke<ReportRun>("run_send", { id, press }),
  makeRun: (client: number, month: string) => invoke<void>("run_make", { client, month }),
  makeRunAgain: (id: number) => invoke<void>("run_make_again", { id }),
  /** The open report `id`, with these edits, becomes the file of `run`. */
  useForRun: (run: number, id: number, edits: ReportEdits) => invoke<void>("run_use", { run, id, edits }),
  dismissRun: (id: number, undo: boolean) => invoke<ReportRun>("run_dismiss", { id, undo }),
  markRunSent: (id: number) => invoke<void>("run_mark_sent", { id }),
  saveRun: (id: number) => invoke<string>("run_save", { id }),
  setReportBranding: (client: number, own: boolean) => invoke<ReportBranding>("report_own_branding", { client, own }),
  setReportLogo: (client: number | null, data: string | null) => invoke<ReportLogo | null>("report_logo", { client, data }),
  /** The first page of a made-up report, with this branding when given. */
  reportExample: (branding?: ReportBranding) => invoke<string>("report_example", branding && { branding }),
  /** The branding every client's report starts from. */
  reportBranding: () => invoke<ReportBranding>("report_branding"),
  openFile: (path: string) => invoke<void>("file_open", { path }),
  gscStatus: () => read<GscStatus>("gsc_status"),
  gscSetClient: (id: string, secret: string) => invoke<GscStatus>("gsc_set_client", { id, secret }),
  gscConnect: () => invoke<GscStatus>("gsc_connect"),
  gscForget: () => invoke<GscStatus>("gsc_forget"),
};

// Any change made from here drops the warmed reads (see `warm`).
const CHANGES = /^(add|cancel|run|connect|download|signInAgain|remove|check|set|refresh|scan|start|create|edit|trash|restore|untrash|save|upload|replace|stop|update|import|delete|send|resend|rescan|moderate|reply|undo|agentAccess|confirm|decline|stage|make|gsc[A-Z])/;
for (const [name, f] of Object.entries(api) as [keyof typeof api, (...a: never[]) => unknown][])
  if (CHANGES.test(name)) (api as Record<string, unknown>)[name] = (...a: never[]) => (cool(), f(...a));


/** Whether this site's connection has this Classic Monks tool (Basic mode has none). */
/** A file the person picked, as base64 without the data: prefix. */
export function fileBase64(file: File): Promise<string> {
  return new Promise((ok, fail) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result).split(",", 2)[1] ?? "");
    r.onerror = () => fail("The file couldn't be read.");
    r.readAsDataURL(file);
  });
}

export function hasTool(s: Site, tool: string): boolean {
  const tools = s.capabilities.abilities;
  return s.mode === "classic_monks" && Array.isArray(tools) && tools.includes(tool);
}

/** Why this site's users or comments can't be managed here now, or null. Basic mode uses core REST. */
export function peopleBlocked(s: Site, tool: string): string | null {
  if (s.sign_in_again) return SIGN_IN(s);
  if (noTools(s)) return "WP Sites HQ was given no permissions on this site. Sign in again and allow what it may do.";
  if (s.mode === "classic_monks" && !hasTool(s, tool)) return "WP Sites HQ isn't allowed to change users and comments here. Sign in again and allow them.";
  return null;
}

/** A plugin WP Sites HQ connects through: Classic Monks, Classic Monks Pro or the WP Sites HQ plugin. */
export const isConnector = (id: string) => /^(classic-monks(-pro)?|wp-sites-hq)$/.test(id.split("/")[0].replace(/\.php$/, ""));

/** The connector plugin in a site's plugin list, the active one first. Basic mode sites list it too. */
export function connectorOf(inv?: Inventory | null): Item | undefined {
  const found = inv?.plugins.filter((p) => isConnector(p.id)) ?? [];
  return found.find((p) => p.active) ?? found[0];
}

/** For a Basic mode site that already has a connector plugin: what to do to use it, or null. */
export function basicPluginNote(p?: Item): string | null {
  if (!p) return null;
  return p.active
    ? `This site has the ${p.name} plugin, but it was added in Basic mode. Connect through the plugin to manage it here.`
    : `The ${p.name} plugin is installed on this site but turned off. Turn it on in the WordPress dashboard, then connect through the plugin.`;
}

/** Why Classic Monks itself can't be managed on this site, or null. `inv` is the site's inventory. */
export function cmBlocked(s: Site, inv?: Inventory | null): string | null {
  if (s.mode === "basic") return basicPluginNote(connectorOf(inv)) ?? "This site doesn't have Classic Monks. It's connected in Basic mode.";
  if (s.sign_in_again) return SIGN_IN(s);
  if (noTools(s)) return "WP Sites HQ was given no permissions on this site. Sign in again and allow what it may do.";
  if (!hasTool(s, "get-features")) return "WP Sites HQ isn't allowed to change Classic Monks here. Sign in again and allow it.";
  return null;
}

/** Why this site's content can't be managed here now, or null. */
export function contentBlocked(s: Site): string | null {
  if (s.sign_in_again) return SIGN_IN(s);
  if (noTools(s)) return "WP Sites HQ was given no permissions on this site. Sign in again and allow what it may do.";
  const tools = s.capabilities.abilities;
  if (s.mode === "classic_monks" && !(Array.isArray(tools) && tools.includes("list-post-types")))
    return "Classic Monks on this site is older. Update it, then check the site, to manage its content here.";
  return null;
}

/** A list from the core, loaded again whenever `event` fires. */
function useLive<T>(load: () => Promise<T>, event: string) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(() => {
    load().then(
      (d) => {
        setData(d);
        setError(null);
      },
      (e) => setError(String(e)),
    );
  }, [load]);
  useEffect(() => {
    reload();
    // The core says something changed: warmed reads may be older than that.
    const off = listen(event, () => (cool(), reload()));
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, [reload, event]);
  return { data, error, reload };
}

export const useBackups = () => useLive(api.backups, "backups-changed");
/** One site's: with hundreds of sites every site's are thousands. */
export const useBackupsOf = (id: number) => useLive(useCallback(() => api.backupsOf(id), [id]), "backups-changed");
export const useRestores = () => useLive(api.allRestores, "backups-changed");
export const useRuns = () => useLive(api.runs, "reports-changed");
export const useSchedules = () => useLive(api.schedules, "reports-changed");
export const useChannels = () => useLive(api.channels, "channels-changed");

const openAlerts = () => api.alerts(false);
const pastAlerts = () => api.alerts(true);
export const useAlerts = () => useLive(openAlerts, "alerts-changed");
export const usePastAlerts = () => useLive(pastAlerts, "alerts-changed");

/** New versions of WP Sites HQ: checked at start and every six hours by the app itself. */
export function useAppUpdate() {
  return useLive(api.updateStatus, "app-update");
}

/** Starting with this computer. `on` is null until the system answers, and when it can't. */
export function useAutostart() {
  const [on, setOn] = useState<boolean | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const reload = useCallback(
    () => api.autostart().then((v) => (setOn(v), setError(null)), (e) => (setOn(null), setError(String(e)))),
    [],
  );
  useEffect(() => void reload(), [reload]);
  /** Rejects with the reason, after reading what the system really has now. */
  const set = async (want: boolean) => {
    setBusy(true);
    try {
      setOn(await api.setAutostart(want));
    } catch (e) {
      await reload();
      throw e;
    } finally {
      setBusy(false);
    }
  };
  return { on, error, busy, set, reload };
}

/** Every site's monitors, as last measured. */
export function useMonitors() {
  const { data } = useLive(api.monitors, "monitors-changed");
  return data;
}

/** Every site's last security scan. */
export function useSecurity() {
  const { data, error, reload } = useLive(api.security, "security-changed");
  return { reports: data, error, reload };
}

/** What every site runs, by site id. */
export function useInventory() {
  const { data, error, reload } = useLive(api.inventory, "inventory-changed");
  const byId = useMemo(() => new Map((data ?? []).map((i) => [i.site_id, i])), [data]);
  return { inventory: data ? byId : null, error, reload };
}

/** AI agents' plans waiting for you, kept fresh. */
export function usePlans() {
  const { data, error, reload } = useLive(api.plansWaiting, "jobs-changed");
  return { plans: data, error, reload };
}

/** One job, kept fresh while it runs. */
/** Jobs with changes that still wait for an update window, newest first. */
export function useQueued() {
  const { data } = useLive(api.jobs, "jobs-changed");
  return useMemo(() => (data ?? []).filter((j) => !j.finished_at && j.items.some(isQueued)), [data]);
}
export const isQueued = (i: JobItem) => i.state === "waiting" && i.queued_for != null;
/** The rules, read again when one changes (the core says so as an inventory change). */
export const useRules = () => useLive(api.rules, "inventory-changed");

export function useJob(id: number) {
  const load = useCallback(() => api.job(id), [id]);
  const [job, setJob] = useState<Job | null>(null);
  useEffect(() => {
    const reload = () => load().then(setJob, () => {});
    reload();
    const off = listen("jobs-changed", reload);
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, [load]);
  return job;
}

/** A job's pictures, kept fresh while it runs. */
export function usePictures(job: number): SitePictures[] | null {
  const [list, setList] = useState<SitePictures[] | null>(null);
  useEffect(() => {
    const reload = () => void api.picturesOf(job).then(setList, () => {});
    reload();
    const off = listen("jobs-changed", reload);
    return () => void off.then((f) => f()).catch(() => {});
  }, [job]);
  return list;
}

const TOOL: Record<Action["do"], string> = {
  update_plugin: "update-plugin",
  rollback_plugin: "rollback-plugin",
  activate_plugin: "activate-plugin",
  deactivate_plugin: "deactivate-plugin",
  delete_plugin: "uninstall-plugin",
  auto_update_plugin: "set-plugin-auto-update",
  install_plugin: "install-plugin",
  update_theme: "update-theme",
  rollback_theme: "restore-previous-version",
  activate_theme: "activate-theme",
  delete_theme: "delete-theme",
  update_core: "update-core",
  update_translations: "update-translations",
  install_zip: "install-zip",
  publish_post: "create-post",
  set_post_status: "update-post",
  trash_post: "delete-post",
  untrash_post: "untrash-post",
  update_product: "update-products",
};
const BASIC: Action["do"][] = ["activate_plugin", "deactivate_plugin", "delete_plugin", "install_plugin", "publish_post", "set_post_status", "trash_post"];

/** Whether this site's connection can make this kind of change (the core checks again). */
export function can(s: Site, what: Action["do"], tool = TOOL[what]): boolean {
  if (s.mode === "basic") return BASIC.includes(what);
  const tools = s.capabilities.abilities;
  return Array.isArray(tools) && tools.includes(tool);
}

/** Sites that can't be changed now, and why, in a few words. */
export function blocked(s: Site, inv: SiteInventory | undefined): string | null {
  if (s.sign_in_again) return SIGN_IN(s);
  if (s.health === "down") return "Down when last checked. Check the site first.";
  if (noTools(s)) return "WP Sites HQ was given no permissions on this site. Sign in again and allow what it may do.";
  if (!inv) return "Not read yet. Check the site.";
  return null;
}

/** Fewer than 1000 as is; then "12k", "1.2M". */
export function count(n: number): string {
  if (n >= 1_000_000) return `${+(n / 1_000_000).toFixed(1)}M`;
  if (n >= 1000) return `${Math.round(n / 1000)}k`;
  return String(n);
}

/** Every site, kept fresh when the core says something changed. */
export function useSites() {
  const [sites, setSites] = useState<Site[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const reload = useCallback(() => {
    api.sites().then(
      (s) => {
        setSites(s);
        setError(null);
      },
      (e) => setError(String(e)),
    );
  }, []);
  useEffect(() => {
    reload();
    const off = listen("sites-changed", () => (cool(), reload()));
    return () => {
      off.then((f) => f()).catch(() => {});
    };
  }, [reload]);
  return { sites, error, reload };
}

export type Tone = "ok" | "warning" | "danger" | "unknown";

/** Added from a list, and still to be signed in to for the first time. */
export const neverSignedIn = (s: Site) => s.sign_in_again && s.api_url === "";

/** The button that signs a site in. */
export const signInWord = (s: Site) => (neverSignedIn(s) ? "Sign in" : "Sign in again");

const SIGN_IN = (s: Site) =>
  neverSignedIn(s) ? "You haven't signed in to this site yet. Sign in to work on it here." : "The sign-in for this site expired. Sign in again to work on it here.";

/** Connected with Classic Monks, but the sign-in ticked no tool groups, so it can't do anything. */
export function noTools(s: Site): boolean {
  const tools = s.capabilities.abilities;
  return s.mode === "classic_monks" && !s.sign_in_again && Array.isArray(tools) && tools.length === 0;
}

export const NO_TOOLS = "Connected, but WP Sites HQ was given no permissions. Sign in again and allow what it may do.";

/** Slow is a note on a healthy site, never a warning. */
export const slow = (s: Site) => s.health === "ok" && s.health_detail.startsWith("Slow");

/** What a healthy site's status leaves out: a slow answer, or a server that refused the check. */
export function noteOf(s: Site): string | null {
  if (slow(s)) return `${s.health_detail} It still works.`;
  return s.health === "ok" && s.health_detail.startsWith("Answered, but") ? s.health_detail : null;
}

/** The last check failed and is being tried again: not up, not down. */
export const checkingAgain = (m?: Monitor) => m?.checking_since != null;

/** What was settled before the check being tried again, beside "Checking again". */
export const lastSettled = (m: Monitor) => (m.up == null ? "Not checked before" : `${m.up ? "Was up" : "Was down"} ${ago(m.checked_at)}`);

/** What the status column says about a site; `was`: the last settled state, while it is checked again. */
export function siteStatus(s: Site): { tone: Tone; label: string; was?: string } {
  if (s.health === "down") return { tone: "danger", label: "Down" };
  if (neverSignedIn(s)) return { tone: "unknown", label: "Not signed in" };
  if (s.sign_in_again) return { tone: "warning", label: "Sign-in expired" };
  if (noTools(s)) return { tone: "warning", label: "No tools yet" };
  if (s.monitor && checkingAgain(s.monitor)) return { tone: "unknown", label: "Checking again", was: lastSettled(s.monitor) };
  switch (s.health) {
    case "ok":
      return { tone: "ok", label: slow(s) ? "Healthy, slow" : "Healthy" };
    case "warning":
      return { tone: "warning", label: "Needs a look" };
    default:
      return { tone: "unknown", label: "Not checked" };
  }
}

export function connectionLabel(s: Site): string {
  if (s.mode === "basic") return "Basic mode";
  const name = pluginName(s);
  if (noTools(s)) return `${name}, no tools`;
  if (s.capabilities.degraded === true) return `${name}, older`;
  return s.capabilities.operator === true ? `${name}, full access` : name;
}

type Host = { name?: unknown; version?: unknown };

/** Classic Monks Free calls itself Classic Monks. */
const hostName = (name: unknown) => (name === "Classic Monks" ? "Classic Monks Free" : typeof name === "string" && name ? name : null);

/** The plugin on this site is from before connector 1.1.0: it checks fewer pages, and keeps no earlier version. */
export function oldPlugin(s: Site): boolean {
  // One with no tools yet can't run an update at all, and never said its version.
  if (s.mode === "basic" || noTools(s)) return false;
  const v = (s.capabilities.connector as { version?: unknown } | undefined)?.version;
  const [major, minor] = (typeof v === "string" ? v : "0").split(".").map((n) => parseInt(n, 10) || 0);
  return major < 1 || (major === 1 && !(minor >= 1));
}

/** The plugin running the site's connector: WP Sites HQ, Classic Monks Free or Classic Monks Pro.
 * A Classic Monks from before the shared connector doesn't say which. */
export function pluginName(s: Site): string {
  return hostName((s.capabilities.plugin as Host | undefined)?.name) ?? "Classic Monks";
}

/** Classic Monks Pro is on the site, whether or not it is the plugin running the connector there. */
export function hasPro(s: Site): boolean {
  const c = s.capabilities.connector as { hosts?: Host[] } | undefined;
  const hosts = Array.isArray(c?.hosts) ? c.hosts : [];
  return s.mode === "classic_monks" && [pluginName(s), ...hosts.map((h) => h.name)].includes("Classic Monks Pro");
}

/** "Classic Monks Pro 2.6.0, connector 1.1.0", and the other plugins on the site that carry the
 * connector (only the newest copy runs). Null in Basic mode. */
export function connectorInfo(s: Site): { running: string; spare: string[] } | null {
  if (s.mode === "basic") return null;
  const c = s.capabilities.connector as { version?: unknown; hosts?: Host[] } | undefined;
  // Classic Monks 2.5.0 and older report no version.
  const plugin = s.cm_version ? `${pluginName(s)} ${s.cm_version}` : pluginName(s);
  if (typeof c?.version !== "string") return { running: `${plugin}, built-in connector`, spare: [] };
  const spare = (Array.isArray(c.hosts) ? c.hosts : [])
    .map((h) => hostName(h.name) && `${hostName(h.name)} ${String(h.version ?? "")}`.trim())
    .filter((h): h is string => !!h && !h.startsWith(`${pluginName(s)} `));
  return { running: `${plugin}, connector ${c.version}`, spare };
}

