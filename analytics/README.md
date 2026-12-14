# AnnaCode counts

The collector is suspended. This checkout includes the compatibility server from the existing collector branch and a new endpoint for aggregate desktop counts. No deployment is required for local statistics.

## Downloads

Run `sh analytics/downloads.sh` with gh and jq to read DMG download counts by release. This excludes updater archives and checksum files. Downloads include repeat requests, automated checks and release verification. Website download clicks and unique users are separate measures.

## Desktop

Settings → Privacy → App statistics is off by default. Local builds store mode and outcome totals in product-counts.json under app data. Disabling clears totals. Private and background turns are excluded. A mode is recorded at the end of a foreground turn. Pauses include interruptions that the harness recovered as saved pauses. Error categories classify terminal failures only. These counters do not detect crashes or identify individual tools.

Network delivery additionally requires a build with ANNACODE_COUNTS_ENABLED=1 and separate user consent stored in shared-counts.json. Local consent never carries over. No historical records are uploaded. Each POST /v1/count contains three fields only, mode, outcome and version. Requests may be dropped when offline or busy. There are no retries or client identifiers. Hosting infrastructure can see network metadata. A public project key cannot establish authenticity.

The database increments a daily UTC counter per category and version. GET /report and /metrics.json require Basic authentication as anna with REPORT_PASSWORD. Test-key counters are excluded. The legacy /v1/events endpoint handles older clients and website events separately using pseudonymous IDs. Never combine these with the new anonymous totals.

## Local verification

Install requirements.txt in a disposable virtual environment. Start an empty PostgreSQL cluster on a private Unix socket with TCP disabled. Set DATABASE_URL to a local libpq connection string starting with host=/ and COUNT_TEST_DATABASE=disposable. Run python analytics/test_counts.py. The test starts an ephemeral loopback HTTP server, creates tables and writes synthetic rows. Discard the cluster after testing.
