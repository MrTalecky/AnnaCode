# AnnaCode desktop guide

See the [quick start](../README.md) to install AnnaCode and connect a model.

## Model connections

Open **Model settings** to choose Ollama, LM Studio, an OpenAI-compatible endpoint, OpenAI or Anthropic. Official cloud presets use their fixed API addresses. **Save key** stores the key in macOS Keychain. An OpenAI-compatible endpoint can use an optional Bearer key scoped to its exact API address. Remote addresses with keys use HTTPS. Loopback addresses can use HTTP. Enter the model ID shown by your provider.

**Test connection** makes separate sample requests for streamed text and a tool call. If an OpenAI-compatible provider rejects the sample with `Model not found`, the test checks the model list at the same endpoint. It shows whether the configured ID is listed or reports the IDs returned by the provider. Use **Chat only** for a text model in a session with an attached project. The composer shows the selected provider and model.

Named local models can be defined in `model-profiles.yaml` in the app data directory. On macOS, that directory is `~/Library/Application Support/com.mrtalecky.agentharness/`. At startup, the app loads these profiles into **Model settings → Provider**. Profiles can set the context window, generation limit, sampling options and Qwen reasoning level. Use `apiKeyEnv` or the OMP alias `apiKey` with an environment variable name, or save the key in Keychain through Model settings. [Qwen request format](https://github.com/can1357/oh-my-pi/blob/main/docs/models.md)

Enter a context limit in Model settings or apply the value reported by the connection test. The test can read the active context window from Ollama and LM Studio or `context_length` from a compatible server's model list. The composer displays the selected value as a reference.

### Small or slow models

Open **Settings → Models & API keys**. Leave **Harness mode** on **Auto** for most connections. It guides small models and adapts after tool failures. Choose **Guided** if the model often picks the wrong tool or leaves out arguments. It focuses the first step on a likely source and can ask the model to correct one malformed call before execution. That request counts toward your budget. Choose **Standard** to keep the usual instructions and tool selection.

Under **Response timeouts**, choose **Slow model** to allow 30 seconds to connect, 10 minutes for the first event including connection time, 5 minutes between events and 5 minutes for a context summary. Use **Reset timeouts** to restore the defaults without changing the mode. You can stop a request at any time.

In an interactive Code session, the activity line shows whether AnnaCode is waiting for the model, receiving a draft, retrying a request or running a tool. After 12 seconds without a response update, the line switches to waiting. A stream of reasoning or network heartbeats alone cannot hold the current request open indefinitely. Code pauses the round after 10 minutes without a visible answer or a completed response, or the sum of First response and Idle if longer (15 minutes with Slow model). Visible answer text renews this window. This timer does not run during tool execution or approval. A pause at this limit does not automatically retry the operation.

For a progress update, use one to eight steps. Each evidence entry must fit on one line of up to 180 characters. If it is too long, the error identifies the step and the actual length. Correct the note without repeating the work.

If a stream breaks after a tool has run, inspect the saved results. When Code offers `/resume`, send it to continue from the journal. Check the destination before repeating any external action whose outcome is uncertain.

**Settings → Usage** shows the last limits reported by each model connection and the reset times supplied with that reading. The activity chart counts requests on this Mac over the last seven days. The tables show usage and reporting coverage by model or session. Refresh rereads the locally recorded data.

## Public web search

Public web search is available on a fresh install with a tool-capable model. Automatic search uses Exa MCP and can send the public query to Tavily once if Exa hits a limit, times out, or has a temporary error. Both use their free keyless access. A configured web-search MCP takes precedence in Automatic mode. In **Settings → Models & API keys → Web search**, choose Exa or Brave Search to pin a provider, or Off to disable public search. Brave uses an API key saved in macOS Keychain. Opening a known public page and checking current weather remain available with search off. Expand response activity to see each attempt, matching pages, and opened sources. [Exa MCP](https://exa.ai/mcp) · [Tavily keyless access](https://docs.tavily.com/documentation/keyless)

## Agent activity

Chat, Code and Design show the AnnaCode mark while the agent thinks. Click the thinking line for available details. When you scroll up, look above the input for the current action.

In Code, short activity rows appear between the agent’s updates. Click a row to inspect calls, results and available usage details. **View live output** appears when a running check starts producing output. Open it for the latest lines. When the check ends, expand the activity to inspect the result.

AnnaCode times the workspace snapshots, approval wait and command separately. It tracks repeated reads of the same file ranges and estimates context use from the current request, including tool definitions. In Auto and Guided, a model can correct a malformed single tool request once before the turn pauses.

In Design, the activity line follows the elements arriving in the draft, such as a section, a field or a button. The AnnaCode mark stays in place as the label changes. With reduced motion enabled, the label updates without sliding. Check the preview after the file is saved. Suggestions below an HTML result insert a draft that you can edit before sending.

## Reply to a passage

In Chat or Code, select text in a message. Type or dictate a comment in the popover. **Return** adds the quote and your comment to the draft. **Shift + Return** inserts a line break and **Esc** cancels the edit.

Select another passage to add a second reply. Click a quote above the input to edit your comment, or click **×** to remove it. You can send the comments together without typing a separate message. While the agent is working, the same queue and **Send now** controls apply.

Use **Export conversation** to save the thread as Markdown. AnnaCode confirms a successful save in the conversation. The export includes your quotes and comments.

## Sidebar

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

In Code, use **New**, **Search**, **Projects**, **Your library**, **Plugins** and **More** above the session list. **Recent sessions** starts collapsed when it repeats the only expanded project. Click its heading to expand it. The list includes conversations from all active projects and sessions without a project. Running sessions appear first, even when you sort by title or group by date. After a response, the session stays in the list according to your sort order. Use **View all** to see older sessions, or filter by title or project.

Deleting a conversation removes its messages and draft. Its project and generated files remain available. The user menu at the bottom of the sidebar controls appearance and opens model settings.

## Split-screen in Code

On wide windows (1180 px and up), an open workspace panel sits between both sessions and follows the active session. Click either conversation or focus its composer with the keyboard. The highlighted header and the panel title identify the active session. The panel layout is shared, while file filters, project terminals and preview addresses stay with their respective sessions. Switching sessions resets a subagent comparison to the project diff. Dropping another session replaces the right pane. At narrow widths the sessions can stack vertically.

In Code, the ring beside the model shows the estimated size of the last model request relative to its context window. Hover to see the estimate and limit. An empty ring before the first measurement means the estimate is unavailable. Unsent drafts are excluded.

Drag another Code session from the sidebar onto the highlighted right edge, or open **Workspace panels → Split-screen…** and choose a second Code session. It can belong to another project. Each pane has its own conversation and composer. Drag the divider to resize the panes. Use the controls in the second session’s header to swap or close the split.

## Browser on macOS

Use the globe in the chat or Code toolbar to open a live browser beside the conversation. Enter a web address, follow links, switch tabs and close individual tabs. Each live tab retains its navigation history during the app session. Browser cards from the agent keep their captured screenshots in the conversation. Choose **Open live page** to load the captured address in a new tab.

## Live preview in Code

Attach a project in **Code** and ask the agent to start its development server and check desktop and mobile. The approval inside the chat shows the executable, arguments, working directory, and local address. The command should serve HTTP on the selected `127.0.0.1` port. For Vite, one example is `npm run dev -- --host 127.0.0.1 --port 5173 --strictPort`.

**Live preview** opens on the right when the server responds. The initial **Fit to panel** view follows the pane as you resize it. Switch between Desktop (1365 × 900) and Mobile (390 × 844), reload, open the URL in your browser, or inspect server logs. The server stays up across turns and when the pane is closed. **Stop server**, changing projects, deleting the session, or closing the app ends its process group.

Enter a route in the address bar to navigate within the local server. Open additional tabs with **+**. Each tab keeps its own address and back and forward history.

**Check both sizes** and the agent's `inspect_preview` tool use an installed Chrome or Chromium in a temporary profile. The check reports HTTP status, rendered dimensions, horizontal overflow, and console errors. It saves PNG screenshots alongside other project artifacts. An image-capable model can optionally review those screenshots. The automated check blocks cross-origin HTTP requests, so it can render external assets differently. Use **Open preview in browser** if the project disallows embedding.

On macOS, click **Select element** and then click the part of the live page you want to discuss. The preview highlights the element and captures the visible area around it in the current page state. Review the image, add a comment, and choose **Send to agent**. The conversation receives the comment, PNG, CSS selector, page path, viewport, and visible element text. If a response is in progress, the comment joins the existing message queue. Choose a model that accepts images to send the screenshot.

To test a user journey, ask the agent to run a browser scenario on the live preview. For example, “Fill the checkout form with test data, submit it, and verify that the receipt appears on mobile.” The agent can discover visible controls, click or tap them, enter text, select an option, and assert visible text or the current route. Each run starts a fresh Chromium session scoped to the project's local preview server.

Expand the scenario in the activity trace to see which steps are running, passed, failed, or skipped. The browser stops at the first failed step. **View screenshot** opens the failure or final success image in the right pane. Ask the agent to capture every step when you need a full visual record.

When a scenario fails, the agent receives the failed steps and, with an image-capable model, observations from the failure screenshot. The agent can propose focused edits through the inline approval. After approved edits, AnnaCode reruns the original route, device, steps and expectations in a fresh browser. The trace groups the original failure and up to two retries, with the applied before/after snippets and screenshots on each attempt. Ask for verification only to disable automatic repair for a scenario.

Choose **Save scenario** in a Code trace to save its steps, fixture values, route and viewport in the project. Open **Projects → Saved scenarios** to run it directly or browse the history of runs. Each attempt keeps its step results and screenshot links. Saved reruns use the running project preview or start the previously approved server command in a temporary session. A copied scenario on a new machine can use an approved preview once to remember its local launch command. Definitions and run history live under the project's `.agent-harness/` directory.

## How AnnaCode chooses a saved answer

To verify a past decision, ask “What export limit did I approve for Ledger? Check the original conversation and link to the message.” Enable **Search and reference past chats** in **Settings → Privacy** first. Search results help locate the conversation. AnnaCode can read the original and continue onto the next page when a value is cut off. A proposal followed by “we’ll discuss the limit later” leaves the number undecided. Open the message link to check the wording.

Use one topic per line in workspace memory. For example, save `Editor: Helix` and ask “Which editor do I prefer?” To check the source, ask “How do you know I prefer Helix?” A workspace note records the preference. It does not establish the original chat or date.

If two lines assign different values to the same label, AnnaCode withholds both values and asks the model to clarify. Edit the notes to keep the correct one. A correction in the prompt applies to the current request. It does not overwrite the stored note.

Project memory uses the question to select relevant topics. For example, if the project contains **Staging release channel** and **Production release channel**, ask “Which production release channel?” A broad question about the release channel can require clarification. Current instructions and verified evidence take priority over past decisions. For changing facts, ask the agent to check the current file or build log.

Shared memory is optional. Records must match the product and version and be marked current. Muted, revoked, archived or stale entries are excluded. If a fact is pinned to a commit, check the checkout and outstanding edits before relying on it.

## When one agent fails

In interactive Code with completion checks enabled, AnnaCode saves individual reports as they arrive. After a recoverable failure, it can reassign just the unfinished task once if the workspace is unchanged and the budget allows. It skips automatic reassignment after a stop or an attempted edit.

For example, start two readers in the same session.

```text
/parallel
Read README.md and identify the install command
Read CONTRIBUTING.md and find the test command
```

If one reader fails, check the successful report and the remaining blocker in **Agents**. An unresolved failure blocks a passing group verdict. A stopped line is withdrawn from the explicit list. An editor’s patch stays separate until you review it. After an interruption, inspect pending patches before asking for another edit.

## Project context and design

Open a project and add **Instructions**, **Manual memory**, or **Reference files**. Manual notes and instructions are maintained by the user. UTF-8 documents and PDFs with selectable text are copied as text into the local project store. The runtime selects bounded excerpts relevant to the current prompt. A tool-capable agent can read an imported document in full using its project reference name. Context applies to attached Chat and Code conversations, including Chat only. A model endpoint receives this context as part of the current request.

Use **Edit project → Additional folders → Add folder…** to link another directory on this Mac. Project chats can list and read its current files. Removing a link revokes that source of context. Code changes use the session’s primary worktree.

**Automatic memory** captures important decisions and concrete results after a project turn is saved. AnnaCode asks that turn's selected model to review a bounded excerpt without tools, and stores the returned notes locally with links to their source chats. Later project turns use the relevant notes. The project panel shows progress and lets you edit or remove individual entries, or pause reading and learning. Edits take precedence over future automatic updates. **Learn from past chats** uses the most recent project chat's model connection to review up to four project chats with up to three recent completed exchanges from each. Standalone and incognito chats do not contribute to any project's memory.

**Your designs** shows previews from saved files and conversation visuals. Select a cover to return to its chat. In **Design systems**, name your system, add brand guidance and import design tokens. Select **Use for new designs** to make it the default.

Open **Design** from Chat or Code, or select **New design** from a project. With a tool-capable model, approve saving an HTML artifact to get a card in the conversation. Open it for an isolated canvas, viewport presets, and presentation mode. A prototype can define CSS variables for **Tweaks**. Save them as local preview defaults, refine the prototype in chat, or use **Implement in Code** to prefill a new Code session with the artifact path and selected defaults. The original HTML file stays unchanged until an edit is approved.

The HTML canvas supports inline CSS and embedded raster images and runs without scripts or network access. Other document formats can be revealed or opened with their associated desktop app. Files generated by approved tooling can be shown in chat with the `present_artifact` tool after they are saved under `.agent-harness/artifacts/`.

## Word documents

Ask for an editable document to open a Docs draft next to the chat. The outline appears first, and the pane updates as the agent saves each section. The final save reopens the file and verifies that the saved sections match. Open **Edit document** to change the title, headings or section text in Markdown, then save. **Download Markdown** exports a portable copy.

Ask for a `.docx` to create a Word document with native titles, headings and paragraphs. Attach a DOCX and request a specific text change to save a revised copy with the document formatting. The result appears in the chat and opens in the right pane. The trace shows the chosen delivery format and the file write.

## New and incognito chats

Use Cmd+N or Ctrl+N to start a new conversation in the current mode. An empty chat keeps the greeting, project buttons and composer together. Type `/` in the empty composer to pick an editable prompt template. The composer grows with the draft. Stop is available beside the send button while the model is working.

The transcript shows model reasoning, tool actions, and context compaction in separate expandable rows. **Thinking…** starts when the provider sends reasoning and rotates through short labels on longer phases. The response shows **Preparing response…** while waiting for the provider. During an action, the row shows what is running. Completed actions are grouped into summaries such as **Read files, edited files, ran checks**. Expand a row to see its timing, calls, and results. Reasoning text depends on what the selected provider exposes. [OpenAI reasoning summaries](https://developers.openai.com/api/docs/guides/reasoning?api-mode=responses) · [Claude thinking](https://platform.claude.com/docs/en/build-with-claude/thinking)

While the agent is working, send a message to queue it for the next turn. **Send now** passes the first queued message to the active agent. It interrupts model streaming or waits for the current tool action to finish, then applies the follow-up with the completed tool results in context. Outstanding tools from the previous request are skipped. The queue stays available if you stop a response or reopen a conversation. A question from the agent pauses automatic delivery until you answer. Edit and remove messages from the queue above the composer.

Start a tool-enabled turn with `/background <task>` to let AnnaCode work while you are away. Queued turns that start in an inactive chat also use this mode. The agent states its working assumption, can read project files and saves drafts in the chat’s artifacts. Before a consequential action it asks for your decision in the original chat. You can reopen the question, keep the draft or authorize the next step. On macOS a separate worker continues after you quit the app. Reopen the original chat to see its result or answer its question. If the worker itself stops unexpectedly, the chat shows the interruption.


Finished answers include **Copy response** and **Repeat request**. Repeat sends the associated prompt and its attachments again using the current conversation and model. GFM tables use lightweight row separators, preserve numeric alignment and highlight rows whose cells are all bold. **Copy table** puts tab-separated values on the clipboard.

Use **+ → Attach files…** in Chat or Code to add up to four files to a message, with or without a project. UTF-8 files include source code, Markdown, CSV and JSON. PNG, JPEG and WebP need a vision-capable model. PDF needs a supported OpenAI or Anthropic model. Text files can be up to 128 KiB and images and PDFs up to 4 MiB each. Draft chips let you remove a file before sending. The app keeps the attachment copy in the local conversation until you delete the conversation. The first successful turn can get a short, descriptive title from the selected model. A title you choose from the chat menu takes priority.

Use the ghost button in a new chat or Cmd+Shift+I / Ctrl+Shift+I to open Incognito. It keeps the conversation and draft in memory until you close it and leaves them out of history and search. Incognito supports text and local dictation in a separate chat without project tools, skills or MCP. Requests still go to the selected model and follow its provider's data policy.

## Context in long conversations

AnnaCode compacts older conversation context automatically when the estimated request exceeds 75% of the model's configured context window. Set the limit in **Models & API keys**, or apply an available limit reported by the model server. The fallback estimate is 8,192 tokens.

The selected model summarizes the earlier goal, decisions, tool findings and unfinished work in a separate request. The active user request and recent conversation stay available alongside the handoff. Expand **Context compacted** in the turn trace to see the summary, the number of messages covered in that step and the estimated token counts. The original conversation still opens in full. If the summary request fails, the agent continues with its previous context. Incognito keeps both the conversation and the handoff in memory.

## Model budgets

Put `/budget 8` on the first line of a task to allow up to eight model requests. Put the task on the next line. Use `/budget 8 120s` to also set a 120-second window for starting model requests. Use a positive whole number of requests and 1–86400 seconds. Without a budget, work can continue past 96 requests. Repeated identical batches with unchanged results can pause a turn. Stop cancels active work. Long runs may incur additional provider charges.

The budget covers the main agent, subagents, independent review and context summaries within the same turn. When time runs out, requests and tool work already underway can finish. At a budget pause, conversation history retains the task and recorded tool results. Continue with a new message and add a new budget if needed.

## Workspace settings

Open **Settings** from the account menu or press Cmd+, / Ctrl+,. Search for appearance, model connections, dictation and keyboard shortcuts. Under **Appearance**, choose Anna (default), Paper (warm) or Slate (cool). Keep your preferred light, dark or system mode. Choose **Match scheme** to use the built-in accent or pick a separate accent. If you previously used Aqua, choose Blue to keep a blue accent across all three schemes.

**Appearance → Chat font** changes messages and the composer. Appearance also controls the interface font, transcript width, contrast, theme and reduced motion. Update your local display name under **Profile**.

Use **Usage** to filter recorded requests by model and session type, compare daily or weekly totals and inspect reported token counts.

Use **Assistant** to set instructions, a writing profile for drafts in your voice, and workspace memory notes. Import adds Markdown or plain text to the editable notes. Enable **Use workspace memory** to include the notes when sending a regular chat or code request to your chosen model. Send a separate message such as “Remember: keep my work emails brief” to save a preference for work emails, personal emails, or work messages. The preference is used for matching drafts. A request to change one draft applies to that draft. You can edit all three scopes in **Settings → Assistant**. Incognito starts without shared instructions, writing preferences, or memory. Use the chat menu to assign a project directly or to create, move to, or leave a sidebar group.

## Check a multi-file audit

Give Code the exact project-relative paths when files share a name. For example, send `Reconcile east/orders.csv and east/payments.csv and report each differing order once, with the original units.` For a second folder, include both full paths again. Plain requests allow the agent to choose its tools. Use `/parallel` with one assignment per line to request separate workers.

In a recognized multi-source audit, the reviewer checks the current files. A file with the same name elsewhere cannot satisfy an explicit path. On macOS, if a file in the primary evidence changes during review, the result requires another check, including for Git-ignored logs. A review can still miss a numerical error. Inspect the original rows for important decisions.

If review stops at the output limit, check the last completed step and the remaining budget. Allow more output if your provider supports it and send `/resume` in the same session. Avoid starting a second copy of the task. [Read the recovery measurements](../test/session-recovery/steady.md).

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

## Long conversations and visuals

In long sessions AnnaCode displays the newest turns first. Scroll toward the top or select **Show earlier messages** to load earlier turns. Switch back to a session to return to the passage you were reading.

Select a diagram node to highlight its connections. Use **Fit diagram** to reset the zoom. Tall diagrams may still need scrolling. For a chart, use **Inspect point** to compare values, and **Data** to read the underlying numbers. Standalone graphics use the AnnaCode palette and may differ from a custom accent in the app.

## Resume Code work

After a restart, open the same project and session, then send `/resume`. If you change the goal to “Report only”, Code can read requested evidence without editing files or running the suite again. “Fix it and rerun the full suite” keeps the original check and file restrictions. A saved CI status describes the earlier run. Check the command and exit status in the activity trace for the current result.

For short local questions Code can limit the tools shown to the model. If an argument is invalid, Code can show the relevant schema, ask for a corrected call and change approach on repeated errors. Corrections count toward the request budget. A tool still needs its usual permissions. If an external write has an unknown outcome, check the destination before retrying.

When a saved interactive Code task times out before the first model event, AnnaCode can wait and retry within the available request or time budget. Without an explicit budget, retries are limited. After a dropped stream the recovery step can read files and saved results. It cannot run commands. You can stop the wait. If work pauses, reopen the same project and session and send `/resume`.

To review a failure without changing the project, ask for a report only. To change the code, specify which files may change and ask for the full suite. Check the command and its result in the activity trace. A saved CI identifier describes an earlier observation. Check the current revision in CI before relying on it.

If a connector loses the reply to a file write, the destination may already contain the change. Ask Code to check the interrupted save. Review the exact destination and approve the connector read if appropriate. A local file with the same name cannot establish what was saved remotely. If you decline access or the read cannot confirm the result, the write stays on hold.

For a connector with conditional writes, a changed revision and matching submitted fields are required for automatic verification. Review the stored content before releasing the hold.

Open **Your library** for recent sessions, projects and artifacts in either mode. Open **Explore** in Chat or **Plugins** in Code to browse connectors, install a package from GitHub or choose a local package.

Switch models on the same server to continue a saved Code task. Before sending the task to a different server, AnnaCode asks for one-time permission even in Bypass mode. Check the first response for the model identifier reported by the server, when available.

Code keeps the requested outcomes during recovery. If repeated reads stop producing new information, AnnaCode limits retries and redirects the agent to the next unresolved step. It can refresh a stale MCP tool listing without automatically repeating a write.

## Check library documentation

In Code, attach a project and enable Context7 in Plugins. Ask a focused question such as “Check the React 19 documentation for when useEffect runs cleanup after dependencies change. Include the source.” You can leave out the connector name. AnnaCode offers the installed connector to the model and checks the selected library ID against the current search results.

To limit the lookup, ask to use only Context7. If it is disabled or you decline access, AnnaCode stops that lookup. A documentation question never installs a connector automatically. Check the cited page before relying on version-specific behavior. A current reference may omit the release number.

## Check a dependency before editing

Connect Context7 in **Plugins**. Open a Code project that pins a library version. For example, in the Naval example from Click 8.1.8 with a local test, ask

> Check the Click 8.1.8 documentation for the option that shows the default speed in help. Keep the default at 10. Edit only naval.py and run python3 -m pytest -q test_speed.py.

When AnnaCode can identify the dependency and version, it checks the reference before proposing the edit. Review the source and approve each requested action. If you decline the lookup or the pinned version changes, the task pauses. Unversioned documentation is flagged and still needs a local check.

If the app closes after an edit, reopen the same Code session and send `/resume`. AnnaCode checks the saved work and can reuse a successful Python test when the command, project and runner still match.

For a short question about one file, name it directly. Code checks the current file before accepting an answer. Providers may reuse parts of the prompt. Cache hits and reported costs depend on the provider.

## Skills and MCP

Open **Settings → Plugins** for installed items. Filter by type or status. Use the row menu for details, enablement and removal. Under **Skills**, hover or focus a row to select it for chat. **Find and add more plugins** opens the full directory.

Open **Plugins** from the sidebar for available services and starter skills. Select a template, edit the Markdown and save it as a personal skill. The directory shows installed items first. Select **Show all** for the full list.

### Follow skills and tools during a turn

The activity line identifies the MCP server while AnnaCode checks its tools or calls one. A skill badge shows the selected skill or the most recently loaded skill as the agent continues working. Expand the activity to review the individual steps and outcomes. When you scroll away from the live step, look above the composer. The Agents panel also shows the current tool for each active helper.

### Install from public GitHub repositories

Open **Plugins → Add → Install from GitHub**. Enter a search term, `owner/repository`, or a GitHub link to a repository, directory or manifest. You can also ask in an idle chat without a project. Try `install skill frontend-design from GitHub` or `install https://github.com/anthropics/skills/tree/main/skills/frontend-design`. Known names such as `connect Context7` open the built-in connector directly.

Name searches send the short search term to GitHub and display public repositories sorted by stars. Check the owner and follow the commit link to review the source. Stars do not verify a publisher. If several manifests match, select one. Nothing is installed until you confirm. Installation applies across AnnaCode projects and does not require GitHub connector credentials.

- **Skills** use `SKILL.md`. **Install and enable** includes the files in its directory. Review the instructions first.
- **Plugins** use `.claude-plugin/plugin.json`. AnnaCode installs them disabled for review. The directory limit for skills and plugins is 100 files and 15 MB. Links and submodules are unsupported.
- **MCP** supports registry-style `server.json` and `.mcp.json` or `mcp.json` configuration files. For a single plain HTTPS endpoint, **Connect** requests the tool list before enabling it. General configurations stay disabled until reviewed. Servers requiring extra arguments or credentials may need manual setup.
- **Local npm servers** need Node.js and npx on your PATH. AnnaCode checks that the scoped npm package metadata matches the declared MCP name and repository. Check the exact version and command before choosing **Run and connect**. This executes third-party code with your user permissions. AnnaCode does not build arbitrary repositories or run commands copied from a README.

To remove an installed package, open **Settings → Plugins** and use its row menu.

### Connect a service

In **Plugins → Connectors**, search for a service, select its row and review the destination. AnnaCode checks the server’s tool list before enabling it. Turn off any tools you don’t want available to the agent. Use **Refresh tools** to check the connection again.

- For a first test, choose **DeepWiki** under **Available connectors**. Ask “Use DeepWiki to show the documentation structure of facebook/react.” OpenAI Docs and Cloudflare Docs also work without an account. Queries go to the selected service.
- **Canva**, **Linear** and **Notion** open your browser for authorization. Canva and Linear request read access. Review the permissions offered by Notion before granting access. Your workspace may restrict third-party clients. Return to AnnaCode after signing in.
- **GitHub** uses a personal access token and requests read-only repository, issue and pull request tools. Limit the token to the repositories you need.
- **GitLab** accepts an HTTPS origin such as `https://gitlab.com`. Confirm that your instance supports MCP and the token has MCP Tool Execute and the required resource permissions.
- **Figma** uses the desktop MCP server. Enable it in Dev Mode and leave Figma running.
- **Slack** requires a Slack MCP user token issued for a registered app permitted by your workspace.

AnnaCode keeps connection settings in macOS Keychain. When the provider issues a refresh token, AnnaCode renews expiring OAuth credentials on connection. **Disconnect** removes the local connection and its Keychain entry. Revoke provider-side access separately in your account settings. To switch accounts, disconnect and reconnect.

### Install or link a package

Open **Plugins → Add → Create skill** to create a skill. Enter a name, describe when it should be used and write the instructions in Markdown. Select **Save skill**, then switch between the preview and the source to check the result.

Open **Plugins → Connectors** to inspect a server and choose which tools to allow. If a chat suggests a disabled connector, choose **Review connector** to inspect its settings or **Dismiss** to continue without it.

In **Plugins → Add**, choose how to bring in a package.

- **Install plugin or skill…** copies a Markdown skill, ZIP or ZIP-based `.skill` into AnnaCode. An archive should contain `SKILL.md` or `.claude-plugin/plugin.json` at the root or inside one enclosing folder. Include referenced files in the archive. A single Markdown import copies only that file. Archives allow up to 16 MB compressed, 32 MB expanded and 1,024 entries. Links are rejected.
- **Import MCP configuration…** reads a JSON file containing a server map or an `mcpServers` object with up to 16 servers. On macOS, press Cmd+Shift+Period in the file picker to show hidden files. Use a dedicated configuration file. AnnaCode stores the server map in macOS Keychain, including headers, arguments and environment variables. This also covers declared MCP settings in installed plugin archives. Installation stops if Keychain refuses the write. Uninstall removes the Keychain entry. Server names and permissions remain local. The original file, linked directories and unrelated files in an archive stay outside Keychain. Protect those separately. Local servers need the command and dependencies already installed. Use absolute paths for external scripts.
- **Link plugin or skill folder…** reads the original directory in place. Keep that folder available. Removing a link leaves the folder untouched.

For example, a local HTTP server that is already running might have this configuration.

```json
{"mcpServers":{"notes":{"type":"http","url":"http://127.0.0.1:8080/mcp"}}}
```

Review the package before choosing **Enable package**. Inspect the server in **Connectors** to see the actual tools. A logo reflects the configured name and does not verify the provider. To delete an installed copy, open **All → Your plugins → Show all** if needed, then choose **Uninstall…** from the package menu. The source file stays on disk.

**Use skill** selects the skill in the current session. A model with tool calling can also discover and read enabled skills during a task. The composer shows the selected skill and lets you clear it.

A skill can declare when to load its instructions in the YAML frontmatter.

```yaml
harness_workflow:
  phase: assembly
  formats: [xlsx]
```

`research` is the default and is available immediately. `assembly` requires the relevant data or source material. `after_outline` requires ordered section headings. Both staged phases require a result format and use the route returned by `route_result`. The chat trace shows the chosen phase and a preparation call before `read_skill`. The route discloses `prepare_skill` for assembly or `prepare_document_outline` for headings. An enabled matching skill takes precedence over the built-in guide. Explicit selection takes precedence among matching skills.

Desktop includes assembly guides for XLSX and PPTX and an outline guide for new DOCX files. The DOCX writer inserts the prepared headings and fills them with the section bodies supplied by the model. XLSX and PPTX exports require an editor or an approved workspace workflow capable of writing the format.

The package can declare MCP servers in `.mcp.json` or the manifest's `mcpServers` entry. Supported transports are stdio and Streamable HTTP. AnnaCode shows the destination when it requests permission to connect, then shows the tool and arguments before a call. Connections last for the turn. Disabling a package closes its active extension connections and removes its skills and servers from future turns. [MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [Claude Code manifest](https://code.claude.com/docs/en/plugins/manifest-reference)

In Code, attach the root of a Git repository with at least one commit. Before the first request, check **Use Git worktree** above the composer. Sending creates a separate checkout and a local session branch from the project’s committed HEAD. Click the branch above the composer to view local changes. For new worktrees, purple **Open** means the session is at the starting commit or its tip is outside the original local branch. Green **Merged** means the tip changed since creation and is reachable from that branch. These indicators describe committed history only. Uncommitted edits can still exist, and squash merges may appear open. Refresh Git changes after an external merge. A neutral branch has no confirmed comparison target. Worktree creation errors leave the draft available for retry. The toolbar also offers **Create Git worktree** to prepare the checkout before sending. Existing sessions with detached HEAD show the current commit. Local uncommitted changes stay in the original folder. Changes and previews use the session checkout, while project memory is shared.

To set a Code session aside, choose **Archive session** from its menu. Open **Archived sessions** in the Code sidebar to read it or choose **Restore session** to continue. The Git worktree, staged and unstaged changes, and untracked files stay on disk. Any queued messages stay paused until you resume them.

To run a local agent, put `{"name":"demo-review"}` in `.claude-plugin/plugin.json` and add a definition such as `agents/report.md`:

```markdown
---
name: report
description: Verify project evidence
tools: [Read]
model: inherit
---
Read evidence.txt and report its exact contents.
```

Import and enable the package, attach a project, and expand **Plugins → demo-review**. Choose **Use agent**, then send the task in the composer. The agent uses the current model, its definition, and the task. Its file access is read-only within the current workspace. Use `tools: []` for text-only tasks. The trace shows the run and its report. Clear the agent chip to return to the usual assistant.

## Follow a team in Agents

In Code, open **Workspace panels → Agents**. To try it in a project, paste this message and send it as one turn. Use **Shift + Enter** to add lines.

```text
/parallel
Find where the login form submits credentials
Trace how the session expires
Identify missing tests for session renewal
```

Open **Run tasks in parallel** for a reminder. Each line starts an independent task. Use an Explorer to inspect files. For an edit in Build mode, start a line with `editor:`, for example `editor: Add a regression test for session expiry`. Review the patch before applying it.

![Agents with sample tasks and metrics](images/0.1.16/anna-agents-light.webp)

**Running** shows work in progress. Expand a row to inspect tool calls or stop one agent. Open **Finished** to distinguish successful reports from errors and stopped runs. The count above the composer tracks successful tasks in the current group. A row’s tool count measures completed calls within that task. A dash means a metric was unavailable.

Choose **Settings → Appearance → Agent row size**. Compact is the default. Standard and Large give the mascot, labels and rows more room without changing chat text size.

![Parallel command example](images/0.1.16/parallel.webp)

### Send a correction while work continues

With Enter to send enabled on Mac, press **Enter** to queue the next turn. For a correction to the running task, use **⌘ + Enter** when the composer offers it. Earlier queued messages stay in order. With Enter to send disabled, use **⌘ + Enter** to queue, then choose **Send now** if available.

### Review delegated changes

Built-in Explorers investigate with read-only tools, including in Plan mode. In Build mode, attach a Git repository root with a commit and ask the model to delegate independent edits in one batch. Each Editor starts from the same committed HEAD in a separate temporary worktree and can modify existing text files. Consecutive delegation calls run concurrently, without a fixed per-turn count. Subagents can make multiple requests and tool calls until they finish, encounter a repeated loop, or reach a shared user budget. Each compacts its own context. The trace shows each job and its report as it arrives. The parent receives the results in call order once the batch finishes.

Open **Review patch** in a subagent trace or choose its patch from **Changes** in the top toolbar. The right panel shows the Git diff and the files you can apply. Acceptance writes the selected files' changes to the project working tree. Git rejects the entire selection if any patch conflicts. Staged changes stay staged. The app saves the review in the conversation and removes the temporary checkout after the subagent exits. Changes outside committed HEAD stay in the original working tree.


A browser adapter can expose a public `render` operation through `harnessCapabilities.browser_tools`. For a page card, return `action_url`, `final_url` and an optional `title` in the structured result. Both URLs must satisfy the approved route. A PNG image content block up to 2 MiB in base64 is shown as a screenshot. The activity trace shows when the approved browser call ran. Click a page card to reopen its preview beside the chat, switch between captured pages, or open the live page in the system browser.

For a native macOS window, install an app-specific MCP adapter and declare its tools in the server’s `harnessCapabilities`. For example, a read-only adapter for Notes can declare the following profile.

```json
{
  "kind": "native_app",
  "aliases": ["Notes"],
  "operations": ["read"],
  "native_tools": { "read_window": "read" }
}
```

The server implements the named tool and handles macOS permissions. AnnaCode discovers the tools for the selected operation and returns any MCP initialization instructions with their schemas. The model can request an action after receiving that result. The approval inside the chat shows the adapter, tool and arguments.

For file connectors, `harnessCapabilities.file_write` can bind an existing MCP writer to its destination argument. For example, `{"tool":"store_file","destination_arg":"path"}` identifies a writer that takes a string path. Include `write` in the connector’s operations when the connection supports writing. AnnaCode checks the discovered schema and the exact path against the selected route before requesting approval. A read-only connection can use the same binding to keep the writer out of discovery. Attaching a copy from another environment leaves its original untouched.

### Conditional writes

For a connector with **conditional writes**, add `"revision_arg":"if_match"` alongside the read-back binding below. Its reader must return a nonempty string in `structuredContent.revision`. For conditional text saves, the approval includes a second call to the same reader with the original arguments. To confirm the save, the reader must return a different revision and every submitted payload field under its original name with its exact value. Any returned path or destination must match. A conflicting response, an error, a missing field or a failed read leaves the outcome unconfirmed. Inspect the destination before retrying. Its writer must expose the named string argument and atomically reject outdated versions, returning `structuredContent.conflict: true` without modifying the file. AnnaCode requires a read of the exact destination in the current turn, attaches that revision to the approval and blocks a second write after a conflict. Compare the updated original with your draft before requesting a new save. Connectors without this contract do not gain server-side conflict protection.

In the development build, **File changed. Save rejected** identifies a confirmed conflict, including an MCP error response with the structured conflict flag. For a text writer using the `text` argument, expand **Your draft** and choose **Copy draft**. The conversation keeps this text with its local activity history. Ask AnnaCode to read the latest version, compare both versions and show a merged draft. Review that draft before requesting a save in a new turn. If the operation outcome is unknown, check the destination first. A timeout alone cannot tell you whether the write took effect.

In the project editor, **Check again** refreshes a conflicting file without discarding the draft. In long conversations, **Show earlier messages** reveals older turns in batches. The conversation rail still jumps directly to earlier prompts.

For read-back after an uncertain write, add `"read_back":{"tool":"read_file","target_arg":"path"}` inside `file_write` and include `read` in the connector’s operations. AnnaCode temporarily restricts the affected destination to that reader. A public HTTPS destination can also use the built-in reader for the exact URL. Review what the read returned, then enter `/resolve-source <exact target>` to close the target hold. Any later write still uses the normal approval checks.

For binary copies, add `"base64_arg":"data"` to the binding, using the actual name of the writer’s string payload field. AnnaCode exposes an `attachment_id` to the model and resolves that ID against the chat’s saved attachments. After approval, the connector receives the original bytes encoded as standard base64. After writing, the connector must reopen the destination and return MCP `structuredContent` with the exact `destination` string, the integer `bytes` count, and the hex `sha256` of the bytes read back. AnnaCode compares all three to the requested transfer. A missing or mismatched receipt leaves the write unresolved and blocks another attempt in the same turn.

## Voice dictation

Click the microphone beside Send. On first use, AnnaCode downloads the selected model and macOS requests microphone permission. Speak for up to two minutes. Words can change while you speak. Click the microphone again to keep a draft or press Escape to discard the recording. Sending during dictation waits for the final words. If only a partial transcript survives, review it in the draft and send it yourself.

Choose **Settings → Composer → Dictation engine** for messages and replies to selected text.

- [Whisper Small](https://github.com/ggml-org/whisper.cpp/tree/master/models) (190 MB) remains the default. Check technical terms before sending, especially when switching languages.
- [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) (Preview) downloads about 35 MB for a fixed language or 39 MB with automatic detection. Auto chooses a primary language for the recording. When it detects Russian, it also considers English spellings for technical words. Review names and abbreviations before sending. If Latin letters appear in Russian names, try the fixed Russian setting. You can switch back to Whisper at any time.

Recognition runs locally. Audio stays in memory during processing. TinyASR uses the current project label and attached file names as temporary vocabulary hints outside Incognito. An attachment name such as `winter-harvest.md` can suggest both words together or separately. File contents and chat history are excluded. Downloaded models stay on disk. TinyASR keeps model weights in memory for about a minute after use. Each recording gets a new decoder and vocabulary.

Enter sends messages by default and Shift+Enter adds a line. Open **Settings → Composer** to switch to Cmd or Ctrl with Enter for sending, or set the dictation language to automatic, Russian, or English.

## Plan and decisions

Choose **Bypass permissions** under the composer to approve enabled foreground tools automatically in that conversation. On macOS, a request to open a local folder can use Finder directly. System permissions and connector availability still apply.

A `/background` turn can continue after the app quits. If the worker dies after saving a draft, its replacement verifies the file before continuing. A completed answer or pending question appears once in the originating chat. Automatic recovery stops when the last operation could have produced an unverified external effect.

Turn on **Plan** in a Code session to explore a task with read-only tools. With a project attached, the agent can inspect files. Turn Plan off when you want it to implement changes under the normal approval rules.

A tool-capable model can pause a project task or a Plan turn to ask a question. The question and its options survive a restart. Focus the question and press a letter or number to select an answer. The last letter focuses **Something else**. Its microphone puts text in that field and leaves your main draft alone. Review your answer, then choose **Send** or **Next**. When the model can cite a preference from your messages, the composer can show a suggested reply. Press Tab or **Use suggestion** to insert an editable draft. The agent continues with the message you send. Resolve the question at the original model endpoint before switching endpoints in that session.

### macOS updates

Open **Settings → Updates** to check manually. AnnaCode also checks at startup and periodically while open. When a new version is available, choose **Download and install**, then **Restart AnnaCode** when your chats have finished. Install the updater-enabled preview from the DMG once if your current copy predates this setting. Copy the app to a writable Applications folder before updating.

Release maintainers build the DMG and signed macOS updater archive together:

```sh
ANNACODE_SIGN_UPDATE=1 npm run desktop:dmg:local
```

Set `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` through the release environment. The private key must match the public key in `src-tauri/tauri.conf.json`. Keep an encrypted backup outside the repository. This Mac stores the encrypted key at `~/Library/Application Support/AnnaCode Release/updater.key` and its password in Keychain under `dev.annacode.release.updater`.

Upload the DMG, checksum, and signed `.app.tar.gz` archive to the GitHub release for the same version. Generate the manifest with `node scripts/macos-update-manifest.mjs /path/to/AnnaCode.app.tar.gz > updates/macos.json`, verify the public archive URL, then push the manifest to `main`. This makes the version available to installed copies, including for GitHub prereleases. Updater signatures protect the package and version; Apple signing and notarization are separate release steps.

## Task check

In **Settings → Assistant**, enable **Check completed Code tasks**. Try this in a Git workspace with an npm test script.

```text
Fix the empty search state and run the test suite.
Allowed files: src/search/**, tests/search/**
Required check: npm test
```

[Blastcheck audit-core](../ui/vendor/blastcheck/SOURCE.md) compares the turn's before and after snapshots and checks recorded commands. Use one exact command per line. A new edit recorded after a check makes the previous run stale. A partial snapshot, missing scope or unknown requirement leaves the result unverified. A local test cannot certify remote CI. Inspect the provider's pipeline for the requested commit separately.

Expand **Task check** to review evidence, open a changed file or draft a follow-up. Read the draft before sending it. The report describes the completed turn and does not monitor later changes. Git-ignored paths are excluded. Limits are 6,000 paths, 8 MiB per file, 96 MiB of file contents and 250 reported changes. Private, Plan and chat-only turns skip these snapshots.

## GEPA and HALO

In **Settings → Experiments**, inspect the demonstration or a previous run. The example uses an intentionally flawed instruction as the baseline. Its score measures nine [synthetic holdouts](../evals/goal-retention/cases.jsonl) about revision changes and CI. It does not measure overall coding ability.

1. Save an OpenRouter key in model settings. Choose **Repeat test on Luna**. The Apple Silicon preview bundles Python, [GEPA](https://github.com/gepa-ai/gepa) and [HALO](https://github.com/context-labs/HALO).
2. Review what will be sent. Synthetic scenarios are the default. In a Code workspace with recorded events, optionally preview up to 40 event categories from this chat. Only those categories in sequence are included from chat. Text, command arguments, output, identifiers and filenames are excluded.
3. **Start paid run** sends data to GPT-6 Luna through OpenRouter. The local meter allows up to 96 requests of up to 2,500 output tokens each. Input lengths and rates vary. There is no fixed dollar cap. Closing Settings leaves the run in progress. Failed requests may incur charges. The report shows a total only when the provider supplies cost for every request.
4. HALO reviews traces. GEPA uses the analysis while optimizing an instruction on development cases. The Code runner then compares both instructions on the same nine held-out cases. Expand the comparison to review individual answers, errors and the proposed text. Run history lists the 20 most recent reports.
5. Only a new candidate from the latest run that matches every expected answer is eligible. Review it carefully before applying. It affects future requests in this Code chat for its current workspace. **Restore previous** restores a prior instruction. **Use default instruction** clears the override and its rollback history. Deleting the chat clears its override.

Reports and logs are stored under the app data directory in `optimization/runs`. They can include synthetic prompts, anonymous categories and model responses. Removing a chat does not delete these independent reports.

### Verify a saved interactive design

In the Design editor, select **Verify render** for a saved interactive app. AnnaCode opens the file again, compares its SHA-256 with the editor version, renders it in a fresh macOS webview and checks the file again. Expand the result to see the revision, time, hash and render evidence. This checks that the saved page renders content. It cannot confirm visual quality or button behavior.

Pending edits mark the previous result **Outdated**. Send edits to chat and wait for the updated app before running another check. If the file changed on disk, expand the failed check and select **Reload saved file**. Each design keeps its last 40 checks locally.

## Session usage and questions

Click the ring beside the model in Code to inspect the focused session. The estimate describes the latest request. Output tokens sum the turns that reported them. Tool counts include recorded subagent calls. Agents shows **Unavailable** when usage is absent and **Partial** with the reporting fraction when only some agents reported it.

Menus stay in English. In conversation, prompts follow the user's language. Local question controls use language hints from the conversation and fall back to English. Choose an option or type an answer, then confirm with **Next** or **Send** (⌘ Return on Mac). The close button defers the question. **Skip** permits a reversible default only when offered. **Show steps** opens the corresponding turn.

### Project memory review

Open **Project settings → Memory**. A completed conversation can produce suggestions. Check the original conversation, compare any proposed change with the current note, edit the wording and choose **Save locally** or **Reject**. Suggestions are excluded from model context until saved. Existing saved notes remain available.

[Optional shared memory](../memory-service/README.md) requires a private server and a per-user configuration. Use **New fact** or copy a local note, check the audience, provide a source and confirm. In a linked project try `/recall Reporting`. Matching evidence can go to the selected model provider. **Hide from chat** affects only you. **Revoke** removes the published record for future retrieval. Earlier replies and local copies remain.

For code-dependent evidence choose **Use clean HEAD** before publishing. Changes to tracked files or a different commit exclude that evidence locally. To resolve **Needs review**, check the original source and choose **Verify** or **Replace**. Use **Archive** to retire a record and **Restore** to confirm it again. [Upgrade the private service](../memory-service/README.md#evidence-review-in-0122) for review history, event processing and optional age limits.

### Optional app statistics

In **Settings → Privacy**, enable **App statistics** to count foreground turns by mode and outcome. Open **Local counts** to see the totals. Counts exclude incognito and background runs. Turning statistics off clears the local totals. This feature starts off. Local-only builds never send these counts. Builds with sharing support explicitly identify the destination and request separate consent. The counters exclude message text, file paths, commands, account identifiers and model names.

## Code task contracts

Give Code a concrete outcome and list the checks that would prove it. For example, in a Python project with an existing parser test, send these three lines together.

~~~text
Reject an empty identifier without changing valid input.
Edit only src/parser.py
Run `python3 -m pytest tests/test_parser.py`
~~~

Use a standalone `Edit only` line with comma-separated relative file names. Code checks direct text replacements before editing and compares the review snapshot at delivery with the starting state, including across `/resume`. A separate process can still change files. Review any unexpected changes yourself. AnnaCode never rolls them back automatically.

For a supported check, put the command in backticks on its own Run line, or write “Run exactly python3 -m pytest tests/test_parser.py via run_check”. A different passing command cannot satisfy this check. Edits invalidate previous results. A resumed task can require another run when no valid receipt survives. These checks do not grant permission to execute commands.

The contract keeps a short goal, up to eight criteria and eight simple commands. It does not interpret arbitrary shell quoting, pipelines or every natural-language restriction. Describe expected output and recovery behavior explicitly for review. During repetitive work, Code prompts the agent to change approach and can pause for a blocker. Read the missing checks before resuming.

## Partial web results

For a request such as “Find examples of learning dashboards with practice exercises”, AnnaCode can return a partial selection when only some pages open. If a draft repeatedly mixes cited examples with unsupported prose, AnnaCode can submit the separately cited lines for another evidence check. Only supported results are shown as findings. When that fails, you may see links to pages the reader opened, marked as unverified leads. A link alone does not establish that the product matches your request.

When comparing pages, AnnaCode checks whether the answer cites each readable page. If a requested page cannot be read, the answer can still include verified findings from the others with a notice about missing coverage. A retry uses the passages already opened. If the revision fails, Chat can retain individually supported claims and their citations from the same task. A dated observation can be useful even if the current value is unknown.

Requests for a complete list still need coverage of the full list. A search quota or a page denying anonymous access does not prove that no results exist.

When the saved trace includes web errors, Markdown export includes a short **Web diagnostics** section. It counts failed and skipped search attempts, page reads, access denials and citation issues. These counters do not include queries, page contents, rejected drafts or URLs. The conversation itself may still contain private information. Review it before sharing.

## Verify a fix against an older commit

When a failure is tied to a specific commit, name it in your request. For example, “The probe failed on abc1234. Repeat the probe and return a new SHA.” Code checks whether the current commit descends from the failing commit. A fix that was already present when you opened the session can qualify. If you explicitly ask for a new commit, Code still expects the revision to change during the task.

For the supported Docker AOF fault probe, Code can retain a successful run separately from later commands such as `git status`. The workflow uses a fresh Go build, an isolated binary directory and a new run directory under `.agent-harness`. Code checks the binary hash, the runner output and the JSON report, including whether acknowledgement was withheld during the write error and the control request succeeded after recovery.

On `/resume`, Code checks the working copy, commit, report and binary again before passing the result to independent review. Old sessions without this evidence may need a fresh run. Other custom runners may require manual verification.
