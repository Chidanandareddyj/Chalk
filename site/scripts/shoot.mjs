import { chromium } from "playwright-core";
import { mkdir } from "node:fs/promises";
import path from "node:path";

const chrome =
  process.env.CHROME_PATH ||
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const base = process.env.SHOOT_URL || "http://localhost:4173/";
const outDir = path.resolve("screenshots");

const viewports = [
  { name: "1440", width: 1440, height: 900 },
  { name: "390", width: 390, height: 844 },
];

const sections = [
  { name: "topbar", selector: "header.topbar" },
  { name: "hero", selector: "#top" },
  { name: "demo", selector: "#try" },
  { name: "works", selector: "#files" },
  { name: "private", selector: "#privacy" },
  { name: "screenshots", selector: "#screenshots" },
  { name: "faq", selector: "#faq" },
  { name: "footer", selector: "footer.site-footer" },
];

await mkdir(outDir, { recursive: true });
const browser = await chromium.launch({ executablePath: chrome, headless: true });

for (const viewport of viewports) {
  const page = await browser.newPage({
    viewport: { width: viewport.width, height: viewport.height },
    deviceScaleFactor: 1,
  });
  await page.goto(base, { waitUntil: "domcontentloaded" });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(1400);

  // Walk the page so lazy images decode.
  await page.evaluate(async () => {
    const step = Math.round(window.innerHeight * 0.75);
    for (let y = 0; y < document.body.scrollHeight; y += step) {
      window.scrollTo(0, y);
      await new Promise((resolve) => setTimeout(resolve, 120));
    }
    window.scrollTo(0, 0);
  });

  for (const section of sections) {
    if (section.name === "hero") {
      await page.addStyleTag({
        content: ".topbar { position: relative !important; top: auto !important; } .skip-link { display: none !important; }",
      });
    }
    const locator = page.locator(section.selector).first();
    if ((await locator.count()) === 0) {
      console.warn(`missing ${section.selector}`);
      continue;
    }
    await locator.scrollIntoViewIfNeeded();
    await page.waitForTimeout(260);
    await locator.screenshot({
      path: path.join(outDir, `${section.name}-${viewport.name}.png`),
    });
  }

  // Demo states, driven through the keyboard path.
  const file = page.locator("[data-demo-file]").first();
  if ((await file.count()) > 0) {
    await page.locator("#try").scrollIntoViewIfNeeded();
    await page.waitForTimeout(250);
    await file.focus();
    await page.keyboard.press("Enter");
    await page.waitForTimeout(450);
    await page.locator("#try").screenshot({
      path: path.join(outDir, `demo-wheel-${viewport.name}.png`),
    });
    await page.keyboard.press("Enter");
    await page.waitForTimeout(700);
    await page.locator("#try").screenshot({
      path: path.join(outDir, `demo-working-${viewport.name}.png`),
    });
    await page.waitForTimeout(2100);
    await page.locator("#try").screenshot({
      path: path.join(outDir, `demo-done-${viewport.name}.png`),
    });
  } else {
    console.warn("no [data-demo-file] hook");
  }

  await page.close();
}

await browser.close();
console.log(`Screenshots written to ${outDir}`);
