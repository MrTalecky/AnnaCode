# Code, permissions and review

To split a task across agents, see [Run parallel tasks and follow progress in Agents](https://annacode.dev/docs/parallel-sessions/#follow-a-team-in-agents).

Attach a local repository in Code and select a model that supports tools. For a first task, try:

```text
Inspect why the search page can show a stale result. Propose a plan first.
After I approve, make the smallest fix and run the relevant tests.
```

Open the file tree to inspect sources and use **Changes** to review the working diff. Expand an activity row to see tool calls and command outcomes. A count such as ×3 tells you how many times the tool ran. Check the result for each requested test before treating a change as verified. Use [Blastcheck](https://annacode.dev/docs/blastcheck/) to add a file boundary and required checks.


[![A split diff for a working change](https://annacode.dev/images/v0110/anna-code-light-preview.webp)](https://annacode.dev/images/v0110/anna-code-light-retina.png)

## Live preview

Attach a project in **Code** and ask the agent to start its development server and check desktop and mobile. The approval inside the chat shows the executable, arguments, working directory, and local address. The command should serve HTTP on the selected `127.0.0.1` port. For Vite, one example is `npm run dev -- --host 127.0.0.1 --port 5173 --strictPort`.

**Live preview** opens on the right when the server responds. The initial **Fit to panel** view follows the pane as you resize it. Switch between Desktop (1365 × 900) and Mobile (390 × 844), reload, open the URL in your browser, or inspect server logs. The server stays up across turns and when the pane is closed. **Stop server**, changing projects, deleting the session, or closing the app ends its process group.

Enter a route in the address bar to navigate within the local server. Open additional tabs with **+**. Each tab keeps its own address and back and forward history.

[![The Ridgeline sample site resizing beside a Code conversation](https://annacode.dev/images/v0149/anna-trail-dark-preview.webp)](https://annacode.dev/images/v0149/anna-trail-dark-retina.png)

## Follow a Code session

Send a first message to start a session. The sidebar uses the beginning of your request as a temporary title. When the model suggests a shorter title, it appears in the sidebar and toolbar. Choose **Rename** in the conversation menu to set your own title. A late suggestion will keep your edit.

The status line shows elapsed time and the current action. During generation, **≈** marks a rough count of streamed text and tool arguments. Private reasoning is excluded. Expand the last activity row after the turn to see the output token count if your provider reported it. The estimate is never used for billing.

## Narrow a task in progress

If a task changes, send a follow-up such as “Only prepare the merge request. Do not merge or delegate.” In a project, Code keeps that limit through further clarifications in the same turn. Start a new task if you want to expand the scope again. A different passing test cannot clear a failed required check. Rerun the failed command and review its result. When repeated inspections return the same evidence, Code can reuse those results and try a different approach.

## Check a multi-file audit

When several folders contain files with the same name, give Code the full relative path for each source. Ask for one row per difference, with values in their original units. Let the agent choose how to read the files or use `/parallel` for separate assignments.

For recognized multi-file audits, the reviewer checks the current sources. If a primary file changes during review on macOS, the result requires another check. This also covers logs ignored by Git. Compare important numbers with the original rows. A review can still miss a discrepancy.

A small output budget can interrupt the reviewer. Check the last step, increase the output allowance if available and use `/resume` in the same session. [Measurements and limitations](https://github.com/MrTalecky/AnnaCode/blob/v0.1.49/test/session-recovery/steady.md)

## Recover parallel tasks

In **Code → Recent sessions**, running sessions appear first across projects. Open the original conversation and send `/resume` after restarting AnnaCode. Finished reports are kept. AnnaCode can retry unfinished Explorer tasks from the original `/parallel` list. A stopped task stays stopped.

Editors work in a separate Git checkout. After an interruption, expand the recovered patch in the activity trace. Check the diff and apply only the files you want. A saved patch can be incomplete. Resuming the group does not run the editor again or apply its work.

For a separate version check per target, put a version string in each project file, or use a JSON object with a string field named `version`. For example, send this in a project containing both markers.

```text
/parallel
Verify version R21-4043 in alpha.txt
Verify version R21-4043 in beta.json
```

If only the second marker is stale, correct it and send `/resume`. AnnaCode rechecks the markers and dispatches only the missing assignment. This verifies local files. A live deployment requires independent evidence from the environment. Keep each list within 24 assignments and 6,000 characters.

## Resume Code work

After a restart, open the same project and session, then send `/resume`. If you change the goal to “Report only”, Code can read requested evidence without editing files or running the suite again. “Fix it and rerun the full suite” keeps the original check and file restrictions. A saved CI status describes the earlier run. Check the command and exit status in the activity trace for the current result.

For short local questions Code can limit the tools shown to the model. If an argument is invalid, Code can show the relevant schema, ask for a corrected call and change approach on repeated errors. Corrections count toward the request budget. A tool still needs its usual permissions. If an external write has an unknown outcome, check the destination before retrying.

Select another model on the same server to continue a saved task. If you switch to a different server, AnnaCode asks for one-time permission before sharing the saved context, even in Bypass mode. The first response shows the model identifier when the server reports one.

The original checks stay attached to the task. For example, a passing test for a failed operation cannot prove that the operation succeeds. If the agent keeps reading the same result, Code tries one change of strategy per turn. When an MCP tool definition is missing or stale, AnnaCode can refresh the catalog and check the arguments again. Review any write whose outcome is uncertain before trying it again.

## Check a merge request

Ask “How is the MR?” after a reply that identifies a merge request. In long Code sessions, AnnaCode can omit old tool exchanges while keeping the previous answer, user instructions and current results. Include the review number if you mean a different MR. Ask separately whether the latest commits were pushed.

For a routed connector, AnnaCode requests the tool catalog on the selected route. Connection and data access still use your permissions.

If a trial merge is open in a nested Git worktree, AnnaCode guards against starting a second direct merge in the main checkout during that task. This check covers direct Git commands and linked worktrees within the workspace. Check shell scripts and external worktrees separately.

If the connection drops during a merge, inspect `git status`, `git diff` and `git diff --cached` before resuming. Changes in the index and the working tree can differ.

## Check library documentation

In Code, attach a project and enable Context7 in Plugins. Ask a focused question such as “Check the React 19 documentation for when useEffect runs cleanup after dependencies change. Include the source.” You can leave out the connector name. AnnaCode offers the installed connector to the model and checks the selected library ID against the current search results.

To limit the lookup, ask to use only Context7. If it is disabled or you decline access, AnnaCode stops that lookup. A documentation question never installs a connector automatically. Check the cited page before relying on version-specific behavior. A current reference may omit the release number.

## Check a dependency before editing

Connect Context7 in **Plugins**. Open a Code project that pins a library version. For example, in the Naval example from Click 8.1.8 with a local test, ask

> Check the Click 8.1.8 documentation for the option that shows the default speed in help. Keep the default at 10. Edit only naval.py and run python3 -m pytest -q test_speed.py.

When AnnaCode can identify the dependency and version, it checks the reference before proposing the edit. Review the source and approve each requested action. If you decline the lookup or the pinned version changes, the task pauses. Unversioned documentation is flagged and still needs a local check.

If the app closes after an edit, reopen the same Code session and send `/resume`. AnnaCode checks the saved work and can reuse a successful Python test when the command, project and runner still match.

For a short question about one file, name it directly. Code checks the current file before accepting an answer. Providers may reuse parts of the prompt. Cache hits and reported costs depend on the provider.

## Follow a check

In Code, short activity rows appear between the agent’s updates. Click a row to inspect calls, results and available usage details. **View live output** appears when a running check starts producing output. Open it for the latest lines. When the check ends, expand the activity to inspect the result.

[![A running check with its output expanded](https://annacode.dev/images/v0136/output.png)](https://annacode.dev/images/v0136/output.png)

AnnaCode times the workspace snapshots, approval wait and command separately. It tracks repeated reads of the same file ranges and estimates context use from the current request, including tool definitions. In Auto and Guided, a model can correct a malformed single tool request once before the turn pauses.

You can [reply to selected passages](https://annacode.dev/docs/chat/#reply-to-a-passage) while a check runs.

## Plan and decisions

Choose **Bypass permissions** under the composer to approve enabled foreground tools automatically in that conversation. On macOS, a request to open a local folder can use Finder directly. System permissions and connector availability still apply.

A `/background` turn can continue after the app quits. If the worker dies after saving a draft, its replacement verifies the file before continuing. A completed answer or pending question appears once in the originating chat. Automatic recovery stops when the last operation could have produced an unverified external effect.

Turn on **Plan** in a Code session to explore a task with read-only tools. With a project attached, the agent can inspect files. Turn Plan off when you want it to implement changes under the normal approval rules.

A tool-capable model can pause a project task or a Plan turn to ask a question. The question and its options survive a restart. When the model can cite a preference from your messages, the composer can show a suggested reply. Press Tab or **Use suggestion** to insert an editable draft. The agent continues with the message you send. Resolve the question at the original model endpoint before switching endpoints in that session.

## Model budgets

Put `/budget 8` on the first line of a task to allow up to eight model requests. Put the task on the next line. Use `/budget 8 120s` to also set a 120-second window for starting model requests. Supported values are 1–96 requests and 1–86400 seconds.

The budget covers the main agent, subagents, independent review and context summaries within the same turn. When time runs out, requests and tool work already underway can finish. At a budget pause, conversation history retains the task and recorded tool results. Continue with a new message and add a new budget if needed.

## Long sessions and conflicting edits

In the project editor, **Check again** refreshes a conflicting file without discarding the draft. In long conversations, **Show earlier messages** reveals older turns in batches. The conversation rail still jumps directly to earlier prompts.

## Inspect a session

Click the ring beside the model to open **Session usage**. In Split-screen, click either conversation to follow that session. Context estimates describe the latest request. Output tokens sum the turns that reported them. Tool counts include recorded subagent calls. Use **Show steps** on a paused or failed turn to inspect the underlying operations.

In **Agents**, **Unavailable** means that usage was not reported. **Partial** shows the sum for reporting agents and the fraction covered. A reported zero remains visible. Prices are estimates.

## Keep a task on scope

Give Code a concrete outcome. List allowed files and a supported test on separate lines.

~~~text
Reject an empty identifier without changing valid input.
Edit only src/parser.py
Run `python3 -m pytest tests/test_parser.py`
~~~

Use relative file names separated by commas. Direct text edits outside the list are blocked. Code also checks for unexpected changes in the workspace snapshot before delivery. This is a review check, not a sandbox. Other processes can change files and AnnaCode does not revert them.

A different passing test cannot replace the named check. If the workspace changes, repeat the check. When work stalls, read the blocker and use `/resume` to continue with the saved goal and constraints. For custom scripts, describe the expected observations for review. [Supported forms and limits](https://github.com/MrTalecky/AnnaCode/blob/v0.1.49/docs/desktop-guide.md#code-task-contracts)

When you name files to read, AnnaCode tracks the requested scope across follow-ups. A choice between two files can be clarified before the first read. If you ask for several checks, review each result in the task card. After a restart, a previously confirmed check can be reused when the command and relevant project state still match.

## Verify a fix against an older commit

When a failure is tied to a specific commit, name it in your request. For example, “The probe failed on abc1234. Repeat the probe and return a new SHA.” Code checks whether the current commit descends from the failing commit. A fix that was already present when you opened the session can qualify. If you explicitly ask for a new commit, Code still expects the revision to change during the task.

For the supported Docker AOF fault probe, Code can retain a successful run separately from later commands such as `git status`. The workflow uses a fresh Go build, an isolated binary directory and a new run directory under `.agent-harness`. Code checks the binary hash, the runner output and the JSON report, including whether acknowledgement was withheld during the write error and the control request succeeded after recovery.

On `/resume`, Code checks the working copy, commit, report and binary again before passing the result to independent review. Old sessions without this evidence may need a fresh run. Other custom runners may require manual verification.

## Recover after a connection loss

In preview 0.1.45, Qwen 4B sometimes stopped before making an edit after a connection loss and a change of task. If the run pauses, check the last completed action before resuming. [Recovery test results](https://github.com/MrTalecky/AnnaCode/blob/v0.1.49/test/session-recovery/autonomy.md)

When a saved interactive Code task times out before the first model event, AnnaCode can wait and retry within the available request or time budget. Without an explicit budget, retries are limited. After a dropped stream the recovery step can read files and saved results. It cannot run commands. You can stop the wait. If work pauses, reopen the same project and session and send `/resume`.

To review a failure without changing the project, ask for a report only. To change the code, specify which files may change and ask for the full suite. Check the command and its result in the activity trace. A saved CI identifier describes an earlier observation. Check the current revision in CI before relying on it.

[![Example of a revised task, a full test run and one changed file](https://annacode.dev/images/extensions/anna-recovery-light-preview.webp)](https://annacode.dev/images/extensions/anna-recovery-light-retina.png)

## Verify an interrupted save

If a connector loses the reply to a file write, the destination may already contain the change. Ask Code to check the interrupted save. Review the exact destination and approve the connector read if appropriate. A local file with the same name cannot establish what was saved remotely. If you decline access or the read cannot confirm the result, the write stays on hold.

For a connector with conditional writes, a changed revision and matching submitted fields are required for automatic verification. Review the stored content before releasing the hold. [Connector setup and manual checks](https://github.com/MrTalecky/AnnaCode/blob/v0.1.49/docs/desktop-guide.md#conditional-writes)

## Find saved work

Open **Your library** and choose **Recents**, **Projects** or **Artifacts**. Running sessions appear first in Recents. Search artifacts by name or source, filter by type and switch between grid and list.

![Artifacts in Your library](https://annacode.dev/images/v0149/anna-library-light-preview.webp)
