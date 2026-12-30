// SPDX-License-Identifier: GPL-3.0-or-later
// Sign-ins that wait in the browser, kept outside the pages: a page that was left while one waits finds it again.
// No import of the core here: the tests load this file before they stand in for it (test-setup.ts).
import { useSyncExternalStore } from "react";

type Waits = Record<string, { since: number }>;
let waits: Waits = {};
const subs = new Set<() => void>();
const set = (next: Waits) => {
  waits = next;
  subs.forEach((f) => f());
};
const drop = (key: string) => set(Object.fromEntries(Object.entries(waits).filter(([k]) => k !== key)));
/** An attempt of its own under this key; what an older one ends with is nobody's. */
const mark = (key: string) => {
  const mine = { since: waits[key]?.since ?? Date.now() };
  set({ ...waits, [key]: mine });
  return () => waits[key] === mine;
};

/** Forgets them all (tests start clean with it). */
export const forgetSignIns = () => set({});

/** What waits now, by key. */
export const useSignIns = () =>
  useSyncExternalStore(
    (f) => {
      subs.add(f);
      return () => subs.delete(f);
    },
    () => waits,
  );

/** Runs a sign-in under a key. One that is finished in the browser counts, whatever was pressed meanwhile. */
export async function signIn<T>(key: string, go: () => Promise<T>, done: (r: T) => void, failed: (e: string) => void) {
  const counts = mark(key);
  try {
    const r = await go();
    if (counts()) drop(key);
    done(r);
  } catch (e) {
    if (!counts()) return;
    drop(key);
    failed(String(e));
  }
}

/** Closes the one that waits and opens its page once more. */
export async function reopen(key: string, cancel: () => Promise<unknown>, again: () => void) {
  const counts = mark(key);
  await cancel().catch(() => {});
  if (counts()) again();
}
