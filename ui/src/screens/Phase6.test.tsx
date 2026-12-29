// SPDX-License-Identifier: GPL-3.0-or-later
// Phase 6: security scan results, monitoring and safe updates.
import { render as draw, screen, fireEvent, within } from "@testing-library/react";
import type { ReactElement, ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Security, fixOf } from "./Security";
import { Day, Monitoring } from "./Monitoring";
import { expiry } from "../fleet";
import { site } from "../test-fixtures";
import { HeadSlot } from "../components/ui";
import type { Monitor, SecurityReport, SiteInventory } from "../api";
import { month } from "../format";

// The page head's action slot, as App gives it: the screen's main actions render there.
const head = document.body.appendChild(document.createElement("div"));
const InHead = ({ children }: { children: ReactNode }) => <HeadSlot.Provider value={head}>{children}</HeadSlot.Provider>;
const render = (ui: ReactElement) => draw(ui, { wrapper: InHead });

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
const mockInvoke = vi.mocked(invoke);
beforeEach(() => {
  mockInvoke.mockReset();
  // Every command answers, as Tauri does.
  mockInvoke.mockResolvedValue(null);
});

const A = site({ id: 1, name: "Alpha" });
const B = site({ id: 2, name: "Beta" });
const WOO = "woocommerce/woocommerce.php";
const inv = (update: string | null): SiteInventory => ({
  site_id: 1,
  fetched_at: 0,
  inventory: {
    wordpress: "7.1.3",
    wordpress_update: null,
    plugins: [{ id: WOO, name: "WooCommerce", version: "10.2.0", active: true, auto_update: false, update }],
    themes: [],
    translations: 0,
    updates_known: true,
    needs_credentials: false,
  },
});
const report: SecurityReport = {
  site_id: 1,
  checked_at: Date.now() / 1000 - 7200,
  vulnerabilities: [
    { kind: "plugin", id: WOO, name: "WooCommerce", installed: "10.2.0", title: "WooCommerce < 10.3 - Stored XSS", severity: "high", fixed_in: "10.3.0", link: "https://wpscan.com/v" },
    { kind: "wordpress", id: "", name: "WordPress", installed: "7.1.3", title: "Known vulnerabilities", severity: null, fixed_in: null, link: null, count: 46, urgent: true, offer: { version: null, left: null }, todo: "No update is offered on this site yet." },
  ],
  abandoned: [
    { id: "old/old.php", name: "Old Slider", version: "1.0", last_updated: Date.UTC(2023, 2, 5) / 1000, closed: false, reason: null },
    { id: "gone/gone.php", name: "Gone", version: "2.0", last_updated: null, closed: true, reason: "security-issue" },
  ],
  checksums: { checked: 3, not_verifiable: [], changed: [{ name: "WordPress", modified: ["wp-includes/version.php"], missing: [], added: ["wp-x.php"] }] },
  notes: [],
};

