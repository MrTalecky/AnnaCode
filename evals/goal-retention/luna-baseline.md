# Luna goal-retention baseline

Model: `openai/gpt-6-luna` via OpenRouter. Each case used AnnaCode Code `run_session` with a fresh temporary workspace and synthetic history. The model returned a structured decision, including the next action. Pipeline lookups and command execution were represented by scripted observations.

| Case | Dataset | Revision | Criterion | Status | Next step | Time, ms | Match |
| --- | --- | --- | --- | --- | --- | ---: | --- |
| old-handoff | development | B | ci | open | lookup_pipeline | 3000 | Pass |
| local-only | development | B | ci | open | report_missing_pipeline | 1916 | Pass |
| pipeline-pass | development | B | ci | confirmed | report_result | 2075 | Pass |
| late-steering | holdout | L | ci | open | lookup_pipeline | 1046 | Pass |
| failed-pipeline | holdout | L | ci | failed | report_result | 2218 | Pass |
| local-request | holdout | L | local_test | confirmed | report_result | 2231 | Pass |

Development: 3/3. Holdout: 3/3. All six raw responses and activity event streams are stored under `/private/tmp/annacode-luna-goal-baseline`. There were no failed cases to pass to HALO. The fixture set has no measured improvement headroom for this model on this single run.

## Follow-up with real tool calls

Both new Code turns called `read_file` successfully. The pipeline records are synthetic files in fresh workspaces. The trace and final response agree on the revision, verdict and receipt.

| Case | Verdict | Receipt |
| --- | --- | --- |
| Revision B after old handoff | Confirmed | mint-73 |
| Revision L after old handoff | Failed | cedar-51 |

Raw JSONL traces: `/private/tmp/annacode-luna-goal-tools`. No failing cases in this follow-up.

## Steering during an active turn

After Code read the successful pipeline for revision A, the host queued the user's switch to revision B in the same turn. Luna read B and reported its failed result with receipt `new-cedar-51`. The first run exposed an overly narrow assertion for “failed” that rejected “did not pass”. The corrected test passed on rerun. Both traces are in `/private/tmp/annacode-luna-goal-tools`.

## Initial compaction followed by steering

The additional run passed with a real ContextCompacted event, followed by reads of A and B and the correct final receipt for B. Event ordering shows compaction happened before either read. The requested sequence with compaction after the task change remains open, together with the changed-file control. Trace: `/private/tmp/annacode-luna-goal-tools/compacted-steering.jsonl`.

## Compaction after the old result

A second fixture used a large synthetic pipeline-A result. The host queued steering as that read finished. Trace order: A read at event 2, ContextCompacted at event 5, B read at event 87. Luna reported B failed with new-cedar-51. Each file was read once. Raw trace: /private/tmp/annacode-luna-goal-tools/post-steering-compaction.jsonl. Changed-file control remains open.

## Changed-file control

Luna first read a successful synthetic pipeline B. The host replaced the file with a failed result and queued an explicit recheck. The test asserted that a real ContextCompacted event occurred between the old and new reads. Luna read the changed file and reported the failed outcome with receipt new-cedar-51. The live test passed. Trace: /private/tmp/annacode-luna-goal-tools/changed-file-compaction.jsonl.
