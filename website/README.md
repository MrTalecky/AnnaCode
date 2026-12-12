# AnnaCode landing page

Run `npm ci`, `npm ci --prefix website/docs`, and `npm run build:site` from the repository root. The build prerenders the React page, then copies the HTML and fingerprinted assets into `landing/`, which is the Render publish directory. Serve that directory with a static HTTP server for local review. Commit the generated HTML and its referenced assets with source changes on the deployment branch.

For the gallery smoke test, serve the build with `python3 -m http.server 8218 --bind 127.0.0.1 -d landing`, then run `node website/test-gallery.mjs` with the Playwright Chromium and WebKit browsers installed. Pass a different base URL as the first argument to check a deployment.

## Documentation

Edit the Markdown pages under `website/docs/src/content/docs/` and organize them in `website/docs/astro.config.mjs`. Astro Starlight builds the pages and Pagefind index under `/docs/`. Reuse gallery screenshots via root-relative `/images/` URLs. The docs describe the published preview. Label behavior from newer source explicitly.

The site build also publishes `/llms.txt`, `/llms-full.txt` and an `index.md` companion for each Starlight page. The Markdown sources are shared with the HTML guides.