describe("Security", () => {
  test("lists vulnerabilities, abandoned plugins and changed files, and fixes through the plan", () => {
    const onPlan = vi.fn();
    render(<Security sites={[A, B]} reports={[report]} inventory={new Map([[1, inv("10.3.0")]])} onPlan={onPlan} />);
    expect(screen.getByText("Across 1 scanned site: 2 security problems, 2 abandoned plugins and 1 changed install.", { exact: false })).toBeInTheDocument();
    const vulns = screen.getByRole("list", { name: "Known vulnerabilities" });
    expect(within(vulns).getByText("Alpha, on 10.2.0")).toBeInTheDocument();
    expect(screen.getByRole("region", { name: "Security at a glance" })).toHaveTextContent("Sites clear0 of 2");
    expect(within(vulns).getByText("High")).toBeInTheDocument();
    expect(within(vulns).getByRole("heading", { name: "WordPress 7.1.3 has 46 known vulnerabilities" })).toBeInTheDocument();
    expect(within(vulns).getByText("No update is offered on this site yet.")).toBeInTheDocument();
    fireEvent.click(within(vulns).getByRole("button", { name: "Update to 10.3.0 on Alpha" }));
    expect(onPlan).toHaveBeenCalledWith("Update WooCommerce on Alpha", [
      expect.objectContaining({ from: "10.2.0", to: "10.3.0", change: { site_id: 1, action: { do: "update_plugin", plugin: WOO } } }),
    ]);
    fireEvent.click(screen.getByRole("button", { name: "Update 1 vulnerable plugin" }));
    expect(onPlan).toHaveBeenLastCalledWith("Update 1 vulnerable plugin", [expect.objectContaining({ label: "Update WooCommerce" })]);
    fireEvent.click(within(vulns).getByRole("button", { name: "Read more about WooCommerce < 10.3 - Stored XSS" }));
    expect(mockInvoke).toHaveBeenCalledWith("link_open", { url: "https://wpscan.com/v" });
    expect(screen.getByText(`No release since ${month("2023-03")}. Find a maintained one.`)).toBeInTheDocument();
    expect(screen.getByText("Closed on WordPress.org (security issue), so no more updates. Replace it.")).toBeInTheDocument();
    expect(screen.getByText("wp-includes/version.php (changed), wp-x.php (extra)")).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Not fully scanned" })).getByText("Not scanned yet.")).toBeInTheDocument();
    expect(screen.getByText("Scanned 2 hours ago")).toBeInTheDocument();
  });

  test("a fix is offered only when the site has an update that new", () => {
    const v = report.vulnerabilities[0];
    expect(fixOf(v, A, inv("10.3.0"))?.to).toBe("10.3.0");
    expect(fixOf(v, A, inv("10.2.5"))).toBeNull();
    expect(fixOf(v, A, inv(null))).toBeNull();
    expect(fixOf(report.vulnerabilities[1], A, inv("10.3.0"))).toBeNull();
    // Nothing can run on a site before its sign-in.
    expect(fixOf(v, { ...A, sign_in_again: true }, inv("10.3.0"))).toBeNull();
  });

  const core = (site_id: number, installed: string, version: string, left: number): SecurityReport => ({
    ...report,
    site_id,
    abandoned: [],
    checksums: null,
    vulnerabilities: [{ kind: "wordpress", id: "", name: "WordPress", installed, title: "Known vulnerabilities", severity: null, fixed_in: null, link: null, count: 46, urgent: true, offer: { version, left }, todo: left ? `Update to ${version}, which still has ${left} known vulnerabilities.` : `Update to ${version}, which has none known.` }],
  });
  const offered = (site_id: number, wordpress_update: string): SiteInventory => ({ ...inv(null), site_id, inventory: { ...inv(null).inventory, wordpress_update } });

  test("WordPress is one card for a version, opens to its whole list, and updates every site at once", async () => {
    const list = [
      { title: "WordPress Core 4.1.0 - 7.1.4 - Unauthenticated SQL Injection via Nested WP_Meta_Query Relation", severity: null, link: "https://wordfence.com/a", unauthenticated: true },
      { title: "A known vulnerability", severity: "high", link: null, unauthenticated: false },
    ];
    let fail = true;
    mockInvoke.mockImplementation(async (cmd: string) => {
      if (cmd !== "security_wordpress") return null;
      if (fail) throw "WPVulnerability didn't answer.";
      return list;
    });
    const onPlan = vi.fn();
    render(<Security sites={[A, B]} reports={[core(1, "7.1.3", "7.1.4", 24), core(2, "7.1.3", "7.2", 0)]} inventory={new Map([[1, offered(1, "7.1.4")], [2, offered(2, "7.2")]])} onPlan={onPlan} />);
    const vulns = screen.getByRole("list", { name: "Known vulnerabilities" });
    expect(within(vulns).getAllByRole("heading")).toHaveLength(1);
    expect(screen.getByRole("region", { name: "Security at a glance" })).toHaveTextContent("Security problems2 on 2 sites");
    expect(vulns).toHaveTextContent("Alpha: Update to 7.1.4, which still has 24 known vulnerabilities.");
    expect(vulns).toHaveTextContent("Beta: Update to 7.2, which has none known.");
    // Read only when it is opened; a failure can be tried again.
    expect(mockInvoke).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Show all 46" }));
    expect(await screen.findByRole("alert")).toHaveTextContent("The list didn't load. WPVulnerability didn't answer.");
    fail = false;
    fireEvent.click(screen.getByRole("button", { name: "Try again" }));
    const rows = within(await screen.findByRole("list", { name: "Known vulnerabilities in WordPress 7.1.3" })).getAllByRole("listitem");
    expect(mockInvoke).toHaveBeenLastCalledWith("security_wordpress", { version: "7.1.3" });
    expect(rows[0]).toHaveTextContent("Not ratedSomeone could read or change the site's database. No account is needed.");
    expect(rows[1]).toHaveTextContent("High");
    fireEvent.click(within(rows[0]).getByRole("button", { name: /^Read more about/ }));
    expect(mockInvoke).toHaveBeenLastCalledWith("link_open", { url: "https://wordfence.com/a" });
    expect(within(rows[1]).queryByRole("button")).toBeNull();

    fireEvent.click(within(vulns).getByRole("button", { name: "Update WordPress on 2 sites" }));
    expect(onPlan).toHaveBeenLastCalledWith("Update WordPress on 2 sites", [
      expect.objectContaining({ site: "Alpha", from: "7.1.3", to: "7.1.4", change: { site_id: 1, action: { do: "update_core" } } }),
      expect.objectContaining({ site: "Beta", to: "7.2" }),
    ]);
    expect(screen.getByRole("button", { name: "Run 2 security updates" })).toBeInTheDocument();
  });

  test("two versions of WordPress are two cards, and many sites are named on request", () => {
    const sites = Array.from({ length: 12 }, (_, i) => site({ id: i + 1, name: `Site ${i + 1}` }));
    render(<Security sites={sites} reports={sites.map((s) => core(s.id, s.id === 12 ? "7.1.4" : "7.1.3", "7.2", 0))} inventory={new Map()} onPlan={vi.fn()} />);
    const cards = screen.getAllByRole("heading", { name: /^WordPress 7/ });
    expect(cards.map((c) => c.textContent)).toEqual(["WordPress 7.1.3 has 46 known vulnerabilities", "WordPress 7.1.4 has 46 known vulnerabilities"]);
    const vulns = screen.getByRole("list", { name: "Known vulnerabilities" });
    expect(within(vulns).queryByText("Site 9")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "Show all 11 sites" }));
    expect(within(vulns).getByText("Site 9")).toBeInTheDocument();
  });

  test("a site nobody could answer for in full is not called clear", () => {
    const partly = { ...report, vulnerabilities: [], abandoned: [], checksums: null, notes: ["WordPress itself wasn't checked yet. The next scan does."], unanswered: 1 };
    const { rerender } = render(<Security sites={[A]} reports={[partly]} inventory={new Map()} onPlan={vi.fn()} />);
    expect(screen.getByText("Nothing found, but not everything could be checked.")).toBeInTheDocument();
    expect(screen.queryByText("Clear")).toBeNull();
    expect(screen.getByRole("region", { name: "Security at a glance" })).toHaveTextContent("Sites clear0 of 1");
    rerender(<Security sites={[A]} reports={[]} inventory={new Map()} onPlan={vi.fn()} />);
    expect(screen.queryByText("No known vulnerabilities.")).toBeNull();
    expect(screen.getAllByText("Not scanned yet.").length).toBeGreaterThan(0);
  });

  test("all clear, and scanning now", async () => {
    mockInvoke.mockResolvedValue(undefined);
    const clean = { ...report, vulnerabilities: [], abandoned: [], checksums: null, notes: ["Comparing files with WordPress.org needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site."] };
    render(<Security sites={[A]} reports={[clean]} inventory={new Map()} onPlan={vi.fn()} />);
    expect(screen.getByText("No known problems on 1 site.", { exact: false })).toBeInTheDocument();
    expect(within(screen.getByRole("region", { name: "Sites with no known problems" })).getByText("Clear")).toBeInTheDocument();
    expect(screen.getByText("Comparing files with WordPress.org needs the WP Sites HQ plugin, Classic Monks or Classic Monks Pro on the site.")).toBeInTheDocument();
    fireEvent.click(screen.getByRole("button", { name: "Scan all sites" }));
    expect(mockInvoke).toHaveBeenCalledWith("security_scan", { id: undefined });
    expect(await screen.findByRole("button", { name: "Scan all sites" })).toBeEnabled();
  });
});

