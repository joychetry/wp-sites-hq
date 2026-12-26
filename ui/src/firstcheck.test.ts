// SPDX-License-Identifier: GPL-3.0-or-later
import { firstSite } from "../e2e/mock-first";
import type { Monitor } from "./api";
import { findings, logOf } from "./firstcheck";
import { site as like } from "./test-fixtures";

const { site, inventory, monitor, security } = firstSite("ob-found", like());
const m = { ...monitor, site_id: 1, up: true, error: "" } as Monitor;
const vuln = security!.vulnerabilities[0];

test("the most urgent finding leads, in Security's words, and the rest follow", () => {
  const down = findings(site, { monitor: { ...m, up: false, error: "The server didn't answer." }, inventory, report: security! });
  expect(down.lead).toMatchObject({ tone: "danger", title: "The site is down", go: { open: { section: "Monitoring" } } });
  expect(down.rows[0].title).toBe("Table Booker 2.3.1 has a known vulnerability");

  const updates = findings(site, { monitor: m, inventory, report: { ...security!, vulnerabilities: [] } });
  expect(updates.lead).toMatchObject({ tone: "warning", title: "6 updates waiting", count: undefined });

  // Every problem of one WordPress version is one advisory, so one problem.
  const core = { ...vuln, kind: "wordpress" as const, id: "wordpress", name: "WordPress", installed: "7.1.2", todo: "Update WordPress to 7.1.3." };
  const wp = findings(site, { monitor: m, inventory, report: { ...security!, vulnerabilities: [core] } });
  expect(wp.lead.title).toContain("WordPress 7.1.2");
  expect(wp.lead.text).toContain("Update WordPress to 7.1.3.");
  expect(logOf("security", site, { inventory, report: { ...security!, vulnerabilities: [core] } }).rows[0][1]).toBe("1 problem");
});

test("what didn't answer is said as not known, never as fine", () => {
  const none = findings(site, {});
  expect(none.lead).toMatchObject({ tone: "unknown", title: "Nothing wrong so far" });
  expect(none.rows.every((r) => r.tone === "unknown")).toBe(true);
  expect(logOf("home", site, { monitor: { ...m, up: null, offline: true } }).rows).toEqual([["This computer is offline", "Tries again by itself"]]);
  expect(logOf("security", site, {}).tone).toBe("warn");
  const partly = { ...security!, vulnerabilities: [], unanswered: 2 };
  expect(findings(site, { monitor: m, inventory, report: partly }).rows.map((r) => r.title)).toContain("Security is partly known");
});
