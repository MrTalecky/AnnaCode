# Anonymous product statistics

The event database stores random IDs, event names, app version, activation type and an allowlisted site page. IDs identify installations and browsers, so these measurements are pseudonymous. They do not establish a count of people. The service does not store IP addresses or user agents in the event table. The infrastructure provider still receives network requests and can maintain operational logs.

## Deployment

Use a dedicated Supabase project approved by the owner. Apply schema.sql, deploy ingest.ts as annacode-analytics with JWT verification enabled, and retrieve the public legacy anon JWT. The secret key (or legacy service-role key) stays in the Edge Function environment supplied by Supabase. It never ships in either client.

Set ANNACODE_ANALYTICS_URL to the Edge Function HTTPS endpoint and ANNACODE_ANALYTICS_PUBLIC_KEY to the public anon JWT before building the desktop application. Builds without both values send no events. Configure the same endpoint and public key in the site's website/analytics-config.js and publish the static build. Run report.sql as the database owner to view daily totals.

The collector accepts only a small fixed payload and enforces a per-ID daily limit. Its public credential identifies the application, not a human, and cannot prevent determined event spoofing. Do not equate event counts with verified human usage.

## Events

- app_activation is deduplicated across delivery retries. It distinguishes a new app data directory from an existing installation upgrading to the measured build.
- app_launch records one main application process startup. Worker processes and webview reloads do not send launch events. Failed delivery is not replayed, so offline launches are undercounted.
- page_view records an allowlisted page load. A random persistent browser ID provides approximate unique-browser counts. Browser automation, Do Not Track and Global Privacy Control disable sending.
- download_click records clicks on the project's versioned DMG link. It measures intent, not a completed download or installation.

The app's native settings persist opt-out independently of chat history. Opt-out serializes against an in-flight send and prevents later sends. Re-enabling takes effect on a future launch. Removing all app data or website local storage resets the random identity. Site opt-out is available in every page's footer. Blocking local storage disables website event delivery.

Enable collection only after the actual backend has passed ingestion, duplicate-delivery, invalid-payload and private-read checks. Keep release verification and browser test traffic out of production counts.
