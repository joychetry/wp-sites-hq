// SPDX-License-Identifier: GPL-3.0-or-later
// Screenshots of every screen into ui/screenshots/<SHOTS> (not committed): SHOTS=before npx playwright test shots
import { test } from "@playwright/test";
import { SCREENS, show } from "./screens";

const dir = process.env.SHOTS ?? "";
test.skip(!dir, "set SHOTS=<folder under ui/screenshots> to take screenshots");

for (const s of SCREENS.filter((x) => !/^(ob|rules|channels|restore|shots|site-tools)(-|$)/.test(x.name))) {
  for (const theme of ["dark", "light"]) {
    for (const density of ["comfortable", "compact"]) {
      if (density === "compact" && (dir.endsWith("before") || !s.name.startsWith("sites"))) continue;
      const file = `${s.name}-${theme}${density === "compact" ? "-compact" : ""}.png`;
      test(file, async ({ page }) => {
        await show(page, s, theme, density);
        await page.screenshot({ path: `screenshots/${dir}/${file}`, animations: "disabled" });
      });
    }
  }
}

// 200% zoom on a 1440 x 900 window is a 720 x 450 viewport at twice the pixels.
test.describe("200% zoom", () => {
  test.use({ viewport: { width: 720, height: 450 }, deviceScaleFactor: 2 });
  for (const name of ["overview", "alerts", "sites", "updates", "plugins", "content", "content-editor", "reports-preview"]) {
    for (const theme of ["dark", "light"]) {
      test(`${name}-${theme}-zoom200.png`, async ({ page }) => {
        test.skip(dir.endsWith("before"));
        await show(page, SCREENS.find((s) => s.name === name)!, theme);
        await page.screenshot({ path: `screenshots/${dir}/${name}-${theme}-zoom200.png`, fullPage: true, animations: "disabled" });
      });
    }
  }
});

// A 960px window: the narrowest before the one-column layout. The rail and inspector narrow.
test.describe("960px wide", () => {
  test.use({ viewport: { width: 960, height: 720 } });
  for (const name of ["overview", "alerts", "sites", "updates", "plugins", "content-editor", "clients", "ai", "reports", "reports-preview"]) {
    for (const theme of ["dark", "light"]) {
      test(`${name}-${theme}-960.png`, async ({ page }) => {
        test.skip(dir.endsWith("before"));
        await show(page, SCREENS.find((s) => s.name === name)!, theme);
        await page.screenshot({ path: `screenshots/${dir}/${name}-${theme}-960.png`, animations: "disabled" });
      });
    }
  }
});

// The first steps and update rules, at the sizes the prototype was drawn at (design/v1/shots/onboarding).
for (const [width, height] of [[960, 700], [1280, 800], [1440, 900]]) {
  test.describe(`at ${width}px wide`, () => {
    test.use({ viewport: { width, height } });
    for (const s of SCREENS.filter((x) => /^(ob|rules|channels|restore|lost-page|backups-(?:first|leave-out|left|hint|settings-leave-out)|backups-site-saving|backups-running|rep|shots|site-tools)(-|$)/.test(x.name) || x.name === "news")) {
      for (const theme of ["light", "dark"]) {
        const file = `${s.name.replace(/^ob-/, "")}-${width}-${theme}.png`;
        test(file, async ({ page }) => {
          test.skip(dir.endsWith("before"));
          await show(page, s, theme);
          await page.screenshot({ path: `screenshots/${dir}/${file}`, animations: "disabled" });
        });
      }
    }
  });
}
