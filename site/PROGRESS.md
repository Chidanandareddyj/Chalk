# Chalk landing page — progress log

Working branch: `landing-page` (from `main`). The site lives in `site/`.
Target: Vercel, project root `site/`, static output in `site/dist/`.

## Log

- Scaffolded Vite + React + TypeScript in `site/`; copied Slate `tokens.css`, bundled fonts, and wrote the base type/colour/motion system in `src/styles/global.css`.
- Copied the two launch videos from the repo root (`chalk-launch.mp4`, `chalk-launch-vertical-1080x1350.mp4`) into `site/public/media/`; extracted WebP posters at 1.5 s.
- Made 1600 px and 900 px WebP versions of the six Store screenshots. Generated `og.png` (1200×630) and the favicon/app-icon set from `app-icon-512.png`.
- Built the top bar (live GitHub star count, hidden on fetch failure) and the hero with the horizontal/vertical launch video, poster and sound toggle.
- Dispatched three parallel sections: interactive demo (A), content sections and copy (B), privacy page + SEO + media audit (C).
- Rebuilt all paths with `srcset`, lazy loading below the fold.
- Canonical host is `https://chidanandareddyj.github.io/Chalk/` as a placeholder until the Vercel domain is set. Only the `<head>` of `index.html`, `robots.txt`, `sitemap.xml`, and `og:url` need to change.

## Notes

- HEIC and Remove background are intentionally absent.
- No invented download counts, reviews, testimonials or usage stats. The only figures on the page come from the demo sample (2.4 MB → 96 KB) and the live GitHub star count.
- Video files are excluded from the JS budget. Total JS target is under 100 KB gzipped.

## Completion log

- 2026-12-03: Finished the interactive demo, file-type actions, privacy facts and policy, screenshots lightbox, FAQ, footer, and Vercel route for `/privacy`.
- 2026-12-03: `npm run build` passes. Production JavaScript is 79.83 KB gzipped; CSS is 9.68 KB gzipped. The video files are separate media assets.
- 2026-12-03: Responsive and accessibility scan passed at 360, 390, 768, 1024, 1280, 1440, and 1920 px. Mouse drag, keyboard selection, and touch two-tap demo flows each produced the sample output.
- 2026-12-03: Lighthouse 13.7 latest completed run: mobile 95 performance / 100 accessibility; desktop 100 / 100. This was before the final progress card cleanup that removed its visible synthetic percentage; the build passed after that cleanup.
- 2026-12-03: Captured each section and the demo states at 390 px and 1440 px under `screenshots/` and reviewed them.
- The canonical host is still a documented GitHub Pages placeholder. Update it in the listed metadata and crawler files when the Vercel domain is known. No deployment was made.
