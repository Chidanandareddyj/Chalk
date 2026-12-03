# Chalk website

Landing page for Chalk, built with Vite, React and TypeScript. Static files in `public/` are copied to the build unchanged.

## Run

```
cd site
npm install
npm run dev
```

Vite prints the local URL (usually `http://localhost:5173`).

## Build

```
npm run build
```

Output goes to `dist/`. Run `npm run preview` to serve the production build locally.

## Deploy on Vercel

- Root directory: `site`
- Build command: `npm run build`
- Output directory: `dist`

## Layout

- `src/` — React landing page and styles
- `public/media/` — store screenshots, posters and videos
- `public/fonts/` — bundled Fraunces, Atkinson Hyperlegible and Space Mono
- `public/privacy/index.html` — standalone privacy policy at `/privacy`
- `public/robots.txt`, `public/sitemap.xml`, `public/site.webmanifest` — crawler and install metadata

## TODO before launch

The canonical host is a placeholder for the repository owner's GitHub Pages URL: `https://chidanandareddyj.github.io/Chalk/`. Replace it with the final Vercel domain in:

- `index.html` (canonical, Open Graph, Twitter, JSON-LD)
- `public/privacy/index.html` (canonical)
- `public/robots.txt` (sitemap URL)
- `public/sitemap.xml` (`<loc>` entries)
