# Long Code session regression

The original session stays local. Only aggregated counts and synthetic fixtures are used here.

## Observations

In the last 11 usage records the provider reported 463 attempts, 460 completed requests, 19,547,357 input tokens, 2,076,800 cache-read tokens and 304,485 output tokens. Active time was about 6 h 49 min, including tool work and waits. The export has no per-request time to first token, service-side queue time or build stamp per turn. These counters cannot identify the network fault, price, or exact model thinking time.

There were 486 calls across the corresponding user turns, with 12 repeated name and argument strings within a turn. Similar searches with different arguments and reads after a resume are excluded from that duplicate count. The last two turns each used 47 tools without recording a new plan. The last ended after a successful tool result and three unsuccessful provider attempts. A previous external operation had a successful receipt even though the response displayed only a generic verification blocker.

Eight command digests remained unresolved. They included multiple build failures, local test failures and an inconclusive command. A changed filter, host or wrapper changes the key. Treating every past failure as the current next task lost the distinction between reporting existing evidence and qualifying a new build.

## Recovery behavior

- Keep active verification separate from historical failures. Only an explicit change of scope retires an outstanding check without a pass. A short decision preserves the original subject and evidence paths on restart. The old plan and active parallel assignments no longer drive execution. Earlier failures still appear in the report.
- Retry connection failures after 1, 4, 12 and 30 seconds. An interrupted stream has a tighter limit of two retries. Reset the budget after a successful tool result. Stop for unresolved external writes. Reconnects do not dispatch partial calls.
- Detect repeated search output even across changing arguments and intervening reads. Suggest a different approach before pausing. Keep original results in the transcript. Send names and metadata for older large catalog pages and preserve recent schemas.
- In the 116-request fixture below, the original estimate was 8,214,155 tokens. The revised estimate was 2,554,891 plus 40,237 for four summary bodies, a reduction of about 68%. Production savings depend on the workload and provider.

## Checks

- In [session_regression.rs](../../crates/harness-core/src/session_regression.rs), check legacy receipts, explicit scope changes, unrelated answers, journal reopen, mixed outages, rotated searches with and without a plan, and catalog metadata. The two ignored live tests use a synthetic workspace. The MR replay scripts the first reads and failures. The resume report lets the provider choose tools.
- In [context.rs](../../crates/harness-core/src/context.rs), run `long_code_turn_projects_catalogs_and_bounds_working_history` with `--nocapture`. Compare the sum of estimated message tokens over 116 requests with four large catalogs and 112 small command results. The reference fits the original 230k window and needs no previews for the command results. Add summary transcript sizes separately. This isolates message projection and excludes provider-specific encoding, static tool schemas, summary framing, output and cache billing.
- In [code_recovery_tests.rs](../../crates/harness-core/src/code_recovery_tests.rs), verify that a command with an observable side effect executes once. An exhausted recovery budget must leave a resumable journal.

## Remaining field validation

Use a disposable project and the same provider profile for a sustained run. Compare matched workloads and record response latency, tool latency, input and cache counters, useful checkpoints, retries, and any manual resumes. Exercise both short outages and an outage beyond the retry budget. Confirm external writes independently before continuing. Synthetic tests do not establish continuous operation for 24–48 hours.
