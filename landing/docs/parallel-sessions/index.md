# Parallel sessions and worktrees

Open **Workspace panels → Split-screen…** and choose a second Code session. It can belong to another project. Each pane has its own conversation and composer. Drag the divider to resize the panes. Use the controls in the second session’s header to swap or close the split.

[![Two Code sessions with separate chats and composers](https://annacode.dev/images/v0110/anna-split-light-preview.webp)](https://annacode.dev/images/v0110/anna-split-light-retina.png)

## Find running sessions

In Code, running sessions appear first under **Recent sessions**, even when the project is collapsed. Press **⌘K** to find them at the top of Recents. Once the run ends, the session remains in its project.

[![Workspace search with a running project session first](https://annacode.dev/images/v0132/recents.webp)](https://annacode.dev/images/v0132/recents.webp)

## Choose a model by role

In **Settings → Agents**, choose a model profile for Explorer, Editor, Verifier or Local. Inherit uses the main session model. Review the endpoint, save the key and test the connection. The route applies to the next turn in this session. The selected provider can receive project files and tool results. Resetting routes keeps saved keys.

[![Agent model routing and connection test](https://annacode.dev/images/v0132/routing.webp)](https://annacode.dev/images/v0132/routing.webp)

## Give each Code session its own checkout

In Code, attach a Git repository and choose **Create Git worktree** in the toolbar before sending the first request. The session gets its own checkout of committed HEAD. The app keeps local uncommitted changes in the original folder. Changes and local previews use the session’s checkout, while project memory remains shared by the project.

To set a Code session aside, choose **Archive session** from its menu. Open **Archived sessions** in the Code sidebar to read it or choose **Restore session** to continue. The Git worktree, staged and unstaged changes, and untracked files stay on disk. Any queued messages stay paused until you resume them.


## Follow a team in Agents

In Code, open **Workspace panels → Agents**. To try it in a project, paste this message and send it as one turn. Use **Shift + Enter** to add lines.

```text
/parallel
Find where the login form submits credentials
Trace how the session expires
Identify missing tests for session renewal
```

Open **Run tasks in parallel** for a reminder. Each line starts an independent task. Use an Explorer to inspect files. For an edit in Build mode, start a line with `editor:`, for example `editor: Add a regression test for session expiry`. Review the patch before applying it.

[![Agents with three completed reports and one review in progress](https://annacode.dev/images/v0116/anna-agents-light-preview.webp)](https://annacode.dev/images/v0116/anna-agents-light-retina.png)

**Running** shows work in progress. Expand a row to inspect tool calls or stop one agent. Open **Finished** to distinguish successful reports from errors and stopped runs. The count above the composer tracks successful tasks in the current group. A row’s tool count measures completed calls within that task. A dash means a metric was unavailable.

Choose **Settings → Appearance → Agent row size**. Compact is the default. Standard and Large give the mascot, labels and rows more room without changing chat text size.

![Parallel command example](https://annacode.dev/images/v0116/parallel.webp)

### Send a correction while work continues

With Enter to send enabled on Mac, press **Enter** to queue the next turn. For a correction to the running task, use **⌘ + Enter** when the composer offers it. Earlier queued messages stay in order. With Enter to send disabled, use **⌘ + Enter** to queue, then choose **Send now** if available.

### Review delegated changes

Built-in Explorers investigate with read-only tools, including in Plan mode. In Build mode, attach a Git repository root with a commit and ask the model to delegate independent edits in one batch. Each Editor starts from the same committed HEAD in a separate temporary worktree and can modify existing text files. Consecutive delegation calls run concurrently, without a fixed per-turn count. Subagents can make multiple requests and tool calls until they finish, encounter a repeated loop, or reach a shared user budget. Each compacts its own context. The trace shows each job and its report as it arrives. The parent receives the results in call order once the batch finishes.

Open **Review patch** in a subagent trace or choose its patch from **Changes** in the top toolbar. The right panel shows the Git diff and the files you can apply. Acceptance writes the selected files' changes to the project working tree. Git rejects the entire selection if any patch conflicts. Staged changes stay staged. The app saves the review in the conversation and removes the temporary checkout after the subagent exits. Changes outside committed HEAD stay in the original working tree.

[Check the result in Live Preview](https://annacode.dev/docs/live-preview/).

## When one agent fails

In interactive Code with completion checks enabled, AnnaCode saves individual reports as they arrive. After a recoverable failure, it can reassign just the unfinished task once if the workspace is unchanged and the budget allows. It skips automatic reassignment after a stop or an attempted edit.

For example, start two readers in the same session.

```text
/parallel
Read README.md and identify the install command
Read CONTRIBUTING.md and find the test command
```

If one reader fails, check the successful report and the remaining blocker in **Agents**. An unresolved failure blocks a passing group verdict. A stopped line is withdrawn from the explicit list. An editor’s patch stays separate until you review it. After an interruption, inspect pending patches before asking for another edit.
