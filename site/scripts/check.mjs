import { chromium } from "playwright-core";

const chrome =
  process.env.CHROME_PATH || "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe";
const base = process.env.SHOOT_URL || "http://localhost:4173/";
const widths = [360, 390, 768, 1024, 1280, 1440, 1920];
let failures = 0;

const browser = await chromium.launch({ executablePath: chrome, headless: true });

for (const width of widths) {
  const page = await browser.newPage({ viewport: { width, height: 900 } });
  await page.goto(base, { waitUntil: "domcontentloaded" });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(1200);

  const report = await page.evaluate(() => {
    const doc = document.documentElement;
    const overflow = doc.scrollWidth - doc.clientWidth;
    const offenders = [];
    if (overflow > 1) {
      for (const el of document.querySelectorAll("body *")) {
        const rect = el.getBoundingClientRect();
        if (rect.right > doc.clientWidth + 1 || rect.left < -1) {
          const style = getComputedStyle(el);
          if (style.position !== "fixed" && style.visibility !== "hidden") {
            offenders.push(
              `${el.tagName.toLowerCase()}.${String(el.className).split(" ")[0]} right=${Math.round(
                rect.right,
              )}`,
            );
          }
        }
      }
    }
    const images = [...document.querySelectorAll("img")];
    const missingAlt = images.filter((img) => !img.hasAttribute("alt")).length;
    const buttons = [...document.querySelectorAll("button")];
    const unnamedButtons = buttons.filter(
      (b) =>
        !b.textContent?.trim() &&
        !b.getAttribute("aria-label") &&
        !b.getAttribute("aria-labelledby"),
    ).length;
    const links = [...document.querySelectorAll("a")];
    const unnamedLinks = links.filter(
      (a) =>
        !a.textContent?.trim() &&
        !a.getAttribute("aria-label") &&
        !a.getAttribute("aria-labelledby"),
    ).length;
    const headings = [...document.querySelectorAll("h1,h2,h3,h4,h5,h6")].map((h) =>
      Number(h.tagName[1]),
    );
    let headingJumps = 0;
    for (let i = 1; i < headings.length; i += 1) {
      if (headings[i] - headings[i - 1] > 1) headingJumps += 1;
    }
    return {
      overflow,
      offenders: offenders.slice(0, 6),
      missingAlt,
      unnamedButtons,
      unnamedLinks,
      h1: headings.filter((n) => n === 1).length,
      headingJumps,
      title: document.title,
      description: document.querySelector('meta[name="description"]')?.getAttribute("content"),
    };
  });

  const bad =
    report.overflow > 1 ||
    report.missingAlt > 0 ||
    report.unnamedButtons > 0 ||
    report.unnamedLinks > 0 ||
    report.h1 !== 1 ||
    report.headingJumps > 0;
  if (bad) failures += 1;
  console.log(`${width}px ${bad ? "FAIL" : "ok"}`, JSON.stringify(report));
  await page.close();
}

await browser.close();
if (failures > 0) {
  console.error(`${failures} viewport(s) failed`);
  process.exit(1);
}
