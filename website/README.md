# AnnaCode landing page

Run `npm ci` and `npm run build:site` from the repository root. The build prerenders the React page, then copies the HTML and fingerprinted assets into `landing/`, which is the Render publish directory. Serve that directory with a static HTTP server for local review. Commit the generated HTML and its referenced assets with source changes on the deployment branch.
