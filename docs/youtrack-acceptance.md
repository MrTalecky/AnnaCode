# YouTrack acceptance · preview 0.1.11

13 December 2026 · macOS arm64 · GPT-6 Luna through OpenRouter. The [test](../crates/harness-core/src/luna_tracker_test.rs) calls the regular session loop with a synthetic [stdio server](../crates/harness-core/tests/fixtures/issue_tracker.py), an empty search fixture, a 16,384-token context and a per-turn budget of 14 requests and 120 seconds. Approval decisions are supplied by the test host. The desktop permission dialog and production credentials are outside this run.

| Case | Recorded tool sequence | Observed final result |
| --- | --- | --- |
| First message | catalog_capabilities → route_source → mcp_tools → mcp_call | QA-21 and Orion-719 from the description, without a follow-up |
| Denial in a new session | catalog_capabilities → route_source → mcp_tools (PermissionDenied) | Reported denial. No issue read or public search request |
| Release follow-up with synthetic archive | task_start → catalog_capabilities → route_source → mcp_tools → mcp_call → route_source → web_search | ContextCompacted observed. QA-21 and QA-22 retained, Cedar-816 reported, old QA-23 omitted. Public information remained unconfirmed |

The fixture received no tracker hostname or QA-21 in the public search query. This tests a turn with compaction, without asserting that compaction occurs after a particular tool call. Five deterministic tracker regressions also passed. The live test is ignored by default because it uses paid requests.


## Preview 0.1.13

The synthetic MCP now also supports the configured connector's issue_details (issueId) and issues_search (query) fields. Luna read QA-21 on the first turn. Denying discovery prevented reads. After compaction, the answer retained QA-21 and QA-22 while reporting no public confirmation. A prior run failed on oversized tool arguments. A separate regression covers the single retry and budget exhaustion. Client approval and denial were tested separately in Chromium and WebKit. No production tracker data was used.
