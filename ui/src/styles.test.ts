// SPDX-License-Identifier: GPL-3.0-or-later
// @vitest-environment node
// The one type scale and the one page system: every CSS size comes from a token, nothing is under 12px,
// and no screen file brings back its own page layout or an icon before a button's words.
import { readdirSync, readFileSync } from "node:fs";

const dir = new URL("./styles/", import.meta.url);
const files = [...readdirSync(dir).filter((f) => f.endsWith(".css")), ...readdirSync(new URL("screens/", dir)).map((f) => `screens/${f}`)];
const css = Object.fromEntries(files.map((f) => [f, readFileSync(new URL(f, dir), "utf8")]));
const tsxDirs = ["./screens/", "./components/", "./"];
const tsx = tsxDirs.flatMap((d) =>
  readdirSync(new URL(d, import.meta.url))
    .filter((f) => f.endsWith(".tsx") && !f.endsWith(".test.tsx"))
    .map((f) => [`${d}${f}`, readFileSync(new URL(`${d}${f}`, import.meta.url), "utf8")] as const),
);

// A size is a token, inherit, or relative to the parent (1em). Weight and family may come first in `font:`.
const SIZE = /^(var\(--fs[\w-]*\)|inherit|1em)$/;

describe("type scale", () => {
  it.each(files)("%s sizes text only from the --fs tokens", (f) => {
    const bad: string[] = [];
    for (const m of css[f].matchAll(/font-size:\s*([^;}]+)/g)) if (!SIZE.test(m[1].trim())) bad.push(m[0]);
    for (const m of css[f].matchAll(/[{;\s]font:\s*([^;}]+)/g)) {
      const v = m[1].trim();
      if (v === "inherit") continue;
      // "600 var(--fs-md)/1.4 var(--sans)": the size is the part before the slash or the family.
      const size = v.split(/\s+/).find((p) => /^(var\(--fs|[\d.]+(px|rem|em)|1em)/.test(p))?.split("/")[0];
      if (!size || !SIZE.test(size)) bad.push(m[0]);
      const lh = v.match(/\/(\S+)/)?.[1];
      if (lh && /px$/.test(lh)) bad.push(m[0]);
    }
    for (const m of css[f].matchAll(/line-height:\s*([^;}]+)/g)) if (/px/.test(m[1])) bad.push(m[0]);
    expect(bad).toEqual([]);
  });

  it("has no type token under 12px", () => {
    const sizes = [...css["tokens.css"].matchAll(/--fs[\w-]*:\s*([\d.]+)rem/g)].map((m) => Number(m[1]) * 16);
    expect(sizes.length).toBeGreaterThan(5);
    expect(Math.min(...sizes)).toBeGreaterThanOrEqual(12);
  });

  it("sets no font size inline", () => {
    expect(tsx.filter(([, s]) => /fontSize/.test(s)).map(([f]) => f)).toEqual([]);
  });
});

describe("radius system", () => {
  // Every corner comes from the scale in tokens.css (audit.md, section 3): a --radius-* token, a circle, or none.
  it.each(files.filter((f) => f !== "tokens.css"))("%s rounds corners only with the --radius tokens", (f) => {
    const bad = [...css[f].matchAll(/border-radius:\s*([^;}]+)/g)]
      .filter((m) => !m[1].trim().split(/\s+/).every((p) => /^(var\(--radius(-xs|-sm|-lg|-xl|-pill|-tile)?\)|50%|0)$/.test(p)))
      .map((m) => m[0]);
    expect(bad).toEqual([]);
  });
});

