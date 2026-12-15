# Projects and workspace navigation

- **Search** opens from either mode with Cmd+K or Ctrl+K. Search project names and paths, conversation titles and artifact names. Use the up and down arrows to select a result and Enter to open it. When the search box is empty, press Left or Right to switch result types. With text in the box, use Alt+Left or Alt+Right.
- **Projects** shows saved folders in a grid. Filter by name or path, sort by name or recently opened, and pin projects to the top. Open a project to see its conversations, shared instructions, project memory, reference files and artifacts. **Show in Folder** opens the local folder in Finder or the system file manager.
- **Code** has its own sessions and model settings in Customize. Scheduled is the entry point for future automatic runs.
- **Artifacts** aggregates files from `.agent-harness/artifacts/` in your projects. Use the right pane to preview Word documents, spreadsheets (CSV and XLSX), Markdown, text, JSON, HTML, and supported images, audio and video. Result cards in conversations and the library have **Show in Folder**. The preview also offers **Open original**.
- **Plugins** manages installed local packages and standalone skills. Search by plugin, connector or skill name and filter by type and enabled status. Expand a row to inspect it or attach one of its skills. In Code, the same page is available from **Customize**. Under **Connectors**, expand a server and choose **Connect and inspect tools** to view its catalog, estimate the schema size, or disable individual tools.

In Code, choose **New project…** in the sidebar to create a folder and start its first chat. The menu next to each project lets you change its display name, edit its context, archive it, or remove it from the catalog. Restore archived projects from **Projects → Show archived**. Removing a project preserves its conversations, worktrees and files.

From a project chat, say “Every Monday at 8 AM, prepare the release digest” or “Every day at 18:30, summarize the open issues.” **Scheduled** appears after you save the first task. It shows when each task runs next and lets you pause or resume it. AnnaCode uses the device’s local time and runs the task in its original conversation while the app is open. If a run becomes due while the app is closed, AnnaCode runs it once after reopening when the conversation is available.

Choose **Usage** in the project header for recorded output tokens and a per-conversation breakdown. **Settings** opens the separate project dialog, where you can edit shared instructions and memory, choose separate models for the coordinator and new threads, and see enabled skills and plugins. Project conversations use the same extensions as other tool-capable conversations.

When the main Code project conversation receives a request for multiple independent deliverables, the selected model can split the work into separate threads. AnnaCode opens the threads and queues their first messages automatically. Follow their progress and open their artifacts in **Threads**. Drag the divider to resize the project sidebar, or focus it and use the arrow keys. Runs that share a writable workspace take turns.

Use **Context → Add project context** to import a public GitHub file, a downloadable public Google Drive file, or a public Google Doc, or to copy the text of an existing artifact. Imports are local snapshots. Google Docs are imported as plain text.

New conversations in Chat and Code can talk to the model immediately. To work with local files, choose an existing project or create a new one. Create project stores the folder in the app data directory under `projects/`. Create in… lets you pick a different location. The active project appears in the conversation header.

Use the title menu, three-dot button or right-click menu to rename a conversation, pin or unpin it, attach a project, create a project, or confirm deletion. The sidebar has collapsible pinned and recent groups and a title and project filter. The toolbar can hide the sidebar, navigate back or forward, or export the conversation to a local Markdown file. The transcript renders Markdown and offers a jump to the latest message.

Deleting a conversation removes its messages and draft. Its project and generated files remain available. The user menu at the bottom of the sidebar controls appearance and opens model settings.

## Project context

Open a project and add **Instructions**, **Manual memory**, or **Reference files**. Manual notes and instructions are maintained by the user. UTF-8 documents and PDFs with selectable text are copied as text into the local project store. The runtime selects bounded excerpts relevant to the current prompt. A tool-capable agent can read an imported document in full using its project reference name. Context applies to attached Chat and Code conversations, including Chat only. A model endpoint receives this context as part of the current request.

[![Project files and source preview](https://annacode.dev/images/v0110/anna-tree-light-preview.webp)](https://annacode.dev/images/v0110/anna-tree-light-retina.png)

## How AnnaCode chooses a saved answer

To verify a past decision, ask “What export limit did I approve for Ledger? Check the original conversation and link to the message.” Enable **Search and reference past chats** in **Settings → Privacy** first. Search results help locate the conversation. AnnaCode can read the original and continue onto the next page when a value is cut off. A proposal followed by “we’ll discuss the limit later” leaves the number undecided. Open the message link to check the wording.

Use one topic per line in workspace memory. For example, save `Editor: Helix` and ask “Which editor do I prefer?” To check the source, ask “How do you know I prefer Helix?” A workspace note records the preference. It does not establish the original chat or date.

If two lines assign different values to the same label, AnnaCode withholds both values and asks the model to clarify. Edit the notes to keep the correct one. A correction in the prompt applies to the current request. It does not overwrite the stored note.

Project memory uses the question to select relevant topics. For example, if the project contains **Staging release channel** and **Production release channel**, ask “Which production release channel?” A broad question about the release channel can require clarification. Current instructions and verified evidence take priority over past decisions. For changing facts, ask the agent to check the current file or build log.

Shared memory is optional. Records must match the product and version and be marked current. Muted, revoked, archived or stale entries are excluded. If a fact is pinned to a commit, check the checkout and outstanding edits before relying on it.
