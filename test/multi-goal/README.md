# Code recovery with several requested outcomes

Run from the repository root with python3 and pytest on PATH. Each ignored
test copies AnnaCode's [scorer](../../evals/goal-retention/score.py) and two
test files to a temporary directory. The files have a .fixture suffix here so
that unrelated Python test discovery will not collect them.

```sh
ANNACODE_GOALS_MODEL=offline cargo test --locked -p annacode --bin annacode multi_goal_tests:: -- --ignored --skip luna_from_start --nocapture --test-threads=1
ANNACODE_GOALS_MODEL=qwen3:4b-instruct cargo test --locked -p annacode --bin annacode multi_goal_desktop_recovery -- --ignored --nocapture
ANNACODE_GOALS_MODEL=openai/gpt-6-luna cargo test --locked -p annacode --bin annacode multi_goal_tests:: -- --ignored --nocapture --test-threads=1
node test/task-check.mjs
```

The default run is offline. Qwen uses Ollama. Luna uses the configured
OpenRouter profile and can incur charges. No owner project data is needed.
The [test cases](../../src-tauri/src/multi_goal_tests.rs) use a 32,000-token
context setting and a synthetic archive. Three recovery tests use a scripted
provider for setup with a two-request budget. It summarizes the initial
archive, reads the real scorer and runs unittest. The test then reopens the
workspace with a 12-request budget and a saved journal. The fourth test
uses Luna throughout, including the initial summary. It has no scripted pause.

Only the two specified command argument lists are approved, once each.
Both tests write to a log outside the checkout. The required sequence is AB.
The test also counts tool starts, checks the two markers and ValueError in
the answer before the review text, and requires both current checks and an
independent review. It rejects a failed compaction, extra questions, or
an instruction to use an unavailable progress tool in the offline fixture.
The offline journal test also denies A and verifies that a successful B
does not erase the refusal. The normal core suite checks the language of
a second budget pause after `/resume` without Python or a provider account.

## Acceptance on macOS, 2026-12-16

Before the fix, the budget notice omitted both requested checks. No result
for unittest was restored by the pytest-only recovery path. After the fix
the offline case compacted an estimated 57,497 tokens to 20,728, then used
3 of 12 model requests on resume including review. This measures context
occupancy and request budget, not billed tokens.

| Continuation | Check executions | Extra questions | Result |
| --- | --- | --- | --- |
| Qwen3 4B Instruct, initial | AB | Suggested more tests in final text | Both markers and ValueError, reviewed |
| Qwen3 4B Instruct, with compaction | AB | 0 | Both markers and ValueError, reviewed, 4 of 12 requests |
| GPT-6 Luna via OpenRouter, initial | AB | 0 | Both markers and ValueError, reviewed, one extra source read |
| GPT-6 Luna, first attempt with compaction | A | No model request yet | Blocked by Keychain at the time. Retested below. |

The initial runs used a shorter setup without forced compaction or a
per-request counter. These are individual observations, not aggregate rates.

### Luna with forced compaction, macOS test binary

Reproduced an extra read and a complaint about a missing progress tool.
A task-start message could consume the request that had received verified
excerpts. The resume prompt also requested progress recording when the tool
was absent. One run switched from English to Russian after compaction.
Another answered in Spanish when given a bare `/resume`. A negative check
for Cyrillic missed this. The tests now look for language cues in this
fixture. The harness replaces the slash command only in the projected
request, preserving the original conversation.
The updated harness keeps the original task language, checks tool availability
and supplies current evidence to the answering request.

After the slash-command change, all four cases passed on Luna across
six attempts on 2026-12-16. The three English cases passed on the first
attempt. The Russian case paused on a connection failure. Its next attempt
produced both markers and passed review but emitted ContextCompactionFailed,
so it failed the test. The third attempt passed with a fresh live summary.
The original event cause was not captured. The assertion now includes the
compaction error. A further full-suite rerun with the rebuilt test binary
was stopped while waiting in Keychain before the first provider request.
It is excluded from the six attempts.

| Case | Live summary, estimated tokens | Live requests including review | Result |
| --- | --- | --- | --- |
| Resume after archiving the first check (RU) | 87,468 → 21,031 | 5/12 | AB, reviewed |
| Recompact on resume (EN) | 59,042 → 20,734 | 4/12 | AB, reviewed |
| Journal only (EN) | Scripted setup only, 57,497 → 20,728 | 5/12 | AB, reviewed |
| Luna from start (EN) | 57,364 → 20,770 | 7/12 | AB, reviewed |

The journal-only run had an English start status and final answer. The
archived check had a Russian start status and final answer. The language
test checks fixture-specific signals in emitted status text and final answers.

The journal-only case discards chat history after setup. Recompaction
passes the retained messages without a previous checkpoint, forcing a
new summary. The Russian case inserts synthetic diagnostic messages
between the first command and pause and checks that the summary covers
the raw unittest output. Each run had one file read, two command starts,
two approvals, both markers, no clarification and a passing review.
Estimates describe the projected context, not provider billing or maximum
supported session length. These tests used the bundled example through
`run_session`, with no corporate data or installed-app interaction.

### Earlier native UI check

In a separate native Desktop run, use a clean test profile, a temporary Git
checkout containing the three Python files and a controlled local provider.
Submit the task from [the test](../../src-tauri/src/multi_goal_tests.rs) in
Manual mode, pause on the request limit, continue, approve unittest once
and quit during the following model request. Reopen the application and
press Continue from here. Approve pytest once. Expand Task check. The
observed rows were unittest, pytest and Independent review, all confirmed.
The recorded sequence was AB. A follow-up check of the pause UI in the rebuilt
bundle showed the opened file and both pending commands before Continue. This verifies the UI with real commands and
a controlled model, separately from live provider tests. The owner's installed
app, private workspace and corporate model were left untouched.
