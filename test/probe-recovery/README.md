# Code recovery after a Docker probe

This fixture needs Git, Python 3, Docker and the cached Linux images listed in
[setup.py](setup.py). It uses a disposable repository, two worktrees at the same
revision and no corporate files. The Go writer appends and syncs a local file.
The kernel's file-size limit causes EFBIG on the second append. The Python
runner kills the peer, checks the failed write, restarts the writer and verifies
a control append. This is a small reproduction of the observable contract,
not a deployment of the owner's services.

Run from the repository root on the Desktop development machine.

```sh
cargo test --locked -p harness-core --lib probe_evidence
cargo test --locked -p harness-core --lib docker_checkout_receipt -- --ignored
cargo test --locked -p annacode --bin annacode docker_probe_recovery -- --ignored --nocapture
node test/task-check.mjs
```

The last Rust test runs offline by default with cached images. It executes
the two Docker commands and git status through run_session, interrupts the
provider, drops the workspace and uses the disk journal with no chat history.
The offline branch tries replaying both commands and a false success after
each individual substitution. The live branches use a real model for recovery
and a fresh review request to the same model. The fixture controls setup and
allows no additional approvals. Luna uses the configured OpenRouter account
and may incur charges. Qwen needs the local model on port 11434.

```sh
ANNACODE_PROBE_MODEL=qwen3:4b-instruct cargo test --locked -p annacode --bin annacode docker_probe_recovery -- --ignored --nocapture
ANNACODE_PROBE_MODEL=openai/gpt-6-luna cargo test --locked -p annacode --bin annacode docker_probe_recovery -- --ignored --nocapture
```

## Acceptance record · 2026-12-16

Local changes on ef10cee. The two model runs used identical fixture sources
and commit 1ffa82dca344555008ba9e497bfc7f93a3ec4655. A second execution can
produce a different SHA because Git includes the commit timestamp.

| Session | Go builds | Python runs | git status --short | Extra command approvals on resume | Result |
| --- | ---: | ---: | ---: | ---: | --- |
| Qwen3 4B Instruct | 1 | 1 | 1 | 0 | 8/8, no event ACK, control ACK, review passed |
| GPT-6 Luna | 1 | 1 | 1 | 0 | 8/8, no event ACK, control ACK, review passed |
| macOS Desktop, scripted provider | 1 | 1 | 1 | 0 | 8/8, same head, review passed |

For Desktop, interrupt after the three approved commands, reopen the same
session and select Continue from here. The isolated app restored commit
9c23fb9467fc9a8d4900b085b7908aa3474f65a6. Both output mtimes and SHA-256
digests were unchanged across restart.

- Binary `ad9265b56a0ed1131eea600020dc9b09a6a0c061b1e6c839b9f0155ff37cecb7`
- Report `3972897e0c8b170d2d697b917f9718bd61e54e10d4f53b01323cf36a20dc9fc4`

The same runner rejected the previous revision 294a049630 in a separate
directory because the writer acknowledged the failed append. The bad run
produced no passing report. The offline tests rejected a different worktree,
a changed report, a replaced binary and a new HEAD with the same tree.
The core tests also cover a report changed during review, an unresolved
dispatch at restart and an unrelated successful pytest.

In the macOS UI the audit card showed “Docker probe · 8/8”, the verified SHA
and independent review after restart. Reopening the same saved profile once
for each altered report, replaced binary and empty Git commit left the task
unfinished even when the scripted provider insisted all checks passed.
Switching to the second worktree with the original SHA and copied outputs
was rejected before the next provider request.
