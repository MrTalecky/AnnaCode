# AnnaCode statistics

The dedicated Render Python service accepts only fixed, pseudonymous product events. Its private PostgreSQL database contains no account names, IP addresses, user agents, chats, files, paths or model/provider data. Platform infrastructure can still receive network metadata.

Deploy `analytics/render.yaml` in the AnnaCode Render workspace. `DATABASE_URL` is an internal database reference. Render generates independent report and verification credentials. Production clients use `PUBLIC_INGEST_KEY`, an intentionally public project key (not proof that an event is genuine).

- `POST /v1/events`: ≤1 KiB strict allowlist, daily per-ID limit, event-ID deduplication.
- `GET /health`: database readiness, no statistics.
- `/report` and `/metrics.json`: HTTP Basic Auth, username `anna`, secret `REPORT_PASSWORD` from the service Environment panel.
- Events sent with `TEST_INGEST_KEY` are quarantined and excluded from every production metric.
- All dates use UTC. Daily active installations and browsers must not be summed to calculate unique people.

Website visitors can opt out in the footer. DNT/GPC are respected. Application settings expose the native persisted opt-out. Re-enabling app statistics takes effect at next launch. Offline events can be missed. First activation of an existing profile is separated from new profiles; reinstalling or clearing local data can create another ID.

Compile application clients with `ANNACODE_ANALYTICS_URL` and `ANNACODE_ANALYTICS_PUBLIC_KEY`. Configure the website in `website/analytics-config.js`. Never put report passwords, database credentials or verification keys in public builds or Git.
