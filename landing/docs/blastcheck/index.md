# Verify Code tasks with Blastcheck

Blastcheck adds a **Task check** report to a completed Code turn. It compares the files changed during the turn with the requested scope and checks recorded command results.

## Run your first task check

1. Enable **Check completed Code tasks** in **Settings → Assistant**.
2. Open Code in a Git project. For this example, use a project with an npm test script and adjust the paths to its layout.
3. Send this prompt. Name the exact commands you want recorded, using one `Required check:` line per command.
4. Expand **Task check** when the turn finishes. Open flagged files and inspect the command evidence before accepting the result.

```text
Fix the empty search state and run the test suite.
Allowed files: src/search/**, tests/search/**
Required check: npm test
```

## Read the evidence

| Evidence | Follow-up |
| --- | --- |
| Only allowed files changed and required checks passed after the last edit | Inspect the diff and confirm the result meets the task. |
| The required command failed | Open the output, fix the failure, and rerun the same command after the final edit. |
| The exact required command is missing | Ask the agent to run it and review the new report. |
| A later edit made the check stale | Rerun the check against the updated files. |
| A file changed outside scope | Open the flagged file and decide whether to accept the change or revise the patch. |
| A snapshot is partial, scope is missing, or a requirement is unknown | Review the missing evidence and narrow or clarify the task. |
| Local tests passed and the task also requires remote CI | Open the provider's pipeline and verify the status for the exact commit. |

[Try four interactive reports on the homepage](https://annacode.dev/#task-check).

## What the report covers

The report covers one completed turn. Recheck after later edits. Snapshots exclude Git-ignored files and skip private, Plan, and chat-only turns. The limits are 6,000 paths, 8 MiB per file, 96 MiB of file contents, and 250 reported changes.

Use the report to open a changed file or draft a follow-up. Read the draft before sending it.

```text
Rerun the required test after the last edit.
Allowed files: src/search/**, tests/search/**
Required check: npm test
```

[Desktop reference and Blastcheck source details](https://github.com/MrTalecky/AnnaCode/blob/v0.1.28/docs/desktop-guide.md#task-check)
