// SPDX-License-Identifier: GPL-3.0-or-later
// Where the person is in the first steps, for the parts of the app that show them: the setup list, the
// first-visit notes, What's new and the demo's way out. Root.tsx holds it.
import { createContext, useContext } from "react";
import type { Onboarding } from "./api";
import type { Section } from "./components/Rail";

/** What everything that would change or send something answers in the demo. */
export const DEMO_SAYS = "These are demo sites, so nothing was sent.";

/** Where the app opens when a step sends the person on. */
export type Open = { section: Section; site?: number };

export const DONE: Onboarding = { step: "done", url: "", site_id: null, news: false, hidden: false, seen: [], agent: false };

type Start = {
  at: Onboarding;
  save: (change: Partial<Onboarding>) => void;
  /** The first steps are over; `open` is where to go, else Overview. */
  finish: (open?: Open) => void;
  demo: boolean;
  /** Shows the made-up sites; nothing real stays on screen. */
  openDemo: () => void;
  /** Back to the real app, at a step or where it was. */
  leaveDemo: (step?: Onboarding["step"]) => void;
};

export const StartContext = createContext<Start>({
  // Screens drawn on their own (tests) have nothing left to set up.
  at: { ...DONE, hidden: true, seen: ["Updates", "Reports", "AI"] },
  save: () => {},
  finish: () => {},
  demo: false,
  openDemo: () => {},
  leaveDemo: () => {},
});
export const useStart = () => useContext(StartContext);
