# Code recovery after a review request changes scope

Regression derived from a December session. All test inputs are synthetic. No corporate log, credentials, personal path or project is used.

* [Session replay](../../crates/harness-core/src/session_regression.rs) starts with a stale build plan. During streaming the operator narrows the task to MR preparation. Four identical file reads exercise the discovery guard. The adapter then injects a connection failure and a stream interruption. The live provider receives the accumulated evidence and restricted read tools. Check the draft status, exact revision and failed suite despite an isolated passing test. Reopen the journal and check the new scope.
* [Command replay](../../crates/harness-core/src/code_recovery_tests.rs) appends a marker once. Test a lost connection, interrupted stream, timeout, forbidden command request on retry and persistent outage. The marker must occur exactly once.
* Journal checks cover informal Russian continuations, failed CI on a specific revision, a timed-out worker, container platform, omitted raw output and an additional description request after narrowing scope. Different inspections can trigger a second pivot. Identical sets cannot. The twelve-search limit still applies.

| Live provider | Synthetic replay | Time excluding compilation |
| --- | --- | --- |
| Ollama qwen3:4b-instruct | Passed | 11.47 s |
| OpenRouter openai/gpt-6-luna | Passed | 3.76 s |

Run with REPLAY_MODEL and the ignored live_mr_replay test. Luna requires ANNACODE_EVAL_OPENROUTER_KEY. Both models produced the final response. The adapter scripted initial tool selection and injected faults. This does not measure autonomous tool selection or real GitLab availability. No merge or remote write was attempted.
