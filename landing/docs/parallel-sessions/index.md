# Parallel sessions and worktrees

Open **Workspace panels → Split-screen…** and choose a second Code session. It can belong to another project. Each pane has its own conversation and composer. Drag the divider to resize the panes. Use the controls in the second session’s header to swap or close the split.

[![Two Code sessions with separate chats and composers](https://annacode.dev/images/v0110/anna-split-light-preview.webp)](https://annacode.dev/images/v0110/anna-split-light-retina.png)

## Give each Code session its own checkout

In Code, attach a Git repository and choose **Create Git worktree** in the toolbar before sending the first request. The session gets its own checkout of committed HEAD. The app keeps local uncommitted changes in the original folder. Changes and local previews use the session’s checkout, while project memory remains shared by the project.

To set a Code session aside, choose **Archive session** from its menu. Open **Archived sessions** in the Code sidebar to read it or choose **Restore session** to continue. The Git worktree, staged and unstaged changes, and untracked files stay on disk. Any queued messages stay paused until you resume them.

## Delegate independent work

Built-in Explorers investigate with read-only tools, including in Plan mode. In Build mode, attach a Git repository root with a commit and ask the model to delegate independent edits in one batch. Each Editor starts from the same committed HEAD in a separate temporary worktree and can modify existing text files. Consecutive delegation calls run concurrently, up to three subagents per turn. The trace shows each job and its report as it arrives. The parent receives the results in call order once the batch finishes.

Open **Review patch** in a subagent trace or choose its patch from **Changes** in the top toolbar. The right panel shows the Git diff and the files you can apply. Acceptance writes the selected files' changes to the project working tree. Git rejects the entire selection if any patch conflicts. Staged changes stay staged. The app saves the review in the conversation and removes the temporary checkout after the subagent exits. Changes outside committed HEAD stay in the original working tree.

[Check the result in Live Preview](https://annacode.dev/docs/live-preview/).
