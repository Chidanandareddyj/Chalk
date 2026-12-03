import { chromium } from "playwright-core";
import { pathToFileURL } from "node:url";
import path from "node:path";

const chrome =
  process.env.CHROME_PATH ||
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";

const browser = await chromium.launch({ executablePath: chrome, headless: true });
const page = await browser.newPage({ viewport: { width: 1200, height: 630 }, deviceScaleFactor: 1 });
await page.goto(pathToFileURL(path.resolve("scripts/og.html")).href);
await page.evaluate(() => document.fonts.ready);
await page.waitForTimeout(250);
await page.screenshot({ path: "public/media/og.png" });
await browser.close();
console.log("Wrote public/media/og.png");
