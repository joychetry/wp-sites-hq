// SPDX-License-Identifier: GPL-3.0-or-later
// What the window opens on: the first steps, the app, or the app with the demo sites. The core knows which
// (crates/core/src/onboarding.rs); the demo never gets past this file (core.ts).
import { lazy, Suspense, useEffect, useMemo, useRef, useState } from "react";
import App from "./App";
import { api, cool, type Onboarding as At } from "./api";
import { dismissAll, toast } from "./components/feedback";
import { setDemo } from "./core";
import { DONE, StartContext, type Open } from "./start";

const Onboarding = lazy(() => import("./screens/Onboarding").then((m) => ({ default: m.Onboarding })));

/** Settings of the window that a look at the demo may change for good. */
const KEEP = ["mc-theme"];

export default function Root() {
  const [at, setAt] = useState<At | null>(null);
  const [demo, setDemoOn] = useState(false);
  const [open, setOpen] = useState<Open>();
  // Closed in the middle last time: said on the step it opens on.
  const [resumed, setResumed] = useState(false);
  const now = useRef<At>(DONE);
  // Written one after the other, so an older step never lands on a newer one.
  const writing = useRef<Promise<unknown>>(Promise.resolve());
  const kept = useRef<Record<string, string>>({});

  useEffect(() => {
    // A core that can't say (it didn't start) is for the app to explain.
    api.onboarding().then((o) => o ?? DONE, () => ({ ...DONE, hidden: true })).then((o) => {
      now.current = o;
      setResumed(o.step !== "welcome" && o.step !== "done");
      setAt(o);
    });
  }, []);

  const start = useMemo(() => {
    const save = (change: Partial<At>) => {
      const next = { ...now.current, ...change };
      if (change.step && change.step !== now.current.step) dismissAll();
      now.current = next;
      setAt(next);
      if (change.step) setOpen(undefined);
      // Not saved means the steps open where they were before: no reason to stop anyone now.
      writing.current = writing.current.then(() => api.saveOnboarding(next)).catch(() => {});
    };
    return {
      save,
      finish: (to?: Open) => {
        save({ step: "done" });
        setResumed(false);
        setOpen(to);
      },
      openDemo: async () => {
        // What is still to be written goes to the real core before the demo takes its place.
        await writing.current;
        const { demoCore } = await import("./demo");
        kept.current = { ...localStorage };
        cool();
        dismissAll();
        setDemo(demoCore());
        setDemoOn(true);
      },
      leaveDemo: (step?: At["step"]) => {
        setDemo(null);
        cool();
        dismissAll();
        for (const k of Object.keys(localStorage)) if (!KEEP.includes(k) && !(k in kept.current)) localStorage.removeItem(k);
        for (const [k, v] of Object.entries(kept.current)) if (!KEEP.includes(k)) localStorage.setItem(k, v);
        setDemoOn(false);
        if (step) save({ step });
        toast("The demo sites are gone.");
      },
    };
  }, []);

  if (!at) return null;
  return (
    <StartContext.Provider value={{ at, demo, ...start }}>
      {at.step === "done" || demo ? (
        // Another key is another app: nothing of the real one is left in the demo, or the other way round.
        <App key={demo ? "demo" : "app"} open={demo ? undefined : open} />
      ) : (
        <Suspense fallback={null}>
          <Onboarding resumed={resumed} />
        </Suspense>
      )}
    </StartContext.Provider>
  );
}
