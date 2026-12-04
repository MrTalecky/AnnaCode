# AnnieCode

Desktop workspace for a coding agent with interchangeable model providers. The [macOS 1.0 roadmap](MACOS-V1-ROADMAP.md) tracks feature parity, model behavior and release checks. [PRD](PRD-V1.md) · [Prompt audit](PROMPT-AUDIT.md) · [Contributing](CONTRIBUTING.md)

## Run on macOS

Install Rust, Node.js 22.12 or newer, Xcode Command Line Tools, CMake and Git. Start Ollama with a tool-capable model, or start the local server in LM Studio. In the app, enter the server's base URL including `/v1` and the model ID exposed by that server.

```sh
npm ci
CMAKE_POLICY_VERSION_MINIMUM=3.5 MACOSX_DEPLOYMENT_TARGET=11.0 APPLE_SIGNING_IDENTITY=- npm run desktop
```

Ask the agent to read an existing file, propose a small change, and run a test. Review each permission card. The Changes dialog shows the working tree relative to Git HEAD, including pre-existing changes. Expand the gray activity row during or after a turn to see model requests, tool calls, approval decisions and timing. Open a tool in the trace to inspect its arguments and result.

For repeated local builds that use saved API keys, run `CMAKE_POLICY_VERSION_MINIMUM=3.5 MACOSX_DEPLOYMENT_TARGET=11.0 npm run desktop:dmg:local`. With exactly one valid Apple Development identity, this command signs each build with that identity. Use `security find-identity -v -p codesigning` and set `APPLE_SIGNING_IDENTITY` to choose an identity explicitly. With several identities or none, the default is ad hoc. macOS may ask once when you first use a key saved by an earlier build. Choose **Always Allow** on the macOS prompt after verifying the app to remember approval for that key. [Apple code signing requirements](https://developer.apple.com/documentation/technotes/tn3127-inside-code-signing-requirements/)

## Model connections

Open **Model settings** to choose Ollama, LM Studio, an OpenAI-compatible endpoint, OpenAI or Anthropic. Official cloud presets use their fixed API addresses. **Save key** stores the key in macOS Keychain. An OpenAI-compatible endpoint can use an optional Bearer key scoped to its exact API address. Remote addresses with keys use HTTPS. Loopback addresses can use HTTP. Enter the model ID shown by your provider.

**Test connection** makes separate sample requests for streamed text and a tool call. If an OpenAI-compatible provider rejects the sample with `Model not found`, the test checks the model list at the same endpoint. It shows whether the configured ID is listed or reports the IDs returned by the provider. Use **Chat only** for a text model in a session with an attached project. The composer shows the selected provider and model.

Named local models can be defined in `model-profiles.yaml` in the app data directory. On macOS, that directory is `~/Library/Application Support/com.mrtalecky.agentharness/`. At startup, the app loads these profiles into **Model settings → Provider**. Profiles can set the context window, generation limit, sampling options and Qwen reasoning level. Use `apiKeyEnv` or the OMP alias `apiKey` with an environment variable name, or save the key in Keychain through Model settings. [Qwen request format](https://github.com/can1357/oh-my-pi/blob/main/docs/models.md)

Enter a context limit in Model settings or apply the value reported by the connection test. The test can read the active context window from Ollama and LM Studio or `context_length` from a compatible server's model list. The composer displays the selected value as a reference.

**Settings → Usage** shows the last limits reported by each model connection and the reset times supplied with that reading. The activity chart counts requests on this Mac over the last seven days. The tables show usage and reporting coverage by model or session. Refresh rereads the locally recorded data.

## Public web search

Public web search is available on a fresh install with a tool-capable model. Automatic search uses Exa MCP and can send the public query to Tavily once if Exa hits a limit, times out, or has a temporary error. Both use their free keyless access. A configured web-search MCP takes precedence in Automatic mode. In **Settings → Models & API keys → Web search**, choose Exa or Brave Search to pin a provider, or Off to disable public search. Brave uses an API key saved in macOS Keychain. Opening a known public page and checking current weather remain available with search off. Expand response activity to see each attempt, matching pages, and opened sources. [Exa MCP](https://exa.ai/mcp) · [Tavily keyless access](https://docs.tavily.com/documentation/keyless)

## Sidebar

- **Search** opens from either mode with Cmd+K or Ctrl+K. Search project names and paths, conversation titles and artifact names. Use the up and down arrows to select a result and Enter to open it. Alt with the left or right arrow switches result type.
- **Projects** shows saved folders in a grid. Filter by name or path, sort by name or recently opened, and pin projects to the top. Open a project to see its conversations, shared instructions, project memory, reference files and artifacts. **Show in Folder** opens the local folder in Finder or the system file manager.
- **Code** has its own sessions and model settings in Customize. Scheduled is the entry point for future automatic runs.
- **Artifacts** aggregates files from `.agent-harness/artifacts/` in your projects. Use the right pane to preview Word documents, spreadsheets (CSV and XLSX), Markdown, text, JSON, HTML, and supported images, audio and video. Result cards in conversations and the library have **Show in Folder**. The preview also offers **Open original**.
- **Plugins** manages installed local packages and standalone skills. Search by plugin, connector or skill name and filter by type and enabled status. Expand a row to inspect it or attach one of its skills. In Code, the same page is available from **Customize**. Under **Connectors**, expand a server and choose **Connect and inspect tools** to view its catalog, estimate the schema size, or disable individual tools.

In Code, choose **New project…** in the sidebar to create a folder and start its first chat. The menu next to each project lets you change its display name, edit its context, archive it, or remove it from the catalog. Restore archived projects from **Projects → Show archived**. Removing a project preserves its conversations, worktrees and files.

New conversations in Chat and Code can talk to the model immediately. To work with local files, choose an existing project or create a new one. Create project stores the folder in the app data directory under `projects/`. Create in… lets you pick a different location. The active project appears in the conversation header.

Use the title menu, three-dot button or right-click menu to rename a conversation, pin or unpin it, attach a project, create a project, or confirm deletion. The sidebar has collapsible pinned and recent groups and a title and project filter. The toolbar can hide the sidebar, navigate back or forward, or export the conversation to a local Markdown file. The transcript renders Markdown and offers a jump to the latest message.

Deleting a conversation removes its messages and draft. Its project and generated files remain available. The user menu at the bottom of the sidebar controls appearance and opens model settings.

## Browser on macOS

Use the globe in the chat or Code toolbar to open a live browser beside the conversation. Enter a web address, follow links, switch tabs and close individual tabs. Each live tab retains its navigation history during the app session. Browser cards from the agent keep their captured screenshots in the conversation. Choose **Open live page** to load the captured address in a new tab.

## Live preview in Code

Attach a project in **Code** and ask the agent to start its development server and check desktop and mobile. The approval inside the chat shows the executable, arguments, working directory, and local address. The command should serve HTTP on the selected `127.0.0.1` port. For Vite, one example is `npm run dev -- --host 127.0.0.1 --port 5173 --strictPort`.

**Live preview** opens on the right when the server responds. Switch between Desktop (1365 × 900) and Mobile (390 × 844), reload, open the URL in your browser, or inspect server logs. The server stays up across turns and when the pane is closed. **Stop server**, changing projects, deleting the session, or closing the app ends its process group.

**Check both sizes** and the agent's `inspect_preview` tool use an installed Chrome or Chromium in a temporary profile. The check reports HTTP status, rendered dimensions, horizontal overflow, and console errors. It saves PNG screenshots alongside other project artifacts. An image-capable model can optionally review those screenshots. The automated check blocks cross-origin HTTP requests, so it can render external assets differently. Use **Open preview in browser** if the project disallows embedding.

On macOS, click **Select element** and then click the part of the live page you want to discuss. The preview highlights the element and captures the visible area around it in the current page state. Review the image, add a comment, and choose **Send to agent**. The conversation receives the comment, PNG, CSS selector, page path, viewport, and visible element text. If a response is in progress, the comment joins the existing message queue. Choose a model that accepts images to send the screenshot.

To test a user journey, ask the agent to run a browser scenario on the live preview. For example, “Fill the checkout form with test data, submit it, and verify that the receipt appears on mobile.” The agent can discover visible controls, click or tap them, enter text, select an option, and assert visible text or the current route. Each run starts a fresh Chromium session scoped to the project's local preview server.

Expand the scenario in the activity trace to see which steps are running, passed, failed, or skipped. The browser stops at the first failed step. **View screenshot** opens the failure or final success image in the right pane. Ask the agent to capture every step when you need a full visual record.

When a scenario fails, the agent receives the failed steps and, with an image-capable model, observations from the failure screenshot. The agent can propose focused edits through the inline approval. After approved edits, AnnieCode reruns the original route, device, steps and expectations in a fresh browser. The trace groups the original failure and up to two retries, with the applied before/after snippets and screenshots on each attempt. Ask for verification only to disable automatic repair for a scenario.

Choose **Save scenario** in a Code trace to save its steps, fixture values, route and viewport in the project. Open **Projects → Saved scenarios** to run it directly or browse the history of runs. Each attempt keeps its step results and screenshot links. Saved reruns use the running project preview or start the previously approved server command in a temporary session. A copied scenario on a new machine can use an approved preview once to remember its local launch command. Definitions and run history live under the project's `.agent-harness/` directory.

## Project context and design

Open a project and add **Instructions**, **Manual memory**, or **Reference files**. Manual notes and instructions are maintained by the user. UTF-8 documents and PDFs with selectable text are copied as text into the local project store. The runtime selects bounded excerpts relevant to the current prompt. A tool-capable agent can read an imported document in full using its project reference name. Context applies to attached Chat and Code conversations, including Chat only. A model endpoint receives this context as part of the current request.

Use **Edit project → Additional folders → Add folder…** to link another directory on this Mac. Project chats can list and read its current files. Removing a link revokes that source of context. Code changes use the session’s primary worktree.

**Automatic memory** captures important decisions and concrete results after a project turn is saved. AnnieCode asks that turn's selected model to review a bounded excerpt without tools, and stores the returned notes locally with links to their source chats. Later project turns use the relevant notes. The project panel shows progress and lets you edit or remove individual entries, or pause reading and learning. Edits take precedence over future automatic updates. **Learn from past chats** uses the most recent project chat's model connection to review up to four project chats with up to three recent completed exchanges from each. Standalone and incognito chats do not contribute to any project's memory.

Open **Design** from Chat or Code, or select **New design** from a project. With a tool-capable model, approve saving an HTML artifact to get a card in the conversation. Open it for an isolated canvas, viewport presets, and presentation mode. A prototype can define CSS variables for **Tweaks**. Save them as local preview defaults, refine the prototype in chat, or use **Implement in Code** to prefill a new Code session with the artifact path and selected defaults. The original HTML file stays unchanged until an edit is approved.

The HTML canvas supports inline CSS and embedded raster images and runs without scripts or network access. Other document formats can be revealed or opened with their associated desktop app. Files generated by approved tooling can be shown in chat with the `present_artifact` tool after they are saved under `.agent-harness/artifacts/`.

## Word documents

Ask for an editable document to open a Docs draft next to the chat. The outline appears first, and the pane updates as the agent saves each section. The final save reopens the file and verifies that the saved sections match. Open **Edit document** to change the title, headings or section text in Markdown, then save. **Download Markdown** exports a portable copy.

Ask for a `.docx` to create a Word document with native titles, headings and paragraphs. Attach a DOCX and request a specific text change to save a revised copy with the document formatting. The result appears in the chat and opens in the right pane. The trace shows the chosen delivery format and the file write.

## New and incognito chats

Use Cmd+N or Ctrl+N to start a new conversation in the current mode. An empty chat keeps the greeting, project buttons and composer together. Type `/` in the empty composer to pick an editable prompt template. The composer grows with the draft. Stop is available beside the send button while the model is working.

The transcript shows model reasoning, tool actions, and context compaction in separate expandable rows. **Thinking…** starts when the provider sends reasoning and rotates through short labels on longer phases. The response shows **Preparing response…** while waiting for the provider. During an action, the row shows what is running. Completed actions are grouped into summaries such as **Read files, edited files, ran checks**. Expand a row to see its timing, calls, and results. Reasoning text depends on what the selected provider exposes. [OpenAI reasoning summaries](https://developers.openai.com/api/docs/guides/reasoning?api-mode=responses) · [Claude thinking](https://platform.claude.com/docs/en/build-with-claude/thinking)

While the agent is working, send a message to queue it for the next turn. **Send now** passes the first queued message to the active agent. It interrupts model streaming or waits for the current tool action to finish, then applies the follow-up with the completed tool results in context. Outstanding tools from the previous request are skipped. The queue stays available if you stop a response or reopen a conversation. A question from the agent pauses automatic delivery until you answer. Edit and remove messages from the queue above the composer.

Start a tool-enabled turn with `/background <task>` to let AnnieCode work while you are away. Queued turns that start in an inactive chat also use this mode. The agent states its working assumption, can read project files and saves drafts in the chat’s artifacts. Before a consequential action it asks for your decision in the original chat. You can reopen the question, keep the draft or authorize the next step. On macOS a separate worker continues after you quit the app. Reopen the original chat to see its result or answer its question. If the worker itself stops unexpectedly, the chat shows the interruption.


Finished answers include **Copy response** and **Repeat request**. Repeat sends the associated prompt and its attachments again using the current conversation and model. GFM tables use lightweight row separators, preserve numeric alignment and highlight rows whose cells are all bold. **Copy table** puts tab-separated values on the clipboard.

Use **+ → Attach files…** in Chat or Code to add up to four files to a message, with or without a project. UTF-8 files include source code, Markdown, CSV and JSON. PNG, JPEG and WebP need a vision-capable model. PDF needs a supported OpenAI or Anthropic model. Text files can be up to 128 KiB and images and PDFs up to 4 MiB each. Draft chips let you remove a file before sending. The app keeps the attachment copy in the local conversation until you delete the conversation. The first successful turn can get a short, descriptive title from the selected model. A title you choose from the chat menu takes priority.

Use the ghost button in a new chat or Cmd+Shift+I / Ctrl+Shift+I to open Incognito. It keeps the conversation and draft in memory until you close it and leaves them out of history and search. Incognito supports text and local dictation in a separate chat without project tools, skills or MCP. Requests still go to the selected model and follow its provider's data policy.

## Context in long conversations

AnnieCode compacts older conversation context automatically when the estimated request exceeds 75% of the model's configured context window. Set the limit in **Models & API keys**, or apply an available limit reported by the model server. The fallback estimate is 8,192 tokens.

The selected model summarizes the earlier goal, decisions, tool findings and unfinished work in a separate request. The active user request and recent conversation stay available alongside the handoff. Expand **Context compacted** in the turn trace to see the summary, the number of messages covered in that step and the estimated token counts. The original conversation still opens in full. If the summary request fails, the agent continues with its previous context. Incognito keeps both the conversation and the handoff in memory.

## Workspace settings

Open **Settings** from the account menu or press Cmd+, / Ctrl+,. Search for appearance, model connections, dictation and keyboard shortcuts. **Appearance → Chat font** changes messages and the composer. Appearance also controls the interface font, transcript width, contrast, theme and reduced motion. Update your local display name under **Profile**.

Use **Assistant** to set instructions, a writing profile for drafts in your voice, and workspace memory notes. Import adds Markdown or plain text to the editable notes. Enable **Use workspace memory** to include the notes when sending a regular chat or code request to your chosen model. Send a separate message such as “Remember: keep my work emails brief” to save a preference for work emails, personal emails, or work messages. The preference is used for matching drafts. A request to change one draft applies to that draft. You can edit all three scopes in **Settings → Assistant**. Incognito starts without shared instructions, writing preferences, or memory. Use the chat menu to assign a project directly or to create, move to, or leave a sidebar group.

## Skills and MCP

Import a folder with `SKILL.md` or a local package with `.claude-plugin/plugin.json`, then enable it. **Use skill** selects the skill in the current session. A model with tool calling can also discover and read enabled skills during a task. The composer shows the selected skill and lets you clear it.

A skill can declare when to load its instructions in the YAML frontmatter.

```yaml
harness_workflow:
  phase: assembly
  formats: [xlsx]
```

`research` is the default and is available immediately. `assembly` requires the relevant data or source material. `after_outline` requires ordered section headings. Both staged phases require a result format and use the route returned by `route_result`. The chat trace shows the chosen phase and a preparation call before `read_skill`. The route discloses `prepare_skill` for assembly or `prepare_document_outline` for headings. An enabled matching skill takes precedence over the built-in guide. Explicit selection takes precedence among matching skills.

Desktop includes assembly guides for XLSX and PPTX and an outline guide for new DOCX files. The DOCX writer inserts the prepared headings and fills them with the section bodies supplied by the model. XLSX and PPTX exports require an editor or an approved workspace workflow capable of writing the format.

The package can declare MCP servers in `.mcp.json` or the manifest's `mcpServers` entry. Supported transports are stdio and Streamable HTTP. AnnieCode shows the destination when it requests permission to connect, then shows the tool and arguments before a call. Connections last for the turn. Disabling a package closes its active extension connections and removes its skills and servers from future turns. [MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [Claude Code manifest](https://code.claude.com/docs/en/plugins/manifest-reference)

In Code, attach a Git repository and choose **Create Git worktree** in the toolbar before sending the first request. The session gets its own checkout of committed HEAD. The app keeps local uncommitted changes in the original folder. Changes and local previews use the session’s checkout, while project memory remains shared by the project.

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

Built-in Explorers investigate with read-only tools, including in Plan mode. In Build mode, attach a Git repository root with a commit and ask the model to delegate independent edits in one batch. Each Editor starts from the same committed HEAD in a separate temporary worktree and can modify existing text files. Consecutive delegation calls run concurrently, up to three subagents per turn. The trace shows each job and its report as it arrives. The parent receives the results in call order once the batch finishes.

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

The server implements the named tool and handles macOS permissions. AnnieCode discovers the tools for the selected operation and returns any MCP initialization instructions with their schemas. The model can request an action after receiving that result. The approval inside the chat shows the adapter, tool and arguments.

For file connectors, `harnessCapabilities.file_write` can bind an existing MCP writer to its destination argument. For example, `{"tool":"store_file","destination_arg":"path"}` identifies a writer that takes a string path. Include `write` in the connector’s operations when the connection supports writing. AnnieCode checks the discovered schema and the exact path against the selected route before requesting approval. A read-only connection can use the same binding to keep the writer out of discovery. Attaching a copy from another environment leaves its original untouched.

For binary copies, add `"base64_arg":"data"` to the binding, using the actual name of the writer’s string payload field. AnnieCode exposes an `attachment_id` to the model and resolves that ID against the chat’s saved attachments. After approval, the connector receives the original bytes encoded as standard base64. After writing, the connector must reopen the destination and return MCP `structuredContent` with the exact `destination` string, the integer `bytes` count, and the hex `sha256` of the bytes read back. AnnieCode compares all three to the requested transfer. A missing or mismatched receipt leaves the write unresolved and blocks another attempt in the same turn.

## Voice dictation

Click the microphone beside Send to dictate directly into the message field. The first click downloads the 190 MB speech model if needed, and macOS requests microphone permission before recording. Words appear as the local Whisper model recognizes them. Click the microphone again to keep the draft, or press Escape to discard the dictation. Sending during dictation waits for the final words. Each recording lasts up to two minutes and stays in memory during processing. [Whisper.cpp models](https://github.com/ggml-org/whisper.cpp/tree/master/models)

Enter sends messages by default and Shift+Enter adds a line. Open **Composer settings** in the user menu to switch to Cmd or Ctrl with Enter for sending, or choose **Auto**, **Русский**, or **English** for dictation.

## Plan and decisions

Choose **Bypass permissions** under the composer to approve enabled foreground tools automatically in that conversation. On macOS, a request to open a local folder can use Finder directly. System permissions and connector availability still apply.

A `/background` turn can continue after the app quits. If the worker dies after saving a draft, its replacement verifies the file before continuing. A completed answer or pending question appears once in the originating chat. Automatic recovery stops when the last operation could have produced an unverified external effect.

Turn on **Plan** in a Code session to explore a task with read-only tools. With a project attached, the agent can inspect files. Turn Plan off when you want it to implement changes under the normal approval rules.

A tool-capable model can pause a project task or a Plan turn to ask a question. The question and its options survive a restart. When the model can cite a preference from your messages, the composer can show a suggested reply. Press Tab or **Use suggestion** to insert an editable draft. The agent continues with the message you send. Resolve the question at the original model endpoint before switching endpoints in that session.

## Next implementation priority

The [P0 implementation backlog](CLAUDE-CODE-HARNESS.md#ближайший-бэклог-p0) covers when to start or ask, connector and browser routing, where a result goes, when to load tools and skills, evidence required for completion, start and final messages, verbatim delivery, and required web research. It defines the next implementation cycle and its release acceptance checks.

[The implementation stages](CLAUDE-CODE-HARNESS.md#дополнения-к-p0-и-порядок-реализации) track the preview fix, what already works, and the remaining acceptance checks.

[The first communication slice](CLAUDE-CODE-HARNESS.md#p0-9-обязательные-инструкции-модели-для-общения-и-оценки-сведений) adds shared response guidance and distinct task-start, progress and user-message events. Preparation mode allows inspection and isolated drafts during the run.

## Architecture

The [harness architecture and roadmap](CLAUDE-CODE-HARNESS.md) explains the agent loop, context handling and the order of work for Desktop parity.

## Verify

```sh
npm run build
cargo fmt --all -- --check
cargo test --locked -p harness-core -p anniecode
cargo build --locked -p anniecode
```

`crates/harness-core` owns the provider contract, agent loop, workspace tools, and events. `src-tauri` connects it to the desktop window and folder picker. `ui` contains the React interface and the [design system](DESIGN-SYSTEM.md). The core library has no Tauri dependency and can serve the future CLI.

Chats, drafts and model settings are saved locally. Completed conversation history for the agent is stored in the desktop app data directory. Active permission requests expire on app restart. Chats in separate folders can run independently. The Windows and Linux builds and child agents are subsequent work. On Unix, cancellation terminates the check's process group. Windows process-tree cancellation for project checks still needs platform-specific implementation and verification.

## License

AnnieCode is available under the [MIT License](LICENSE). Vendored components keep their own license notices.
