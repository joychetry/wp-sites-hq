// SPDX-License-Identifier: GPL-3.0-or-later
// A side sheet over the page (bulk actions, editing), or a centred dialog (adding a site). Esc closes it.
import { useEffect, useRef, useState, type ReactNode } from "react";
import { Button, Glyph } from "./ui";

const FOCUSABLE = "input:not([disabled]), textarea:not([disabled]), select, button:not([disabled]), [href], [tabindex='0']";
/** What Tab stops at: tabs and lists have one stop, the rest of them is for the arrow keys. */
const focusables = (root: HTMLElement) => [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.offsetParent && el.tabIndex >= 0);
/** The first control under `root`, or the sheet itself while it has none, so Esc and Tab always work. */
const enter = (sheet: HTMLElement | null, root: HTMLElement | null) => {
  for (const el of root?.querySelectorAll<HTMLElement>(FOCUSABLE) ?? []) {
    if (el.matches(".sheet-x") || el.tabIndex < 0) continue;
    el.focus();
    // One that is hidden doesn't take it.
    if (document.activeElement === el) return;
  }
  sheet?.focus();
};
/** Back to what opened a dialog, or to the page when that is gone or was never focused. */
export const giveBack = (opener: HTMLElement | null) => {
  opener?.focus?.();
  if (document.activeElement === document.body) document.getElementById("content")?.focus({ preventScroll: true });
};

type Props = {
  title: string;
  intro?: ReactNode;
  /** Under the title and intro, in the head: a stepper (components/JobSheet.tsx). */
  steps?: ReactNode;
  /** A tile before the title, like the design's dialogs. */
  icon?: ReactNode;
  /** A centred dialog instead of the side sheet. */
  dialog?: boolean;
  /** As tall as its content (up to the window), for short plans. */
  fit?: boolean;
  /** The foot's buttons; a dialog that only shows something may have none. */
  footer?: ReactNode;
  /** A form worth typing in: once something was typed, Esc, the cross and a press beside it ask first. */
  asks?: boolean;
  onClose: () => void;
  children: ReactNode;
};

export function Sheet({ title, intro, steps, icon, dialog, fit, footer, asks, onClose, children }: Props) {
  const ref = useRef<HTMLElement>(null);
  const typed = useRef(false);
  const [leaving, setLeaving] = useState(false);
  const leave = () => (asks && typed.current ? setLeaving(true) : onClose());
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    // The head's close button is last in line, so focus lands on the sheet's first real control.
    enter(ref.current, ref.current);
    const top = () => [...document.querySelectorAll('[aria-modal="true"]')].pop() === ref.current;
    // A step that replaces the focused button drops focus to the page: put it back on the new step's first control.
    // A button that turns itself off while it works would drop it too: the sheet holds it until the button works again.
    let held: HTMLElement | null = null;
    const lost = new MutationObserver(() => {
      if (!top()) return;
      if (!ref.current?.contains(document.activeElement)) enter(ref.current, ref.current!.querySelector<HTMLElement>(".content"));
      else if (document.activeElement!.matches(":disabled")) {
        held = document.activeElement as HTMLElement;
        ref.current.focus();
      } else if (held && document.activeElement === ref.current && held.isConnected && !held.matches(":disabled")) {
        held.focus();
        held = null;
      }
    });
    lost.observe(ref.current!, { childList: true, subtree: true, attributeFilter: ["disabled"] });
    // And Tab from anywhere outside (the page behind the scrim) comes back into the sheet.
    const tab = (e: KeyboardEvent) => {
      if (e.key !== "Tab" || !top() || ref.current?.contains(document.activeElement)) return;
      e.preventDefault();
      const all = focusables(ref.current!);
      (e.shiftKey ? all[all.length - 1] : all[0])?.focus();
    };
    document.addEventListener("keydown", tab, true);
    return () => {
      lost.disconnect();
      document.removeEventListener("keydown", tab, true);
      giveBack(opener);
    };
  }, []);
  return (
    <>
      <div className="scrim" onClick={leave} />
      <aside
        ref={ref}
        className={dialog ? "sheet dialog" : fit ? "sheet fit" : "sheet"}
        role="dialog"
        tabIndex={-1}
        aria-modal="true"
        aria-label={title}
        onInput={(e) => {
          if ((e.target as Element).matches("textarea, input:not([type=checkbox], [type=radio], [type=search])")) typed.current = true;
        }}
        onKeyDown={(e) => {
          if (e.key === "Escape") {
            e.stopPropagation();
            leave();
          } else if (e.key === "Enter" && !e.defaultPrevented && !e.nativeEvent.isComposing) {
            // Enter in a text box is the main button, never the dangerous one. Boxes with a list or a form of their own keep their Enter.
            const box = e.target as HTMLElement;
            if (box.matches("input:not([role], [type=search], [type=checkbox], [type=radio], [type=range], [type=file])") && !box.closest("form")) {
              // Without this the same key also presses what gets the focus once the sheet has closed.
              e.preventDefault();
              ref.current!.querySelector<HTMLElement>(":scope > footer .btn.primary:not(:disabled)")?.click();
            }
          } else if (e.key === "Tab") {
            // Keep Tab inside the sheet while it is open.
            const all = focusables(ref.current!);
            const [first, last] = [all[0], all[all.length - 1]];
            if (e.shiftKey && (document.activeElement === first || document.activeElement === ref.current)) {
              e.preventDefault();
              last?.focus();
            } else if (!e.shiftKey && document.activeElement === last) {
              e.preventDefault();
              first?.focus();
            }
          }
        }}
      >
        <header>
          {icon}
          <div>
            <h2>{title}</h2>
            {intro && <p>{intro}</p>}
            {steps}
          </div>
          <button type="button" className="icon-btn sheet-x" aria-label="Close" data-tip="Close (Esc)" onClick={leave}>
            <Glyph name="x" />
          </button>
        </header>
        <div className="content">{children}</div>
        {footer && <footer>{footer}</footer>}
      </aside>
      {leaving && <LeaveAsk onStay={() => setLeaving(false)} onLeave={onClose} />}
    </>
  );
}

/** Asked before what somebody typed is thrown away. */
export function LeaveAsk({ onStay, onLeave }: { onStay: () => void; onLeave: () => void }) {
  return (
    <Sheet
      dialog
      title="Close without saving?"
      onClose={onStay}
      footer={
        <>
          <Button onClick={onStay}>Keep editing</Button>
          <Button kind="danger" onClick={onLeave}>
            Close without saving
          </Button>
        </>
      }
    >
      <p>What you typed here is not saved yet.</p>
    </Sheet>
  );
}