const NOW = Date.now() / 1000;
const mon = (over: Partial<Monitor>): Monitor => ({
  site_id: 1,
  public: false,
  checked_at: NOW - 60,
  up: true,
  status: 200,
  ms: 412,
  error: "",
  note: "",
  checking_since: null,
  offline: false,
  down_since: null,
  uptime_day: 100,
  uptime_month: 99.8612,
  day: [...Array(22).fill(null), { ms: 400, up: true }, { ms: null, up: false }],
  cert_expires: NOW + 86400 * 40 + 60,
  cert_seen: NOW,
  domain: null,
  domain_expires: null,
  domain_seen: null,
  domain_note: "A local address: there's no domain to renew and PageSpeed can't reach it.",
  pagespeed: null,
  ...over,
});

describe("Monitoring", () => {
  test("an end is a warning and then urgent on the days the alerts use", () => {
    const at = (days: number, kind: "certificate" | "domain", seen = NOW) => expiry(NOW + 86400 * days + 60, seen, kind, NOW);
    expect(expiry(null, NOW, "domain")).toBeNull();
    expect([15, 14, 4, 3].map((d) => at(d, "certificate")!.tone)).toEqual(["ok", "warning", "warning", "danger"]);
    expect([31, 30, 8, 7].map((d) => at(d, "domain")!.tone)).toEqual(["ok", "warning", "warning", "danger"]);
    expect(at(40, "domain")).toMatchObject({ text: "40 days left", ends: "ends in 40 days" });
    expect(at(1, "domain")!.text).toBe("1 day left");
    expect(at(-1, "domain")).toMatchObject({ tone: "danger", text: "Expired", ends: "has ended" });
    // Not read since before it was due: nobody knows whether it was renewed.
    expect(at(-1, "domain", NOW - 86400 * 21)).toMatchObject({ tone: "warning", text: "Was due to end" });
  });

  test("with every site up the page still draws, and says so", () => {
    render(<Monitoring sites={[A, B]} monitors={[mon({}), mon({ site_id: 2 })]} />);
    expect(screen.getByText("Every home page answered at the last check.")).toBeInTheDocument();
  });

  test("many sites down are a count, not a list of names that stretches the cards", () => {
    const sites = [1, 2, 3, 4, 5].map((id) => site({ id, name: `Shop ${id}` }));
    render(<Monitoring sites={sites} monitors={sites.map((s) => mon({ site_id: s.id, up: false, status: 0 }))} />);
    expect(screen.getByRole("region", { name: "Your sites at a glance" })).toHaveTextContent("5 sites are down.");
    expect(screen.queryByText(/Shop 1, Shop 2/)).toBeNull();
  });

  test("shows up and down sites, expiry, and runs PageSpeed only where it can", async () => {
    const C = site({ id: 3, name: "Gamma" });
    const monitors = [
      mon({}),
      mon({ site_id: 2, public: true, ms: 538, uptime_day: 97.2222, domain: "beta.com", domain_expires: NOW + 86400 * 5 + 60, pagespeed: { score: 78, lcp: "1.8 s", cls: "0", tbt: "40 ms", at: NOW - 3600 } }),
      mon({ site_id: 3, public: true, up: false, status: 0, error: "The site didn't answer.", down_since: NOW - 600 }),
    ];
    render(<Monitoring sites={[A, B, C]} monitors={monitors} />);
    expect(screen.getByText(/^1 site is down: Gamma\./)).toBeInTheDocument();
    expect(screen.getByText("Gamma went down 10 min ago.")).toBeInTheDocument();
    const stats = screen.getByRole("region", { name: "Your sites at a glance" });
    expect(stats).toHaveTextContent("Home pages up2 of 3");
    expect(stats).toHaveTextContent("Average response475 ms");
    expect(stats).toHaveTextContent("Lowest: Beta at 78.");
    const table = screen.getByRole("table", { name: "Monitoring" });
    const [, alpha, beta, gamma] = within(table).getAllByRole("row");
    expect(within(alpha).getByText("200 OK")).toBeInTheDocument();
    expect(within(alpha).getByText("412 ms")).toBeInTheDocument();
    expect(within(alpha).getByText("99.86% over 30 days")).toBeInTheDocument();
    expect(within(alpha).getByText(/^Certificate: 40 days left/)).toBeInTheDocument();
    expect(within(alpha).getByText("Public sites only")).toBeInTheDocument();
    expect(within(alpha).queryByRole("button")).toBeNull();
    expect(within(gamma).getByText("Down")).toBeInTheDocument();
    expect(within(gamma).getByText("since 10 min ago")).toBeInTheDocument();
    expect(within(gamma).getByText("The site didn't answer.")).toBeInTheDocument();
    expect(within(gamma).getByText("Couldn't load")).toBeInTheDocument();
    fireEvent.click(within(gamma).getByRole("button", { name: "Check Gamma again" }));
    // Only the row's site is checked.
    expect(mockInvoke).toHaveBeenCalledWith("monitors_check", { id: 3 });
    expect(within(beta).getByRole("img", { name: /^Up 97.22% of the last 24 hours/ })).toBeInTheDocument();
    expect(within(beta).getByText("78 · Needs work")).toBeInTheDocument();
    expect(within(beta).getByText(/^Domain: /).closest("[data-tip]")).toHaveAttribute("data-tip", expect.stringMatching(/^beta\.com, /));
    expect(within(beta).getByText(/^Domain: 5 days left/).closest(".st")).toHaveClass("danger");
    expect(within(beta).getByText("Tested 1 hour ago")).toHaveAttribute("data-tip", "Main content shows in 1.8 s. Tested 1 hour ago.");
    mockInvoke.mockRejectedValue("Google's shared daily limit for PageSpeed tests without a key is used up. Try again tomorrow.");
    fireEvent.click(within(beta).getByRole("button", { name: "Test speed again on Beta" }));
    expect(mockInvoke).toHaveBeenCalledWith("pagespeed_run", { id: 2 });
    expect(await within(beta).findByText(/^Google.s shared daily limit/)).toBeInTheDocument();
  });
});

test("the last 24 hours draw a line through each hour's time, a gap where none ran, and red dots where it was down", () => {
  const day = [{ ms: 300, up: true }, { ms: 500, up: true }, null, { ms: 400, up: true }, { ms: null, up: false }, ...Array(19).fill(null)];
  const { container } = draw(<Day day={day} label="Up 75% of the last 24 hours" />);
  expect(screen.getByRole("img", { name: "Up 75% of the last 24 hours; 300 to 500 ms" })).toBeInTheDocument();
  const d = container.querySelector("path")!.getAttribute("d")!;
  expect(d.match(/[ML]/g)).toEqual(["M", "L", "M"]);
  expect(container.querySelectorAll("circle")).toHaveLength(1);
});
