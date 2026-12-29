// SPDX-License-Identifier: GPL-3.0-or-later
// The sidebar: every page by group, with what waits on each, and the theme at the foot.
import { useState } from "react";
import type { ThemeChoice } from "../theme";
import { CmLogo, Glyph, Lockup, type GlyphName } from "./ui";

const GROUPS = [
  ["", ["Overview"]],
  ["Your sites", ["Sites", "Updates", "Plugins", "Themes"]],
  ["Content", ["Content", "Media", "Users", "Comments"]],
  ["Care", ["Classic Monks", "Site tools", "Monitoring", "Security", "Backups"]],
  ["Business", ["Clients", "Store", "Reports"]],
  ["App", ["AI", "Settings"]],
] as const;

export const SECTIONS = GROUPS.flatMap(([, items]) => items);

// One of the design's line icons per sidebar item (Classic Monks shows its own mark).
export const NAV_ICONS: Record<(typeof SECTIONS)[number], GlyphName | null> = {
  Overview: "dashboard",
  Sites: "globe",
  Updates: "download",
  Plugins: "plug",
  Themes: "palette",
  Content: "file",
  Media: "image",
  Users: "users",
  Comments: "message",
  "Classic Monks": null,
  "Site tools": "sliders",
  Monitoring: "activity",
  Security: "shield",
  Backups: "history",
  Clients: "briefcase",
  Store: "bag",
  Reports: "chart",
  AI: "sparkle",
  Settings: "gear",
};
export type Section = (typeof SECTIONS)[number];
/** What waits on a page: the number, what it counts, and whether something is wrong. */
export type Counts = Partial<Record<Section, { n: number; say: string; alert?: boolean }>>;

const THEMES: [ThemeChoice, GlyphName, string][] = [
  ["system", "monitor", "Theme: same as my computer"],
  ["light", "sun", "Theme: light"],
  ["dark", "moon", "Theme: dark"],
];

type Theme = { choice: ThemeChoice; setChoice: (t: ThemeChoice) => void };

export function Themes({ choice, setChoice }: Theme) {
  return (
    <div className="themes" role="group" aria-label="Theme">
      {THEMES.map(([t, icon, label]) => (
        <button key={t} type="button" aria-label={label} aria-pressed={choice === t} data-tip={label} onClick={() => setChoice(t)}>
          <Glyph name={icon} />
        </button>
      ))}
    </div>
  );
}

type Props = Theme & { section: Section; onGo: (s: Section) => void; onPoint?: (s: Section) => void; counts: Counts; version?: string };

export function Rail({ section, onGo, onPoint, counts, version, choice, setChoice }: Props) {
  // Under 900px wide (and at 200% zoom) the nav folds behind a Menu button, so the page comes first.
  const [menu, setMenu] = useState(false);
  return (
    <nav className={menu ? "rail open" : "rail"} aria-label="Main">
      <div className="brand">
        <Lockup />
        <button type="button" className="btn sm rail-menu" aria-expanded={menu} aria-controls="rail-nav" onClick={() => setMenu(!menu)}>
          {menu ? "Close menu" : "Menu"}
          <Glyph name={menu ? "x" : "menu"} />
        </button>
      </div>
      <div className="rail-nav" id="rail-nav">
        {GROUPS.map(([g, items]) => (
          <div key={g || "top"}>
            {g && <p className="navgroup">{g}</p>}
            <ul>
              {items.map((s) => (
                <li key={s}>
                  <button
                    type="button"
                    className="navitem"
                    aria-current={s === section ? "page" : undefined}
                    onClick={() => {
                      onGo(s);
                      setMenu(false);
                    }}
                    onPointerEnter={() => onPoint?.(s)}
                    onFocus={() => onPoint?.(s)}
                  >
                    {NAV_ICONS[s] ? <Glyph name={NAV_ICONS[s]} /> : <CmLogo />}
                    {s}
                    {counts[s] && (
                      <span className={counts[s]!.alert ? "n alert" : "n"}>
                        {counts[s]!.n}
                        <span className="sr-only"> {counts[s]!.say}</span>
                      </span>
                    )}
                  </button>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
      <div className="foot">
        <div className="foot-row">
          <Themes choice={choice} setChoice={setChoice} />
          {version && <span className="ver">v{version}</span>}
        </div>
      </div>
    </nav>
  );
}
