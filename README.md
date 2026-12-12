# AnnaCode

AnnaCode is a **free, open-source macOS app for a Claude Code-style workflow** with your choice of compatible models. Connect Claude, GPT, OpenRouter or another OpenAI-compatible provider, or run local models through Ollama and LM Studio. Code mode requires tool calling. AnnaCode is free to use. Cloud API providers may charge for model usage.

[Download for Mac](https://annacode.dev/download/) · [Model setup](https://annacode.dev/docs/local-models/) · [Parallel sessions](https://annacode.dev/docs/parallel-sessions/) · [Build from source](#from-source)

![AnnaCode code review with a Git diff and test results](docs/images/0.1.7/code-light.webp)

**[New in 0.1.9](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.9)** · Find sessions with the keyboard, review skills and connector tools in Plugins, and recognize your design projects by their previews.

## See AnnaCode in action

[Explore the gallery](https://annacode.dev/#workspace) · [Download all 42 PNGs](https://github.com/MrTalecky/AnnaCode/releases/download/v0.1.9/AnnaCode-0.1.9-screenshots.zip)

These 2880 × 1800 screenshots show AnnaCode 0.1.7 and 0.1.9 with sample projects and data. The app preview uses a test host for the interactive timer.

### Code

| View | Light | Dark |
| --- | --- | --- |
| Git diff | [Light](docs/images/0.1.7/code-light.webp) | [Dark](docs/images/0.1.7/code-dark.webp) |
| Files | [Light](docs/images/0.1.7/tree-light.webp) | [Dark](docs/images/0.1.7/tree-dark.webp) |
| Panels | [Light](docs/images/0.1.7/panels-light.webp) | [Dark](docs/images/0.1.7/panels-dark.webp) |
| Split | [Light](docs/images/0.1.7/split-light.webp) | [Dark](docs/images/0.1.7/split-dark.webp) |

### Design

![Six exhibition poster concepts arranged on the Design canvas](docs/images/0.1.7/canvas-dark.webp)

| View | Light | Dark |
| --- | --- | --- |
| Canvas | [Light](docs/images/0.1.7/canvas-light.webp) | [Dark](docs/images/0.1.7/canvas-dark.webp) |
| Editor | [Light](docs/images/0.1.7/design-light.webp) | [Dark](docs/images/0.1.7/design-dark.webp) |
| Sketch | [Light](docs/images/0.1.7/sketch-light.webp) | [Dark](docs/images/0.1.7/sketch-dark.webp) |
| Gallery | [Light](docs/images/0.1.9/gallery-light.webp) | [Dark](docs/images/0.1.9/gallery-dark.webp) |
| System | [Light](docs/images/0.1.9/system-light.webp) | [Dark](docs/images/0.1.9/system-dark.webp) |

### Apps & chat

![Studio timer with a circular countdown next to its chat](docs/images/0.1.7/apps-light.webp)

| View | Light | Dark |
| --- | --- | --- |
| Apps | [Light](docs/images/0.1.7/apps-light.webp) | [Dark](docs/images/0.1.7/apps-dark.webp) |
| Artifacts | [Light](docs/images/0.1.7/artifacts-light.webp) | [Dark](docs/images/0.1.7/artifacts-dark.webp) |
| Answers | [Light](docs/images/0.1.7/answers-light.webp) | [Dark](docs/images/0.1.7/answers-dark.webp) |
| Plugins | [Light](docs/images/0.1.9/plugins-light.webp) | [Dark](docs/images/0.1.9/plugins-dark.webp) |

### Workspace setup

![Meeting notes skill and its Markdown source](docs/images/0.1.9/skill-light.webp)

| View | Light | Dark |
| --- | --- | --- |
| Search | [Light](docs/images/0.1.9/search-light.webp) | [Dark](docs/images/0.1.9/search-dark.webp) |
| Skills | [Light](docs/images/0.1.9/skill-light.webp) | [Dark](docs/images/0.1.9/skill-dark.webp) |
| Assistant | [Light](docs/images/0.1.9/assistant-light.webp) | [Dark](docs/images/0.1.9/assistant-dark.webp) |
| Usage | [Light](docs/images/0.1.9/usage-light.webp) | [Dark](docs/images/0.1.9/usage-dark.webp) |

### Data

![Map tile flow diagram with the cache node selected and its connections listed](docs/images/0.1.7/diagram-dark.webp)

| View | Light | Dark |
| --- | --- | --- |
| Diagrams | [Light](docs/images/0.1.7/diagram-light.webp) | [Dark](docs/images/0.1.7/diagram-dark.webp) |
| Dashboard | [Light](docs/images/0.1.7/dashboard-light.webp) | [Dark](docs/images/0.1.7/dashboard-dark.webp) |
| Charts | [Light](docs/images/0.1.7/chart-light.webp) | [Dark](docs/images/0.1.7/chart-dark.webp) |
| OHLC | [Light](docs/images/0.1.7/candles-light.webp) | [Dark](docs/images/0.1.7/candles-dark.webp) |

## What you can do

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

The [macOS preview](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.9) is available as a DMG for Apple Silicon. See the [installation guide](https://annacode.dev/download/) for the checksum, first-launch instructions, and model setup.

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
