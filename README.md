# AnnaCode

AnnaCode is a **free, open-source macOS app for a Claude Code-style workflow** with your choice of compatible models. Connect Claude, GPT, OpenRouter or another OpenAI-compatible provider, or run local models through Ollama and LM Studio. Code mode requires tool calling. AnnaCode is free to use. Cloud API providers may charge for model usage.

[Download for Mac](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.49) · [Model setup](https://annacode.dev/docs/local-models/) · [Parallel sessions](https://annacode.dev/docs/parallel-sessions/) · [Build from source](#from-source)

![A local trail guide open beside the Code conversation](docs/images/0.1.49/anna-trail-dark.webp)

Preview 0.1.49 adds [TinyASR for local dictation](docs/desktop-guide.md#voice-dictation), a preview that fits the Code panel and a separate draft for answering agent questions. Whisper Small remains the default. [Compare the engines and project vocabulary on 100 clips](test/voice/README.md).

[Reply to selected passages](docs/desktop-guide.md#reply-to-a-passage) in Chat and Code. Add several comments to one draft, or open live output while a check runs.

[Check a dependency before editing](docs/desktop-guide.md#check-a-dependency-before-editing) · **[Preview 0.1.49](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.49)** · [Recover parallel tasks](docs/desktop-guide.md#recover-parallel-tasks) · [Resume Code work](docs/desktop-guide.md#resume-code-work) · [Check library documentation with Context7](docs/desktop-guide.md#check-library-documentation) · [Follow agent activity in Chat, Code and Design](docs/desktop-guide.md#agent-activity) · [Verify a fix against an older commit](docs/desktop-guide.md#verify-a-fix-against-an-older-commit). [Check what AnnaCode remembers](docs/desktop-guide.md#how-annacode-chooses-a-saved-answer) and [recover a failed parallel task](docs/desktop-guide.md#when-one-agent-fails). [Keep verified findings when a source is unavailable](docs/desktop-guide.md#partial-web-results). [Keep explicit checks and file scope across Code resumes](docs/desktop-guide.md#code-task-contracts). Follow model retries and token activity in Code. Interrupted work can resume with the latest verified pytest result. AnnaCode rechecks the command, project files and Python runner before reusing it. If a model omits the path in a read request, Code can recover a single file named explicitly in your instruction. Guided mode helps small models move from reading to editing and verification. Review project memory suggestions before saving. Pin shared facts to a Git commit and recheck outdated evidence before reuse. [Share selected facts across repositories](memory-service/README.md) with an optional private service. Recover interrupted Code work and inspect optional local counts under Settings → Privacy. Open the context ring for session usage, review agent progress and answer questions in chat. Menus stay in English. Resume interrupted Code checks, compare decisions across two chats and keep one-time edits out of saved preferences. [Tune tool guidance and response timeouts](docs/desktop-guide.md#small-or-slow-models) for small or slow models. Work in separate Git branches, move a second session into a split and follow the focused session’s tools. Long tasks and subagents can continue without fixed turn counts. Set `/budget` to control requests or time.

**[Agents](https://annacode.dev/docs/parallel-sessions/)** · Start independent tasks with `/parallel`, follow progress above the composer and inspect each report. Choose a row size in **Settings → Appearance**.

![Three reports complete and a review in progress](docs/images/0.1.16/anna-agents-dark.webp)

## Plugins and skills

During a turn, the activity line names the skill or MCP server in use. Expand the activity to see the tool and outcome.

[Browse connectors and skill templates](https://annacode.dev/docs/plugins/). Open Settings → Plugins to manage installed items. Running Code sessions now appear first in Recents, including project sessions.

![AnnaCode plugin directory with sample connections](docs/images/0.1.49/anna-plugins-light.webp)

## See AnnaCode in action

[Explore the gallery](https://annacode.dev/#workspace) · [Download 48 PNGs for 0.1.49](https://github.com/MrTalecky/AnnaCode/releases/download/v0.1.49/AnnaCode-0.1.49-screenshots.zip)

Eight views in Anna, Paper and Slate, each in light and dark mode. Captures use the production interface in WebKit with sample data and a test host.

| Review a question | Choose a dictation engine | Draft a follow-up |
| --- | --- | --- |
| ![Select an alternative before sending](docs/images/0.1.49/anna-question-light.webp) | ![TinyASR with automatic language selection](docs/images/0.1.49/anna-dictation-light.webp) | ![A draft in a Code session](docs/images/0.1.49/anna-draft-dark.webp) |

### Historical gallery

[Download 54 PNGs for 0.1.45](https://github.com/MrTalecky/AnnaCode/releases/download/v0.1.45/AnnaCode-0.1.45-screenshots.zip) · [Recovery measurements](test/session-recovery/autonomy.md)

| Tile cache | Weekly trips | District dashboard |
| --- | --- | --- |
| ![Selected node and connections](docs/images/0.1.45/anna-diagram-light.webp) | ![Two routes over twelve weeks](docs/images/0.1.45/anna-chart-dark.webp) | ![Trips by week and district](docs/images/0.1.45/anna-dashboard-light.webp) |

[Download all 138 historical PNGs](https://github.com/MrTalecky/AnnaCode/releases/download/v0.1.16/AnnaCode-0.1.16-screenshots.zip)

Compare 23 views of AnnaCode across three color schemes in light and dark mode. Agents shows 0.1.16, and the other views show 0.1.10. Each screenshot is 2880 × 1800 and uses sample projects and data. The app preview uses a test host for the interactive timer.

### Code

| View | Anna | Paper | Slate |
| --- | --- | --- | --- |
| Git diff | [Light](docs/images/0.1.10/anna-code-light.webp) · [Dark](docs/images/0.1.10/anna-code-dark.webp) | [Light](docs/images/0.1.10/paper-code-light.webp) · [Dark](docs/images/0.1.10/paper-code-dark.webp) | [Light](docs/images/0.1.10/slate-code-light.webp) · [Dark](docs/images/0.1.10/slate-code-dark.webp) |
| Agents | [Light](docs/images/0.1.16/anna-agents-light.webp) · [Dark](docs/images/0.1.16/anna-agents-dark.webp) | [Light](docs/images/0.1.16/paper-agents-light.webp) · [Dark](docs/images/0.1.16/paper-agents-dark.webp) | [Light](docs/images/0.1.16/slate-agents-light.webp) · [Dark](docs/images/0.1.16/slate-agents-dark.webp) |
| Files | [Light](docs/images/0.1.10/anna-tree-light.webp) · [Dark](docs/images/0.1.10/anna-tree-dark.webp) | [Light](docs/images/0.1.10/paper-tree-light.webp) · [Dark](docs/images/0.1.10/paper-tree-dark.webp) | [Light](docs/images/0.1.10/slate-tree-light.webp) · [Dark](docs/images/0.1.10/slate-tree-dark.webp) |
| Panels | [Light](docs/images/0.1.10/anna-panels-light.webp) · [Dark](docs/images/0.1.10/anna-panels-dark.webp) | [Light](docs/images/0.1.10/paper-panels-light.webp) · [Dark](docs/images/0.1.10/paper-panels-dark.webp) | [Light](docs/images/0.1.10/slate-panels-light.webp) · [Dark](docs/images/0.1.10/slate-panels-dark.webp) |
| Split | [Light](docs/images/0.1.10/anna-split-light.webp) · [Dark](docs/images/0.1.10/anna-split-dark.webp) | [Light](docs/images/0.1.10/paper-split-light.webp) · [Dark](docs/images/0.1.10/paper-split-dark.webp) | [Light](docs/images/0.1.10/slate-split-light.webp) · [Dark](docs/images/0.1.10/slate-split-dark.webp) |

### Design

![Six exhibition poster concepts arranged on the Design canvas](docs/images/0.1.10/slate-canvas-dark.webp)

| View | Anna | Paper | Slate |
| --- | --- | --- | --- |
| Canvas | [Light](docs/images/0.1.10/anna-canvas-light.webp) · [Dark](docs/images/0.1.10/anna-canvas-dark.webp) | [Light](docs/images/0.1.10/paper-canvas-light.webp) · [Dark](docs/images/0.1.10/paper-canvas-dark.webp) | [Light](docs/images/0.1.10/slate-canvas-light.webp) · [Dark](docs/images/0.1.10/slate-canvas-dark.webp) |
| Editor | [Light](docs/images/0.1.10/anna-design-light.webp) · [Dark](docs/images/0.1.10/anna-design-dark.webp) | [Light](docs/images/0.1.10/paper-design-light.webp) · [Dark](docs/images/0.1.10/paper-design-dark.webp) | [Light](docs/images/0.1.10/slate-design-light.webp) · [Dark](docs/images/0.1.10/slate-design-dark.webp) |
| Sketch | [Light](docs/images/0.1.10/anna-sketch-light.webp) · [Dark](docs/images/0.1.10/anna-sketch-dark.webp) | [Light](docs/images/0.1.10/paper-sketch-light.webp) · [Dark](docs/images/0.1.10/paper-sketch-dark.webp) | [Light](docs/images/0.1.10/slate-sketch-light.webp) · [Dark](docs/images/0.1.10/slate-sketch-dark.webp) |
| Gallery | [Light](docs/images/0.1.10/anna-gallery-light.webp) · [Dark](docs/images/0.1.10/anna-gallery-dark.webp) | [Light](docs/images/0.1.10/paper-gallery-light.webp) · [Dark](docs/images/0.1.10/paper-gallery-dark.webp) | [Light](docs/images/0.1.10/slate-gallery-light.webp) · [Dark](docs/images/0.1.10/slate-gallery-dark.webp) |
| System | [Light](docs/images/0.1.10/anna-system-light.webp) · [Dark](docs/images/0.1.10/anna-system-dark.webp) | [Light](docs/images/0.1.10/paper-system-light.webp) · [Dark](docs/images/0.1.10/paper-system-dark.webp) | [Light](docs/images/0.1.10/slate-system-light.webp) · [Dark](docs/images/0.1.10/slate-system-dark.webp) |

### Apps & chat

![Studio timer with a circular countdown next to its chat](docs/images/0.1.10/anna-apps-light.webp)

| View | Anna | Paper | Slate |
| --- | --- | --- | --- |
| Apps | [Light](docs/images/0.1.10/anna-apps-light.webp) · [Dark](docs/images/0.1.10/anna-apps-dark.webp) | [Light](docs/images/0.1.10/paper-apps-light.webp) · [Dark](docs/images/0.1.10/paper-apps-dark.webp) | [Light](docs/images/0.1.10/slate-apps-light.webp) · [Dark](docs/images/0.1.10/slate-apps-dark.webp) |
| Artifacts | [Light](docs/images/0.1.10/anna-artifacts-light.webp) · [Dark](docs/images/0.1.10/anna-artifacts-dark.webp) | [Light](docs/images/0.1.10/paper-artifacts-light.webp) · [Dark](docs/images/0.1.10/paper-artifacts-dark.webp) | [Light](docs/images/0.1.10/slate-artifacts-light.webp) · [Dark](docs/images/0.1.10/slate-artifacts-dark.webp) |
| Answers | [Light](docs/images/0.1.10/anna-answers-light.webp) · [Dark](docs/images/0.1.10/anna-answers-dark.webp) | [Light](docs/images/0.1.10/paper-answers-light.webp) · [Dark](docs/images/0.1.10/paper-answers-dark.webp) | [Light](docs/images/0.1.10/slate-answers-light.webp) · [Dark](docs/images/0.1.10/slate-answers-dark.webp) |
| Plugins | [Light](docs/images/0.1.10/anna-plugins-light.webp) · [Dark](docs/images/0.1.10/anna-plugins-dark.webp) | [Light](docs/images/0.1.10/paper-plugins-light.webp) · [Dark](docs/images/0.1.10/paper-plugins-dark.webp) | [Light](docs/images/0.1.10/slate-plugins-light.webp) · [Dark](docs/images/0.1.10/slate-plugins-dark.webp) |

### Workspace setup

![Paper selected in Appearance alongside Anna and Slate](docs/images/0.1.10/paper-appearance-light.webp)

| View | Anna | Paper | Slate |
| --- | --- | --- | --- |
| Appearance | [Light](docs/images/0.1.10/anna-appearance-light.webp) · [Dark](docs/images/0.1.10/anna-appearance-dark.webp) | [Light](docs/images/0.1.10/paper-appearance-light.webp) · [Dark](docs/images/0.1.10/paper-appearance-dark.webp) | [Light](docs/images/0.1.10/slate-appearance-light.webp) · [Dark](docs/images/0.1.10/slate-appearance-dark.webp) |
| Search | [Light](docs/images/0.1.10/anna-search-light.webp) · [Dark](docs/images/0.1.10/anna-search-dark.webp) | [Light](docs/images/0.1.10/paper-search-light.webp) · [Dark](docs/images/0.1.10/paper-search-dark.webp) | [Light](docs/images/0.1.10/slate-search-light.webp) · [Dark](docs/images/0.1.10/slate-search-dark.webp) |
| Skills | [Light](docs/images/0.1.10/anna-skill-light.webp) · [Dark](docs/images/0.1.10/anna-skill-dark.webp) | [Light](docs/images/0.1.10/paper-skill-light.webp) · [Dark](docs/images/0.1.10/paper-skill-dark.webp) | [Light](docs/images/0.1.10/slate-skill-light.webp) · [Dark](docs/images/0.1.10/slate-skill-dark.webp) |
| Assistant | [Light](docs/images/0.1.10/anna-assistant-light.webp) · [Dark](docs/images/0.1.10/anna-assistant-dark.webp) | [Light](docs/images/0.1.10/paper-assistant-light.webp) · [Dark](docs/images/0.1.10/paper-assistant-dark.webp) | [Light](docs/images/0.1.10/slate-assistant-light.webp) · [Dark](docs/images/0.1.10/slate-assistant-dark.webp) |
| Usage | [Light](docs/images/0.1.10/anna-usage-light.webp) · [Dark](docs/images/0.1.10/anna-usage-dark.webp) | [Light](docs/images/0.1.10/paper-usage-light.webp) · [Dark](docs/images/0.1.10/paper-usage-dark.webp) | [Light](docs/images/0.1.10/slate-usage-light.webp) · [Dark](docs/images/0.1.10/slate-usage-dark.webp) |

### Data

![Map tile flow diagram with the cache node selected and its connections listed](docs/images/0.1.10/anna-diagram-dark.webp)

| View | Anna | Paper | Slate |
| --- | --- | --- | --- |
| Diagrams | [Light](docs/images/0.1.10/anna-diagram-light.webp) · [Dark](docs/images/0.1.10/anna-diagram-dark.webp) | [Light](docs/images/0.1.10/paper-diagram-light.webp) · [Dark](docs/images/0.1.10/paper-diagram-dark.webp) | [Light](docs/images/0.1.10/slate-diagram-light.webp) · [Dark](docs/images/0.1.10/slate-diagram-dark.webp) |
| Dashboard | [Light](docs/images/0.1.10/anna-dashboard-light.webp) · [Dark](docs/images/0.1.10/anna-dashboard-dark.webp) | [Light](docs/images/0.1.10/paper-dashboard-light.webp) · [Dark](docs/images/0.1.10/paper-dashboard-dark.webp) | [Light](docs/images/0.1.10/slate-dashboard-light.webp) · [Dark](docs/images/0.1.10/slate-dashboard-dark.webp) |
| Charts | [Light](docs/images/0.1.10/anna-chart-light.webp) · [Dark](docs/images/0.1.10/anna-chart-dark.webp) | [Light](docs/images/0.1.10/paper-chart-light.webp) · [Dark](docs/images/0.1.10/paper-chart-dark.webp) | [Light](docs/images/0.1.10/slate-chart-light.webp) · [Dark](docs/images/0.1.10/slate-chart-dark.webp) |
| OHLC | [Light](docs/images/0.1.10/anna-candles-light.webp) · [Dark](docs/images/0.1.10/anna-candles-dark.webp) | [Light](docs/images/0.1.10/paper-candles-light.webp) · [Dark](docs/images/0.1.10/paper-candles-dark.webp) | [Light](docs/images/0.1.10/slate-candles-light.webp) · [Dark](docs/images/0.1.10/slate-candles-dark.webp) |

## What you can do

- **Install from GitHub.** Open Plugins → Add → Install from GitHub or ask in chat. Review the repository and commit before installing a skill, plugin or supported MCP server. [Supported formats and limits](docs/desktop-guide.md#install-from-public-github-repositories).
- **Install local extensions.** In Plugins → Add, install a skill or plugin archive, import MCP JSON, or link a folder. Installed MCP settings use macOS Keychain. Review the package before enabling it. [Formats and tool permissions](docs/desktop-guide.md#skills-and-mcp).
- **Choose models by role.** In a Code session, open Settings → Agents or use the settings button in the Agents panel. Explorer, Editor, Verifier and Local inherit the main model unless you choose a profile from `model-profiles.yaml`. Check the endpoint before sharing project data. Save its key and test the connection in the same panel. Routes apply to the next turn in this session. Reset all to Inherit keeps your saved keys.
- **Run coding agents in parallel.** Open independent sessions side by side or delegate tasks to read-only Explorers and Editors. Isolate edits in Git worktrees, inspect diffs, and approve changes. Use Plan mode to explore before editing.
- **Check the evidence with [Blastcheck](https://github.com/blastcheck/blastcheck).** Declare which files may change and which commands must pass. Open a finding in Code or draft a follow-up when verification is incomplete. [Try the interactive example](https://annacode.dev/#task-check).
- **Test a chat instruction with GEPA + HALO.** The optional [Experiments panel](docs/desktop-guide.md#gepa-and-halo) compares CI decisions on synthetic cases. Review the data and paid OpenRouter limits before running. Apply a passing suggestion to one chat or restore the default.
- **Call an independent review agent.** Ask the built-in reviewer to compare the proposed result with the original task and flag missing criteria or unrelated changes. It uses available evidence such as diffs and test results.
- **Design on a canvas.** Sketch a page, compare directions, select elements and refine typography. Send changes for an interactive prototype back to chat so the model can update its source.
- **Open artifacts beside chat.** Review a brief, try an interactive HTML app or inspect the source with the original request still in view.
- **Explore data in chat.** Create interactive diagrams, line charts, OHLC candlesticks, and dashboards with shared filters.
- **Build and verify in the browser.** Preview a local site alongside the chat, check mobile and desktop layouts, and send a selected page element to an image-capable model. Save and rerun browser scenarios in your project.
- **Keep work together in Projects.** Share instructions, reference files and memory across chats. Open documents, code and HTML artifacts next to the conversation. The current source also supports model-coordinated threads and recurring tasks that run while the app is open.
- **Bring your skills, plugins and tools.** Import `SKILL.md` folders and supported Claude Code-style plugins. Connect MCP servers and inspect tool arguments and results in the activity trace.

## Install on macOS

The [macOS preview](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.49) is available as a DMG for Apple Silicon. See the [installation guide](https://annacode.dev/download/) for the checksum, first-launch instructions, and model setup.

### From source

You need Git, [Xcode Command Line Tools](https://v2.tauri.app/start/prerequisites/#macos), Rust with Cargo, Node.js 22.12 or newer, CMake and uv. If you use Homebrew, install the build tools with `brew install node@22 rust cmake uv` and put `$(brew --prefix node@22)/bin` on your `PATH`.

```sh
git clone https://github.com/MrTalecky/AnnaCode.git
cd AnnaCode
sh scripts/install-macos.sh --open
```

This builds and verifies the app, installs it in `~/Applications`, and opens it. Set `ANNACODE_INSTALL_DIR` to use another directory. To build without installing, run `sh scripts/install-macos.sh --build-only`.

### For agents

Give your coding agent this prompt on a Mac with shell access.

> Install AnnaCode from https://github.com/MrTalecky/AnnaCode. Clone the repo or use the existing checkout. Check the README prerequisites, then run `sh scripts/install-macos.sh`. Report the resulting `.app` path. Leave model selection and API keys to me.

The script prints the verified `.app` path and only launches the UI when given `--open`.

## First run

1. Open **Model settings**, select your provider and model, and click **Test connection**. A local server usually needs its base URL with `/v1` and the model ID shown by the server. Choose a tool-capable model for Code.
2. Switch to **Code** and attach a project folder. Try “Read the README, suggest one small improvement, and tell me how you would verify it.”
3. Use **Workspace panels → Split-screen…** to open another session. Use **Browser** for a website or **Live preview** for your project's local server.

AnnaCode saves chats and workspace state on your Mac. Model requests, including relevant project context, go to the provider you select. API keys saved in the desktop app use macOS Keychain. [Desktop guide](docs/desktop-guide.md)

## Build and contribute

```sh
npm ci
npm run build
CMAKE_POLICY_VERSION_MINIMUM=3.5 MACOSX_DEPLOYMENT_TARGET=11.0 \
  cargo test --locked -p harness-core -p annacode
```

`crates/harness-core` contains the Rust agent loop, model adapters and tools. `src-tauri` connects the core to macOS. `ui` contains the React desktop interface.

[Desktop guide](docs/desktop-guide.md) · [Contributing](CONTRIBUTING.md) · [macOS roadmap](MACOS-V1-ROADMAP.md) · [Report an issue](https://github.com/MrTalecky/AnnaCode/issues)

AnnaCode is available under the [MIT License](LICENSE). Vendored components keep their own license notices.