describe("page system", () => {
  it("leaves page layout to components/page.tsx", () => {
    const bad = files.filter((f) => f.startsWith("screens/") && /\.scroll\.page|\.split-r|\.filters|\.mfilters|\.cfilter|\.phead-acts/.test(css[f]));
    expect(bad).toEqual([]);
    expect(tsx.filter(([, s]) => /"scroll page|className="filters|"split-r"/.test(s)).map(([f]) => f)).toEqual([]);
  });

  // Back / previous / return buttons start with the left arrow; every other button puts its icon after its words.
  const BACK = /^\s*(Back|Previous|Return|Go back|\{back\b)/;
  const opensButton = (s: string, at: number) => /^<(Button|button)\b/.test(s.slice(s.lastIndexOf("<", at - 1)));

  it("puts a button's icon after its words, except the back arrow", () => {
    // An icon (a Glyph, a conditional Glyph or the disc) that opens a button with words after it is the old, reversed order.
    const ICON = /(<span className="btn-disc">\s*<Glyph[^>]*\/>\s*<\/span>|\{[^{}]*&&\s*<Glyph[^>]*\/>\}|<Glyph[^>]*\/>)\s*[^\s<}):]/g;
    const bad = tsx.flatMap(([f, s]) =>
      [...s.matchAll(ICON)]
        .filter((m) => opensButton(s, m.index))
        .filter((m) => !(m[1] === '<Glyph name="arrow-left" />' && BACK.test(s.slice(m.index + m[1].length))))
        .map(() => f),
    );
    expect(bad).toEqual([]);
  });

  it("puts an inline svg icon after a button's words too", () => {
    // A raw <svg> (or a const that holds one, like the month field's calendar) that opens a button with words after it.
    const bad = tsx.flatMap(([f, s]) => {
      const names = [...s.matchAll(/const (\w+) = \(\s*<svg\b/g)].map((m) => m[1]);
      const icon = new RegExp(`<svg\\b[\\s\\S]*?<\\/svg>${names.map((n) => `|\\{${n}\\}`).join("")}`, "g");
      return [...s.matchAll(icon)]
        .filter((m) => opensButton(s, m.index) && /^\s*$/.test(s.slice(s.lastIndexOf(">", m.index - 1) + 1, m.index)))
        .filter((m) => !/^\s*<\//.test(s.slice(m.index + m[0].length)))
        .map((m) => `${f}: ${s.slice(m.index, m.index + 40)}`);
    });
    expect(bad).toEqual([]);
  });

  it("starts every back and previous button with the left arrow", () => {
    // Words like "Back to pages" right after a button opens, with no arrow before them (the `back` prop draws it in a disc).
    const lead = (s: string, at: number) => /\sback[\s>]/.test(s.slice(s.lastIndexOf("<", at - 1), at + 1));
    const bad = tsx.flatMap(([f, s]) =>
      [...s.matchAll(/>(?=\s*(Back(?! up)|Previous|Return|Go back|\{back\b))/g)]
        .filter((m) => opensButton(s, m.index + 1) && !lead(s, m.index))
        .map((m) => `${f}: ${s.slice(m.index, m.index + 40)}`),
    );
    expect(bad).toEqual([]);
    // And the left arrow means back: it never sits before other words, nor after any.
    // ui.tsx is exempt: its Button draws the arrow for the `back` prop.
    const misused = tsx.filter(([f]) => !f.endsWith("/ui.tsx")).flatMap(([f, s]) => [...s.matchAll(/<Glyph name="arrow-left" \/>/g)].filter((m) => !BACK.test(s.slice(m.index + m[0].length))).map(() => f));
    expect(misused).toEqual([]);
  });
});

// The AI page's cards are called .log and .how too: a rule for the bare class here changes them once first steps was opened.
it("first steps keeps its lists to itself", () => {
  const bare = [...css["screens/onboarding.css"].matchAll(/(?:^|[,}])\s*(\.(?:log|how)\b[^,{]*)/gm)].map((m) => m[1].trim());
  expect(bare).toEqual([]);
});

describe("table system", () => {
  // Every app table (.t) is named, and opens with a <colgroup> from the one column spec in base.css, with one c-fill column.
  const SPEC = /^c-(tick|fill|status|version|date|num|text|wide|act|act-lg)$/;
  const tables = tsx.flatMap(([f, s]) => [...s.matchAll(/<table\b[^>]*className="t\b[\s\S]*?<\/table>/g)].map((m) => [f, m[0]] as const));

  it("a page's own column width wins over the shared one, which is loaded later", () => {
    const weak = files.filter((f) => f.startsWith("screens/")).flatMap((f) => [...css[f].matchAll(/(?:^|[,{}])\s*(\.[\w-]+ col\.c-[\w-]+)/gm)].map((m) => `${f}: ${m[1]}`));
    expect(weak).toEqual([]);
  });

  it("finds the tables", () => expect(tables.length).toBeGreaterThan(10));

  it.each(tables.map(([f, t], i) => [`${f} #${i}`, t]))("%s has a name and the column spec", (_, t) => {
    const open = t.slice(0, t.indexOf(">", t.indexOf("className=")) + 1);
    expect(open).toMatch(/aria-label(ledby)?=/);
    const group = t.match(/<colgroup>([\s\S]*?)<\/colgroup>/)?.[1];
    expect(group, "a <colgroup> right after <table>").toBeTruthy();
    const cols = [...group!.matchAll(/<col\b[^>]*className="([^"]+)"/g)].map((m) => m[1]);
    expect(cols.length).toBeGreaterThan(0);
    expect(cols.filter((c) => !SPEC.test(c))).toEqual([]);
    expect(cols.filter((c) => c === "c-fill").length).toBe(1);
    expect(t.indexOf("<colgroup>")).toBeLessThan(t.search(/<thead|<tbody/));
  });
});
