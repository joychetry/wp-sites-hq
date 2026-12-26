// SPDX-License-Identifier: GPL-3.0-or-later
// The one way to the core. While the demo is on nothing gets through: its made-up sites answer instead
// (demo.ts), so real and demo data never meet and a demo sends nothing anywhere.
import { invoke as real } from "@tauri-apps/api/core";
import { listen as hear } from "@tauri-apps/api/event";

type Answer = (cmd: string, args?: Record<string, unknown>) => unknown;
let demo: Answer | null = null;

export const inDemo = () => demo !== null;
export const setDemo = (answer: Answer | null) => {
  demo = answer;
};

export function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  // The tests count a call without arguments as one argument.
  if (!demo) return args === undefined ? real<T>(cmd) : real<T>(cmd, args);
  const answer = demo;
  return Promise.resolve().then(() => answer(cmd, args) as T);
}

export const listen: typeof hear = (event, f, options) => {
  if (!demo) return options === undefined ? hear(event, f) : hear(event, f, options);
  return Promise.resolve(() => {});
};
