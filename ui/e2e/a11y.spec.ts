// SPDX-License-Identifier: GPL-3.0-or-later
// axe on every screen, in both themes and both row heights, plus the
// keyboard and zoom checks axe can't do. Serious and critical issues fail.
import { expect, type Locator, test } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { choose, SCREENS, show } from "./screens";

for (const s of SCREENS) {
  for (const theme of ["light", "dark"]) {
    for (const density of ["comfortable", "compact"]) {
      test(`axe: ${s.name}, ${theme}, ${density}`, async ({ page }) => {
        await show(page, s, theme, density);
        // A button that was just enabled fades in: its colours on the way are nobody's to read.
        await page.evaluate(() => document.getAnimations().forEach((a) => a instanceof CSSTransition && a.finish()));
        const { violations } = await new AxeBuilder({ page })
          .withTags(["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa", "best-practice"])
          .analyze();
        const bad = violations
          .filter((v) => v.impact === "serious" || v.impact === "critical")
          .map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(" ")).join(", ")})`);
        expect(bad).toEqual([]);
      });
    }
  }
}

test("Tab reaches the skip link first, and it moves focus to the content", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  await page.keyboard.press("Tab");
  const skip = page.getByRole("link", { name: "Skip to content" });
  await expect(skip).toBeFocused();
  await expect(skip).toBeInViewport();
  await page.keyboard.press("Enter");
  await expect(page.locator("#content")).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: /^Add a site/ })).toBeFocused();
});

test("every focusable control shows a focus ring", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "sites")!, "light");
  for (let i = 0; i < 40; i++) {
    await page.keyboard.press("Tab");
    const ring = await page.evaluate(() => {
      const el = document.activeElement as HTMLElement;
      // Focus leaves the page for the browser between the last control and the first.
      if (el === document.body) return { name: "the browser", shown: true };
      el.getAnimations().forEach((a) => a.finish());
      const own = getComputedStyle(el);
      // Fields show the green edge and the soft ring; everything else shows a 2px outline.
      const ring = el.matches(".input") && own.boxShadow.includes("3px") && own.boxShadow !== "none";
      return {
        name: el.getAttribute("aria-label") ?? el.textContent?.trim().slice(0, 30),
        shown: ring || (own.outlineStyle !== "none" && parseFloat(own.outlineWidth) >= 2),
      };
    });
    expect(ring, `focus ring on ${ring.name}`).toMatchObject({ shown: true });
  }
});

test("the Sites table works from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "sites")!, "light");
  await page.getByRole("grid", { name: "Sites" }).focus();
  await page.keyboard.press("j");
  await expect(page.getByRole("complementary", { name: "Corner Bakery details" })).toBeVisible();
  await page.keyboard.press("x");
  await expect(page.getByRole("region", { name: "Selection" })).toContainText("1 selected");
  await page.keyboard.press("Escape");
  await page.keyboard.press("/");
  await expect(page.getByRole("searchbox", { name: "Filter sites" })).toBeFocused();
});

test("the Plugins matrix is one Tab stop, arrow keys move and Enter opens a cell", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "plugins")!, "light");
  // The view buttons (Grid, By plugin, By site) sit between the filters and the grid.
  await page.getByRole("button", { name: "By site", exact: true }).focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: /^WooCommerce on MC A/ })).toBeFocused();
  await page.keyboard.press("ArrowRight");
  await expect(page.getByRole("button", { name: /^WooCommerce on mc-c/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("complementary", { name: "WooCommerce on mc-c" })).toBeVisible();
  // The next Tab leaves the grid instead of walking every cell.
  await page.getByRole("button", { name: /^WooCommerce on mc-c/ }).focus();
  await page.keyboard.press("Tab");
  expect(await page.evaluate(() => document.activeElement?.closest("[role=grid]"))).toBeNull();
});

test("Tab stays inside the job sheet, and Esc gives focus back", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "updates")!, "light");
  const open = page.getByRole("button", { name: /^Update all/ });
  await open.click();
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  }
  await page.keyboard.press("Escape");
  await expect(open).toBeFocused();
});

test("what backups leave out is changed from the keyboard, and Esc gives focus back", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "backups")!, "light");
  const open = page.getByRole("button", { name: "Backups of MC A" }).first();
  await open.focus();
  await page.keyboard.press("Enter");
  const to = async (what: Locator) => {
    for (let i = 0; i < 60 && !(await what.evaluate((e) => e === document.activeElement)); i++) await page.keyboard.press("Tab");
    await expect(what).toBeFocused();
  };
  await to(page.getByRole("button", { name: "Give this site its own lists" }));
  await page.keyboard.press("Enter");
  // The first box to add to: the button that was pressed is gone.
  const type = page.getByRole("textbox", { name: "A file type to leave out" });
  await expect(type).toBeFocused();
  await page.keyboard.type("mp4");
  await page.keyboard.press("Enter");
  await expect(page.getByText("Added .mp4.")).toBeVisible();
  await expect(type).toBeFocused();
  const folder = page.getByRole("textbox", { name: "A folder to leave out" });
  await to(folder);
  for (const f of ["one", "two"]) {
    await page.keyboard.type(f);
    await page.keyboard.press("Enter");
    await expect(page.getByText(`Added ${f}.`)).toBeVisible();
  }
  const off = (f: string) => page.getByRole("button", { name: `Take ${f} off the list` });
  await off("two").waitFor();
  await page.keyboard.press("Shift+Tab");
  await expect(off("two")).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(off("one")).toBeFocused();
  await page.keyboard.press("Space");
  await expect(folder).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(open).toBeFocused();
});

test("Tab stays inside the Add a site sheet", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "add-site")!, "light");
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  }
});

// Next swaps the step's content under the focused button; focus must land on the new step, not the page behind.
test("focus stays in the Add a site sheet at step 2", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "add-site-basic")!, "light");
  await expect.poll(() => page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  }
});

test("the palette gives focus back when it closes", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  const search = page.getByRole("button", { name: /^Search or run/ });
  await search.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("combobox", { name: "Search or run a command" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(search).toBeFocused();
});

test("the content editor works from the keyboard and gives focus back", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "content")!, "light");
  await page.getByRole("button", { name: "Pages", exact: true }).click();
  await page.getByRole("button", { name: "Our menu" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Edit page on MC A" })).toBeVisible();
  // Tab from the title reaches the slug, then the first text block, which starts its editor.
  await page.getByRole("textbox", { name: "Title" }).focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("textbox", { name: "Slug" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("textbox", { name: "Heading, H2 (block 1)" })).toBeFocused();
  await page.keyboard.press("Tab");
  const text = page.getByRole("textbox", { name: "Paragraph (block 2)" });
  await expect(text).toBeFocused();
  await expect(text).toHaveAttribute("contenteditable", "true");
  await page.keyboard.press("End");
  await page.keyboard.type(" Closed Mondays.");
  await expect(page.getByText("Unsaved changes")).toBeVisible();
  // Ctrl+S saves from inside the editor.
  await page.keyboard.press("Control+s");
  await expect(page.getByText('Saved “Our menu” on MC A.')).toBeVisible();
  await expect(page.getByText("Unsaved changes")).toHaveCount(0);
  await page.getByRole("button", { name: "Back to pages" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Our menu" })).toBeFocused();
});

test("leaving with unsaved changes asks, from Back and from the rail", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "content-leave")!, "light");
  const ask = page.getByRole("dialog", { name: "Leave without saving?" });
  await page.keyboard.press("Escape");
  await expect(ask).toHaveCount(0);
  await expect(page.getByRole("textbox", { name: "Title" })).toHaveValue("Our winter menu");
  // The rail's Sites to show filter could hide the entry's site: it asks too, and Keep editing keeps both.
  const scope = page.getByRole("combobox", { name: "Sites to show" });
  await choose(scope, { name: "Personal (1)" });
  await expect(ask).toBeVisible();
  await ask.getByRole("button", { name: "Keep editing" }).click();
  await expect(scope).toContainText("All sites");
  await expect(page.getByRole("textbox", { name: "Title" })).toHaveValue("Our winter menu");
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: /^Media/ }).click();
  await expect(ask).toBeVisible();
  await ask.getByRole("button", { name: "Leave without saving" }).click();
  await expect(page.getByRole("heading", { name: "Media", exact: true })).toBeVisible();
});

test("saving and its messages never move the page: title, a body edit and an ACF error", async ({ page }) => {
  const y = async (l: ReturnType<typeof page.locator>) => (await l.boundingBox())!.y;
  await show(page, SCREENS.find((s) => s.name === "content-classic")!, "light");
  const title = page.getByRole("textbox", { name: "Title" });
  const top = await y(title);
  await page.getByRole("textbox", { name: "Body" }).click();
  await page.keyboard.press("Control+End");
  await page.keyboard.type(" New line.");
  await expect(page.getByText("Unsaved changes")).toBeVisible();
  expect(await y(title)).toBe(top);
  await page.getByRole("button", { name: "Update", exact: true }).click();
  await expect(page.getByText('Saved “Winter opening hours” on MC A.')).toBeVisible();
  expect(await y(title)).toBe(top);

  await show(page, SCREENS.find((s) => s.name === "content-acf")!, "light");
  const mail = page.getByRole("textbox", { name: "Email" });
  await mail.fill("baker@");
  const at = await y(mail);
  await page.keyboard.press("Control+s");
  await expect(page.getByText(/Nothing was saved/)).toBeVisible();
  await expect(mail).toHaveAttribute("aria-invalid", "true");
  expect(await y(mail)).toBe(at);
});

test("site HTML with position: fixed stays inside the editor, never over the window", async ({ page }) => {
  // A fixed box put inside an editor fills that editor's padding box, not the viewport.
  const fill = (el: Element) => {
    const d = document.createElement("div");
    d.style.cssText = "position: fixed; inset: 0; z-index: 99999";
    el.append(d);
    const r = d.getBoundingClientRect(), b = el.getBoundingClientRect();
    d.remove();
    return [r.x - b.x - el.clientLeft, r.y - b.y - el.clientTop, r.width - el.clientWidth, r.height - el.clientHeight];
  };
  await show(page, SCREENS.find((s) => s.name === "content-classic")!, "light");
  await expect(page.getByRole("textbox", { name: "Body" })).toHaveAttribute("contenteditable", "true");
  expect(await page.getByRole("textbox", { name: "Body" }).evaluate(fill)).toEqual([0, 0, 0, 0]);
  await show(page, SCREENS.find((s) => s.name === "content-block-text")!, "light");
  expect(await page.locator(".blk-text").first().evaluate(fill)).toEqual([0, 0, 0, 0]);
});

test("posts are selected and changed in bulk from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "content")!, "light");
  await page.getByRole("checkbox", { name: "Select Autumn opening hours" }).focus();
  await page.keyboard.press("Space");
  await page.getByRole("button", { name: "Change to draft (1)" }).focus();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: "Change 1 post to draft on MC A" });
  await expect(sheet.getByText("Change \u201cAutumn opening hours\u201d to draft").first()).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Change to draft (1)" })).toBeFocused();
});

test("export is two buttons from the keyboard; the import picker is the next Tab stop with a focus ring", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "settings")!, "light");
  await page.getByRole("button", { name: "Export as JSON" }).focus();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Export as CSV" })).toBeFocused();
  await page.keyboard.press("Tab");
  const pick = page.getByRole("button", { name: "Import a JSON or CSV file" });
  await expect(pick).toBeFocused();
  expect(await pick.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe("solid");
});

test("a client is added from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "clients")!, "light");
  await page.getByRole("button", { name: "Add a client" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("textbox", { name: "Name" })).toBeFocused();
  await page.keyboard.type("Hill Farm");
  // Their sites: a multi-select, typed into and ticked with Enter, focus stays in the box.
  const theirs = page.getByRole("combobox", { name: "Their sites" });
  await theirs.focus();
  await page.keyboard.type("mc-c");
  await expect(page.getByRole("option", { name: "mc-c" })).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("option", { name: "mc-c" })).toHaveAttribute("aria-selected", "true");
  await expect(theirs).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("dialog", { name: "Add a client" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Remove mc-c" })).toBeVisible();
  await page.getByRole("button", { name: "Add the client" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Added Hill Farm.")).toBeVisible();
});

test("a comment is answered from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "comments")!, "light");
  const reply = page.getByRole("button", { name: "Reply to Mira Patel on MC A" });
  await reply.focus();
  await page.keyboard.press("Enter");
  const box = page.getByRole("textbox", { name: "Your reply to Mira Patel" });
  await expect(box).toBeFocused();
  await page.keyboard.type("Plain milk.");
  // Close without sending, then Approve and reply (the comment waits): the design's order, the primary last.
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Close without sending" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Approve and reply" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("status").getByText("Approved and replied to Mira Patel on MC A.")).toBeVisible();
});

test("a feature is turned on, saved and undone from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "classic-monks")!, "light");
  await page.getByRole("searchbox", { name: "Search settings" }).fill("svg");
  await page.getByRole("switch", { name: "SVG Support" }).focus();
  await page.keyboard.press("Space");
  await page.getByRole("region", { name: "Unsaved changes" }).getByRole("button", { name: "Save" }).focus();
  await page.keyboard.press("Enter");
  const undo = page.getByRole("button", { name: "Undo", exact: true });
  await expect(page.getByText("Turned on SVG Support on MC A.")).toBeVisible();
  await undo.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByText(/^Undone: Turned on SVG Support/)).toBeVisible();
});

test("an AI agent's plan is confirmed from the keyboard and its progress shows", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "ai")!, "light");
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "AI 1 plan to confirm" })).toBeVisible();
  await page.getByRole("button", { name: "Decline Update WooCommerce on 3 sites" }).focus();
  await page.keyboard.press("Tab");
  const confirm = page.getByRole("button", { name: "Confirm and make 3 changes: Update WooCommerce on 3 sites" });
  await expect(confirm).toBeFocused();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: /^Update WooCommerce on 3 sites/ });
  await expect(sheet.getByText(/^Finished\./)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("heading", { name: "Update WooCommerce on 3 sites" })).toHaveCount(0);
  // An expired plan has no Confirm: it only goes away.
  await expect(page.getByRole("button", { name: /^Confirm and make .*Turn off Akismet/ })).toHaveCount(0);
  await page.getByRole("button", { name: "Remove Turn off Akismet on Portfolio" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "No plans waiting" })).toBeVisible();
});

test("the palette opens an agent's plan with focus on it, two Tabs from Confirm", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("Review the AI");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { name: "Update WooCommerce on 3 sites" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Confirm and make 3 changes: Update WooCommerce on 3 sites" })).toBeFocused();
});

test("the palette searches everything, and a result opens its site from the keyboard", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  await page.keyboard.press("Control+k");
  await page.keyboard.type("bakery");
  const row = page.getByRole("group", { name: "Sites" }).getByRole("option", { name: /^Corner Bakery/ });
  await expect(row).toBeVisible();
  for (let i = 0; i < 20 && (await row.getAttribute("aria-selected")) !== "true"; i++) await page.keyboard.press("ArrowDown");
  await expect(row).toHaveAttribute("aria-selected", "true");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: /^Sites/ })).toHaveAttribute("aria-current", "page");
  await expect(page.getByRole("complementary", { name: "Corner Bakery details" })).toBeVisible();
});

test("a product's stock is changed from the keyboard, ending at its result", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "store")!, "light");
  await page.getByRole("button", { name: "Change price or stock of Sourdough loaf" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Change Sourdough loaf" })).toBeVisible();
  await expect(page.getByRole("textbox", { name: "Price", exact: true })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  // Tab selects the field's text, so typing replaces it.
  await page.keyboard.type("30");
  await expect(page.getByText("Change \u201cSourdough loaf\u201d: stock 30")).toBeVisible();
  const run = page.getByRole("button", { name: "Change Sourdough loaf", exact: true });
  for (let i = 0; i < 4 && !(await run.evaluate((b) => b === document.activeElement)); i++) await page.keyboard.press("Tab");
  // The dialog is the review: Enter makes the change and the sheet shows how it went.
  await page.keyboard.press("Enter");
  await expect(page.getByText("Product changed.").first()).toBeVisible();
});

test("a client report is made, changed and saved from the keyboard, and the pages stay where they are", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "reports")!, "light");
  await page.getByRole("button", { name: "Make the report: Corner Bakery" }).focus();
  await page.keyboard.press("Enter");
  const pages = page.getByRole("region", { name: "The report, as it will be saved" });
  await expect(pages.locator("img")).toHaveCount(6);
  await expect(page.getByRole("heading", { level: 1, name: "Corner Bakery" })).toBeFocused();
  // Read on to page 3, then change the paper's parts and words: the pages under the eye stay put.
  await page.getByRole("button", { name: "Next page" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Page 2 of 6")).toBeVisible();
  await page.waitForTimeout(400);
  const top = await pages.evaluate((e) => e.scrollTop);
  expect(top).toBeGreaterThan(100);
  const first = pages.locator("img").first();
  const was = await first.getAttribute("src");
  await page.getByRole("button", { name: "Words", exact: true }).focus();
  await page.keyboard.press("Enter");
  await page.getByRole("textbox", { name: "Your note" }).focus();
  await page.keyboard.type("Hello. ");
  await expect(first).not.toHaveAttribute("src", was!);
  expect(await pages.evaluate((e) => e.scrollTop)).toBe(top);
  // Moving a part keeps the focus on it, all the way up.
  await page.getByRole("button", { name: "Contents", exact: true }).click();
  await page.getByRole("button", { name: "Move Speed up" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Move Speed down" })).toBeFocused();
  await page.getByRole("button", { name: "Save as PDF" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Open the PDF" })).toBeVisible();
  await page.getByRole("button", { name: "Back to all reports" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: "Make again: Corner Bakery" })).toBeFocused();
});

test("AI agent access is turned on from the keyboard", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "ai-access")!, "light");
  const access = page.getByRole("tabpanel").getByRole("switch", { name: "Access for Portfolio" });
  await access.focus();
  await page.keyboard.press("Space");
  await expect(page.getByText("AI agents can change Portfolio now. The site asks you before one replaces or deletes something.")).toBeVisible();
  // The browser steps go once access is on.
  await expect(page.getByText(/Finish in your browser/)).toHaveCount(0);
  await expect(access).toBeChecked();
});

test("a list opened in a dialog sits right under its box, inside the dialog", async ({ page }) => {
  // A transform on the dialog makes it the box fixed lists measure from, which pushed them aside.
  await show(page, SCREENS.find((s) => s.name === "ai-connect")!, "light");
  const box = page.getByRole("combobox", { name: "Your AI app" });
  await box.click();
  const list = page.getByRole("listbox", { name: "Your AI app" });
  await expect(list).toBeVisible();
  const b = (await box.boundingBox())!;
  const l = (await list.boundingBox())!;
  const d = (await page.getByRole("dialog", { name: "Connect an AI app" }).boundingBox())!;
  expect(Math.abs(l.x - b.x)).toBeLessThanOrEqual(1);
  expect(l.y - (b.y + b.height)).toBeGreaterThanOrEqual(0);
  expect(l.y - (b.y + b.height)).toBeLessThanOrEqual(8);
  expect(l.x + l.width).toBeLessThanOrEqual(d.x + d.width);
});

test("Tab stays inside the Add a user sheet, and Esc gives focus back", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "users")!, "light");
  const add = page.getByRole("button", { name: "Add a user" });
  await add.focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("dialog", { name: "Add a user" })).toBeVisible();
  for (let i = 0; i < 12; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  }
  await page.keyboard.press("Escape");
  await expect(add).toBeFocused();
});

test.describe("200% zoom", () => {
  test.use({ viewport: { width: 720, height: 450 }, deviceScaleFactor: 2 });
  for (const name of ["overview", "sites", "settings", "add-site", "updates", "plugins", "updates-plan", "install", "content", "content-editor", "content-classic", "content-acf", "media", "users", "users-add", "comments", "classic-monks", "classic-monks-settings", "classic-monks-search", "classic-monks-activity", "classic-monks-approvals", "ai", "ai-access", "ai-activity", "ai-connect", "security", "updates-progress", "monitoring", "content-history", "content-bulk", "publish-many", "clients", "client-edit", "cost-add", "settings-exported", "install-zip", "install-bundle-edit", "palette-search", "store", "store-change", "classic-monks-reports", "reports", "reports-past", "reports-no-clients", "reports-preview", "reports-words", "reports-branding", "reports-partly", "settings-search-console", "rules-plugins",
    // Every page with 0 to 300 sites, long names, Basic mode and signed out.
    ...SCREENS.map((s) => s.name).filter((n) => /^(fleet\d+|long|first|basic|signed-out)-/.test(n))]) {
    test(`${name} loses nothing sideways`, async ({ page }) => {
      await show(page, SCREENS.find((s) => s.name === name)!, "light");
      const wide = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(wide).toBeLessThanOrEqual(720);
    });
  }
});

test.describe("200% zoom tables", () => {
  for (const [w, h] of [[640, 400], [720, 450]]) {
    test.describe(`${w * 2}x${h * 2}`, () => {
      test.use({ viewport: { width: w, height: h }, deviceScaleFactor: 2 });
      for (const name of ["sites", "users", "monitoring", "store"]) {
        test(`${name} keeps its name column and reaches its last column`, async ({ page }) => {
          await show(page, SCREENS.find((s) => s.name === name)!, "light");
          const table = page.locator("table.t").first();
          // The name column (c-fill) keeps room for a name, and the last column scrolls into view inside the page.
          const fill = await table.evaluate((t) => {
            const i = [...t.querySelectorAll("col")].findIndex((c) => c.classList.contains("c-fill"));
            return (t.querySelectorAll("thead th")[i] as HTMLElement).getBoundingClientRect().width;
          });
          expect(fill).toBeGreaterThanOrEqual(120);
          const last = table.locator("thead th").last();
          await last.scrollIntoViewIfNeeded();
          await expect(last).toBeInViewport({ ratio: 0.9 });
        });
      }
    });
  }
});

test.describe("between a small window and a wide one", () => {
  for (const width of [960, 1101, 1280]) {
    test(`at ${width} every table keeps room for a name and stays in its card`, async ({ page }) => {
      await page.setViewportSize({ width, height: 700 });
      for (const name of ["sites", "updates", "users", "monitoring", "store", "backups", "clients", "reports"]) {
        await show(page, SCREENS.find((s) => s.name === name)!, "light");
        const [fill, over] = await page.locator("table.t").first().evaluate((t) => {
          const i = [...t.querySelectorAll("col")].findIndex((c) => c.classList.contains("c-fill"));
          const card = t.closest(".card, .page")!;
          return [t.querySelectorAll("thead th")[i].getBoundingClientRect().width, t.getBoundingClientRect().right - card.getBoundingClientRect().right];
        });
        expect.soft(fill, name).toBeGreaterThanOrEqual(130);
        expect.soft(over, name).toBeLessThanOrEqual(1);
      }
    });
  }

  // The longest names, addresses, errors and amounts: words may be shortened, and never run out of their card, cell or button.
  for (const width of [960, 1440]) for (const s of SCREENS.filter((s) => s.name.startsWith("long-") || ["reports-reading", "ai-activity", "first-reports", "rep-review", "reports-past"].includes(s.name))) {
    test(`${s.name} keeps its words in their boxes at ${width}`, async ({ page }) => {
      await page.setViewportSize({ width, height: 700 });
      await show(page, s, "light");
      const out = await page.locator("#content").evaluate((root) => {
        const bad: string[] = [];
        for (const e of root.querySelectorAll<HTMLElement>("*")) {
          const words = [...e.childNodes].filter((n) => n.nodeType === 3 && n.textContent!.trim());
          if (!words.length || e.closest("svg, .sr-only, iframe") || !e.checkVisibility()) continue;
          const box = e.closest("button, td, th, .stat, .callout, .card, .rp-read li, .rp-scroll");
          // A shortened line hides its own end.
          let cut = getComputedStyle(e).overflowX !== "visible";
          for (let a: Element | null = e; a && a !== box; a = a.parentElement) cut ||= getComputedStyle(a).overflowX !== "visible";
          if (!box || cut) continue;
          const r = document.createRange();
          r.setStart(words[0], 0);
          r.setEndAfter(words[words.length - 1]);
          if (e.querySelector(".sr-only")) r.selectNodeContents(words[0]);
          const [w, b] = [r.getBoundingClientRect(), box.getBoundingClientRect()];
          if (w.right > b.right + 1 || w.left < b.left - 1) bad.push(`${box.tagName}.${box.className}: ${e.textContent!.trim().slice(0, 60)}`);
        }
        for (const p of root.querySelectorAll(".insp")) if (p.scrollWidth > p.clientWidth) bad.push("the side panel scrolls sideways");
        for (const b of root.querySelectorAll("td .btn")) if (b.getBoundingClientRect().left < b.closest("td")!.getBoundingClientRect().left - 1) bad.push(`button over the next cell: ${b.textContent}`);
        return bad;
      });
      expect(out).toEqual([]);
    });
  }
});

test("the Sites table fits beside the site panel without scrolling sideways", async ({ page }) => {
  for (const [width, density] of [[1440, "comfortable"], [1301, "comfortable"], [1200, "comfortable"], [1200, "compact"]] as const) {
    await page.setViewportSize({ width, height: 900 });
    await show(page, SCREENS.find((s) => s.name === "sites-selected")!, "light", density);
    const [scroll, client] = await page.locator(".page-main").evaluate((e) => [e.scrollWidth, e.clientWidth]);
    expect(scroll, `${width}px, ${density}`).toBeLessThanOrEqual(client);
  }
});

test("a finished job lists every change under the progress bar", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "updates-progress")!, "light");
  for (const row of await page.getByRole("dialog").getByRole("listitem").all()) await expect(row).toBeInViewport();
});

test("a vulnerable plugin is fixed from the keyboard, through the plan", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "security")!, "light");
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Security 2 security problems" })).toBeVisible();
  await page.getByRole("button", { name: "Read more about WooCommerce < 10.3.0 - Authenticated (Shop Manager+) Stored Cross-Site Scripting via product reviews" }).focus();
  // The update comes first in the card, Read more after it.
  await page.keyboard.press("Shift+Tab");
  await expect(page.getByRole("button", { name: "Update to 10.3.0 on MC A" })).toBeFocused();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: /^Update WooCommerce on MC A/ });
  await expect(sheet.getByRole("checkbox", { name: "Update WooCommerce on MC A" })).toBeChecked();
  await page.keyboard.press("Escape");
  await expect(sheet).toBeHidden();
});

test("PageSpeed runs from the keyboard and the result shows in its row", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "monitoring")!, "light");
  await expect(page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: "Monitoring 1 down" })).toBeVisible();
  await expect(page.getByText(/^1 site is down: Corner Bakery\./)).toBeVisible();
  const run = page.getByRole("button", { name: "Test speed again on Portfolio" });
  await run.focus();
  await page.keyboard.press("Enter");
  const row = page.getByRole("row").filter({ hasText: "Portfolio" });
  await expect(row.getByText(/^81 · /)).toBeVisible();
  await expect(run).toBeFocused();
});

test("a rolled back update shows why, and only the failed change is offered again", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "updates-progress")!, "light");
  const sheet = page.getByRole("dialog");
  await expect(sheet.getByText("Rolled back", { exact: true })).toBeVisible();
  await expect(sheet.getByText("Rolled back to 5.3. The home page answered 500 after the update. Automatic updates for it were turned off.")).toBeVisible();
  await sheet.getByText("Show the details").click();
  await expect(sheet.getByText(/Call to undefined function akismet_boot/)).toBeVisible();
  await expect(sheet.getByRole("button", { name: "Try the failed change again" })).toBeVisible();
});

test("a long reason in the activity log wraps, so Result stays in view", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "ai-activity")!, "light");
  const sideways = await page.evaluate(() => {
    let el = document.querySelector('ul[aria-label="Activity"]')!.parentElement;
    while (el && el.scrollWidth <= el.clientWidth) el = el.parentElement;
    return el?.tagName ?? null;
  });
  expect(sideways).toBeNull();
});

test("text grows with the browser's text size", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  await page.locator(".stat .label").first().waitFor();
  const at = (px: number) =>
    page.evaluate((px) => {
      document.documentElement.style.fontSize = `${px}px`;
      return parseFloat(getComputedStyle(document.querySelector(".stat .label")!).fontSize);
    }, px);
  expect(await at(16)).toBe(12);
  expect(await at(24)).toBe(18);
});

test("results never move the rows: ticking sites, a check, a feature and its Undo", async ({ page }) => {
  const y = async (l: ReturnType<typeof page.locator>) => (await l.boundingBox())!.y;
  await show(page, SCREENS.find((s) => s.name === "sites")!, "light");
  const portfolio = page.getByRole("checkbox", { name: "Select Portfolio" });
  const before = await y(portfolio);
  await page.getByRole("checkbox", { name: "Select MC A" }).click();
  await expect(page.getByRole("region", { name: "Selection" })).toContainText("1 selected");
  expect(await y(portfolio)).toBe(before);
  await portfolio.click();
  await expect(page.getByRole("region", { name: "Selection" })).toContainText("2 selected");
  await page.getByRole("region", { name: "Selection" }).getByRole("button", { name: /^Check \d+ sites?/ }).click();
  expect(await y(portfolio)).toBe(before);

  await show(page, SCREENS.find((s) => s.name === "classic-monks")!, "light");
  await page.getByRole("tab", { name: /^Performance/ }).click();
  await page.getByRole("navigation", { name: "Performance sections" }).getByRole("button", { name: /^Media Enhancements/ }).click();
  const first = page.getByRole("switch").first();
  const top = await y(first);
  await page.getByRole("switch", { name: "SVG Support" }).click();
  // The Save bar comes in below the cards, so nothing above it moves.
  expect(await y(first)).toBe(top);
  await page.getByRole("region", { name: "Unsaved changes" }).getByRole("button", { name: "Save" }).click();
  await expect(page.getByText("Turned on SVG Support on MC A.")).toBeVisible();
  expect(await y(first)).toBe(top);
  await page.getByRole("button", { name: "Undo", exact: true }).click();
  await expect(page.getByText(/^Undone: Turned on SVG Support/)).toBeVisible();
  expect(await y(first)).toBe(top);
});

test("approving from the keyboard moves focus to the next comment, and a new screen clears the messages", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "comments")!, "light");
  await page.getByRole("button", { name: "Approve Mira Patel's comment on MC A" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByText("Approved: Mira Patel's comment on MC A.")).toBeVisible();
  await expect(page.getByRole("button", { name: /^Approve Guest's comment/ })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("button", { name: /^Approve Tom's comment/ })).toBeFocused();
  await page.getByRole("navigation", { name: "Main" }).getByRole("button", { name: /^Sites/ }).click();
  await expect(page.getByText(/^Approved: /)).toHaveCount(0);
});

test("custom field boxes are as tall as the other fields, and Remove lines up with its box", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "content-editor")!, "light");
  const sheet = page.getByRole("region", { name: "Custom fields" });
  const fields = sheet.getByRole("group", { name: "Custom fields" });
  const title = (await fields.getByRole("textbox", { name: "New field value" }).boundingBox())!;
  for (const name of ["New field name", "New field value", "opening_hours"]) {
    const box = (await fields.getByRole("textbox", { name }).boundingBox())!;
    expect(box.height, name).toBe(title.height);
  }
  const value = (await fields.getByRole("textbox", { name: "opening_hours" }).boundingBox())!;
  const remove = (await fields.getByRole("button", { name: "Remove the field opening_hours" }).boundingBox())!;
  expect(remove.y).toBe(value.y);
  expect(remove.height).toBe(value.height);
  const add = (await fields.getByRole("button", { name: "Add the field" }).boundingBox())!;
  expect(add.height).toBe(title.height);
});

test("plugins and themes show their WordPress.org pictures in tiles the size of the monograms", async ({ page }) => {
  const tile = (name: RegExp) => page.getByRole("rowheader", { name }).locator(".ptile");
  const size = async (l: ReturnType<typeof tile>) => {
    const b = (await l.boundingBox())!;
    return [b.width, b.height];
  };
  await show(page, SCREENS.find((s) => s.name === "plugins")!, "light");
  const row = page.getByRole("rowheader", { name: /^WooCommerce/ });
  const top = (await row.boundingBox())!;
  await expect(tile(/^WooCommerce/).locator("img")).toBeVisible();
  await expect(tile(/^Classic Monks/)).toHaveText("C");
  expect(await size(tile(/^WooCommerce/))).toEqual(await size(tile(/^Classic Monks/)));
  expect((await row.boundingBox())!).toEqual(top);
  await show(page, SCREENS.find((s) => s.name === "themes")!, "light");
  await expect(tile(/^Twenty Twenty-Five/).locator("img")).toBeVisible();
  await expect(tile(/^Bricks/)).toHaveText("B");
  expect(await size(tile(/^Twenty Twenty-Five/))).toEqual(await size(tile(/^Bricks/)));
});

test("the top bar is one row from 901px up, and the alert count never moves it", async ({ page }) => {
  await show(page, SCREENS[0], "light");
  const bell = page.getByRole("button", { name: /^Alerts/ });
  for (const width of [901, 960, 1024, 1100, 1101, 1200, 1279, 1280, 1440]) {
    await page.setViewportSize({ width, height: 800 });
    expect((await page.locator(".top").boundingBox())!.height, `${width}px`).toBeLessThan(70);
  }
  const at = await bell.boundingBox();
  await expect(bell).toHaveAccessibleName("Alerts, 3 new");
  await bell.click();
  await page.keyboard.press("Escape");
  await expect(bell).toHaveAccessibleName("Alerts");
  await expect(bell).toBeFocused();
  expect(await bell.boundingBox()).toEqual(at);
});

test("hiding an alert keeps the rows above it still and moves focus to the next one", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "alerts")!, "light");
  const more = page.getByRole("button", { name: /^More for/ });
  const first = page.getByRole("list", { name: "Open alerts" }).getByRole("listitem").first();
  // Only down the page: the sheet may still be sliding in from the side.
  const y = async () => (await first.boundingBox())!.y;
  const at = await y();
  await more.nth(1).focus();
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(more).toHaveCount(5);
  await expect(more.nth(1)).toBeFocused();
  expect(await y()).toBe(at);
  for (let i = 0; i < 16; i++) {
    await page.keyboard.press("Tab");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".sheet"))).toBe(true);
  }
});

test.describe("first steps", () => {
  const FIRST = SCREENS.filter((s) => s.name === "news" || (s.name.startsWith("ob-") && !s.name.startsWith("ob-demo-")));
  // 1280 by 800 at 200%, the smallest window the app opens on.
  test.describe("at 200% zoom", () => {
    test.use({ viewport: { width: 640, height: 400 }, deviceScaleFactor: 2 });
    test("nothing is lost sideways, and every step's buttons can be reached", async ({ page }) => {
      test.setTimeout(180_000);
      for (const s of FIRST) {
        await show(page, s, "light");
        expect(await page.evaluate(() => document.documentElement.scrollWidth), s.name).toBeLessThanOrEqual(640);
        // The theme switch stays beside the logo, and a button never touches the words above it.
        const [bar, lead] = await page.evaluate(() => {
          const box = (q: string) => document.querySelector(q)?.getBoundingClientRect();
          const [steps, themes, words, act] = [".ob-top .jobsteps", ".ob-top > :last-child", ".fd-lead .ob-lead", ".fd-lead .btn"].map(box);
          return [steps && themes ? steps.top - themes.bottom : 0, words && act ? act.top - words.bottom : 8];
        });
        expect.soft(bar, s.name).toBeGreaterThanOrEqual(0);
        expect.soft(lead, s.name).toBeGreaterThanOrEqual(8);
        const buttons = page.locator(".ob-main button:visible, .ob-foot button:visible, .wel button:visible");
        for (const b of await buttons.all()) {
          await b.scrollIntoViewIfNeeded();
          await expect(b, `${s.name}: ${await b.textContent()}`).toBeInViewport({ ratio: 0.9 });
        }
      }
    });
  });

  test("the whole way works from the keyboard, and every stop shows its ring", async ({ page }) => {
    await show(page, SCREENS.find((s) => s.name === "ob-welcome")!, "light");
    const tabTo = async (name: string | RegExp) => {
      const is = (t: string) => (typeof name === "string" ? t === name : name.test(t));
      for (let i = 0; i < 30; i++) {
        await page.keyboard.press("Tab");
        const at = await page.evaluate(() => {
          const el = document.activeElement as HTMLElement;
          el.getAnimations().forEach((a) => a.finish());
          const own = getComputedStyle(el);
          const label = el.getAttribute("aria-label") ?? (el as HTMLInputElement).labels?.[0]?.textContent ?? el.textContent ?? "";
          return { label: label.trim(), ring: el === document.body || (el.matches(".input") && own.boxShadow.includes("3px")) || (own.outlineStyle !== "none" && parseFloat(own.outlineWidth) >= 2), hidden: !!el.closest("[inert]") };
        });
        expect(at.ring, `focus ring on ${at.label}`).toBe(true);
        expect(at.hidden, at.label).toBe(false);
        if (is(at.label)) return;
      }
      throw new Error(`Tab never reached ${name}`);
    };
    const go = async (name: string | RegExp, next: string | RegExp) => {
      await tabTo(name);
      await page.keyboard.press("Enter");
      await expect(page.getByRole("heading", { name: next, level: 1 })).toBeFocused();
    };
    await go("Add your first site", "Add your site");
    await tabTo("Site address");
    await page.keyboard.type("cornerbakery.example");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { name: "Connect through the plugin" })).toBeFocused();
    await go("Open the sign-in page", "Corner Bakery is read");
    await go("See what we found", /known vulnerability/);
    await go("Continue", "Keep watch while you work");
    await go("Continue", "Put your name on client reports");
    await tabTo("Save and finish");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("region", { name: /Set up the rest/ })).toBeVisible();
  });

  test("a screen reader reads each step from its place in the steps to its way on", async ({ page }) => {
    await show(page, SCREENS.find((s) => s.name === "ob-welcome")!, "light");
    const names = async () => (await page.locator("body").ariaSnapshot()).split("\n").map((l) => l.trim().replace(/^- /, ""));
    const inOrder = (all: string[], want: RegExp[]) => {
      let i = -1;
      for (const w of want) {
        const at = all.findIndex((l, n) => n > i && w.test(l));
        expect(at, `${w} after line ${i} of\n${all.join("\n")}`).toBeGreaterThan(i);
        i = at;
      }
    };
    // The picture of the app is not read out: no second Overview, no demo site.
    const welcome = await names();
    inOrder(welcome, [/^main/, /heading "Every WordPress site you run, in one app"/, /button "Add your first site"/, /button "Look around with demo sites"/, /group "Theme"/, /No account needed/]);
    expect(welcome.join("\n")).not.toMatch(/Overview|Harbour Dental/);
    await show(page, SCREENS.find((s) => s.name === "ob-plugin")!, "light");
    inOrder(await names(), [/list "Setup steps"/, /listitem.*Your site/, /^main/, /heading "Add your site"/, /textbox "Site address"/, /region "What the app found"/, /Home page/, /region "Connect through the plugin"/, /button "Open the sign-in page"/, /^contentinfo/, /button "Back"/, /button "Skip for now"/]);
    await show(page, SCREENS.find((s) => s.name === "ob-found")!, "light");
    inOrder(await names(), [/heading "Table Booker 2.3.1 has a known vulnerability"/, /button "Open Security"/, /updates waiting/, /The certificate is good/, /button "Import them from a file"/, /button "Skip the rest"/, /button "Continue"/]);
  });

  test("offline is noticed coming back, without a press", async ({ page, context }) => {
    await context.addInitScript(() => localStorage.clear());
    await page.goto("/?fixture=ob-offline");
    await page.getByRole("button", { name: "Add your first site" }).click();
    await context.setOffline(true);
    await page.getByLabel("Site address").fill("cornerbakery.example");
    await page.keyboard.press("Enter");
    await page.getByRole("heading", { name: "This computer is offline" }).waitFor();
    await context.setOffline(false);
    await expect(page.getByRole("heading", { name: "Connect through the plugin" })).toBeVisible({ timeout: 10_000 });
  });
});

test("backups by keyboard: open a site, delete a backup, and focus stays in its list", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "backups")!, "light");
  await page.getByRole("button", { name: "Open the backups of MC A" }).focus();
  await page.keyboard.press("Enter");
  const sheet = page.getByRole("dialog", { name: "MC A" });
  await sheet.getByRole("button", { name: /^Delete the backup/ }).first().focus();
  await page.keyboard.press("Enter");
  // The safe answer has focus, so a second Enter deletes nothing.
  await expect(sheet.getByRole("button", { name: "Keep it" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(sheet.getByRole("listitem").filter({ has: page.getByRole("button", { name: /^Check the backup/ }) })).toHaveCount(2);
  await expect(sheet.getByRole("button", { name: /^(Restore the backup|What’s in it)/ }).first()).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(page.getByRole("button", { name: "Open the backups of MC A" })).toBeFocused();
});

test("a restore by keyboard: Enter in the name never starts it, its button does, and each step keeps the focus", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "restore-what")!, "light");
  const dialog = page.getByRole("dialog", { name: "Restore Corner Bakery" });
  await dialog.getByRole("button", { name: "Next" }).focus();
  await page.keyboard.press("Enter");
  const name = dialog.getByRole("textbox", { name: "Type Corner Bakery to go on" });
  await expect(name).toBeFocused();
  await page.keyboard.type("Corner");
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("button", { name: "Restore Corner Bakery" })).toBeDisabled();
  await page.keyboard.type(" Bakery");
  // What restores is only its own button.
  await page.keyboard.press("Enter");
  await expect(name).toBeFocused();
  await dialog.getByRole("button", { name: "Restore Corner Bakery" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("list", { name: "Steps" })).toBeVisible();
  await expect(dialog.getByRole("button", { name: "Stop" })).toBeFocused();
});

test("a restore by hand by keyboard: the file, the login, and nothing is restored before a person saw where it goes", async ({ page }) => {
  await show(page, SCREENS.find((s) => s.name === "restore-hand-new")!, "light");
  const dialog = page.getByRole("dialog", { name: "Restore Corner Bakery" });
  await expect(dialog.getByRole("button", { name: "I uploaded it" })).toBeDisabled();
  await dialog.getByRole("button", { name: "Save the file" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("button", { name: "Save the file again" })).toBeFocused();
  await dialog.getByRole("button", { name: "I uploaded it" }).focus();
  await page.keyboard.press("Enter");
  await expect(dialog.getByRole("heading", { name: "The database it goes into" })).toBeVisible();
  // The focus stays in the dialog, and not on the button that restores.
  expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
  await expect(dialog.getByRole("button", { name: "Restore Corner Bakery" })).not.toBeFocused();

  await show(page, SCREENS.find((s) => s.name === "restore-found-none")!, "light");
  await expect(dialog.getByRole("alert")).toContainText("There is no database bakery_wp1");
  await expect(dialog.getByRole("button", { name: "Restore Corner Bakery" })).toBeDisabled();
  await dialog.getByLabel("Password").focus();
  await page.keyboard.type("not a real one");
  await page.keyboard.press("Enter");
  await expect(dialog.getByText("You typed its login in.")).toBeVisible();
  expect(await dialog.evaluate((d) => d.contains(document.activeElement))).toBe(true);
});

// Every dialog, sheet and question the screens above open, from the keyboard alone.
test.describe("dialogs from the keyboard", () => {
  // The page of a fixture opens no dialog of its own.
  for (const s of SCREENS.filter((s) => !/^(fleet12|fleet300|first|signed-out|basic|long)-/.test(s.name))) {
    test(`${s.name}: focus goes in, stays in, is seen, and comes back out`, async ({ page }) => {
      await show(page, s, "light");
      const open = page.locator('[aria-modal="true"]');
      const n = await open.count();
      test.skip(n === 0, "no dialog on this screen");
      const at = () =>
        page.evaluate(() => {
          const e = document.activeElement as HTMLElement;
          const top = [...document.querySelectorAll('[aria-modal="true"]')].pop()!;
          const ring = (x: Element | null) => {
            const c = x && getComputedStyle(x);
            return !!c && ((c.outlineStyle !== "none" && parseFloat(c.outlineWidth) > 0) || c.boxShadow !== "none");
          };
          // A drawn control may put its ring on the box around the real one. The palette's field is its only stop.
          return { name: `${e.tagName} ${e.getAttribute("aria-label") ?? e.textContent?.slice(0, 40)}`, inside: top.contains(e), seen: ring(e) || ring(e.parentElement) || ring(e.nextElementSibling?.querySelector("i") ?? null) || e.getAttribute("aria-controls") === "pal-list" };
        });
      expect((await at()).inside, "focus starts inside").toBe(true);
      const stops = new Set<string>();
      for (const key of ["Tab", "Shift+Tab"])
        for (let i = 0; i < 12; i++) {
          await page.keyboard.press(key);
          const a = await at();
          expect(a.inside, `${key} leaves for ${a.name}`).toBe(true);
          expect(a.seen, `no focus ring on ${a.name}`).toBe(true);
          stops.add(a.name);
        }
      expect(stops.size).toBeGreaterThan(0);
      // What Enter does in a field is never the dangerous one.
      expect(await open.last().locator("form").evaluateAll((forms) => forms.filter((f) => f.querySelector('button.danger:not([type="button"])')).length)).toBe(0);
      // Escape leaves the dialog on top, and only that one. A filled search box is emptied first, and typed words are asked about.
      const top = await open.last().elementHandle();
      const gone = () => top!.evaluate((e) => !e.isConnected || !e.checkVisibility());
      for (let i = 0; i < 2 && !(await gone()); i++) {
        await page.keyboard.press("Escape");
        const ask = page.getByRole("dialog", { name: "Close without saving?" });
        if (await ask.count()) await ask.getByRole("button", { name: "Close without saving" }).click();
      }
      expect(await gone(), "Escape closes it").toBe(true);
      expect(await open.count(), "only the top one closes").toBeGreaterThanOrEqual(n - 1);
      expect(await page.evaluate(() => document.activeElement !== document.body), "focus has a place after").toBe(true);
    });
  }

  // Where typing takes a while, Escape asks before it is thrown away, and the text is still there after.
  for (const [name, field] of [["client-edit", "Notes"], ["cost-add", "Name"], ["channels-email", "From"], ["users-add", "Username"], ["rep-schedule", "Subject"], ["publish-many", "Title"], ["rep-look", "Subject"], ["settings-search-console", "Client ID"]]) {
    test(`${name}: Escape asks before typed words are lost`, async ({ page }) => {
      await show(page, SCREENS.find((s) => s.name === name)!, "light");
      const box = page.getByRole("dialog").getByLabel(field).first();
      await box.pressSequentially("words");
      const was = await box.inputValue();
      await page.keyboard.press("Escape");
      const ask = page.getByRole("dialog", { name: "Close without saving?" });
      await expect(ask.getByRole("button", { name: "Keep editing" })).toBeFocused();
      await page.keyboard.press("Escape");
      await expect(ask).toHaveCount(0);
      await expect(box).toBeFocused();
      expect(await box.inputValue()).toBe(was);
      await page.keyboard.press("Escape");
      await ask.getByRole("button", { name: "Close without saving" }).press("Enter");
      await expect(page.getByRole("dialog")).toHaveCount(0);
    });
  }

  test("Enter in a text box of a dialog is its main button, and never a dangerous one", async ({ page }) => {
    await show(page, SCREENS.find((s) => s.name === "client-edit")!, "light");
    await page.getByRole("dialog").getByLabel("Name").press("Enter");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    // The name is right, so only the dangerous button is left to press.
    await show(page, SCREENS.find((s) => s.name === "restore-name")!, "light");
    const box = page.getByRole("dialog").getByRole("textbox").last();
    await box.fill("Corner Bakery");
    await expect(page.getByRole("dialog").locator(".btn.danger")).toBeEnabled();
    await box.press("Enter");
    await expect(page.getByRole("dialog").locator(".btn.danger")).toBeVisible();
  });
});
