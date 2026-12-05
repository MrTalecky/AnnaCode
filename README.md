# AnnaCode

AnnaCode is an MIT-licensed macOS coding-agent harness for a Claude Code-style workflow with your choice of models and providers. Connect Claude through Anthropic, GPT through OpenAI, an OpenAI-compatible provider such as OpenRouter, or a local model through Ollama or LM Studio. Code mode requires a model and endpoint with tool calling.

[Download for Mac](https://annacode.dev/download/) · [Model setup](https://annacode.dev/docs/local-models/) · [Parallel sessions](https://annacode.dev/docs/parallel-sessions/) · [Build from source](#from-source)

![AnnaCode running two Code sessions side by side](docs/images/split.png)

## What you can do

- **Run coding agents in parallel.** Open independent sessions side by side or delegate tasks to read-only Explorers and Editors. Isolate edits in Git worktrees, inspect diffs, and approve changes. Use Plan mode to explore before editing.
- **Build and verify in the browser.** Preview a local site alongside the chat, check mobile and desktop layouts, and send a selected page element to an image-capable model. Save and rerun browser scenarios in your project.
- **Keep work together in Projects.** Share instructions, reference files and memory across chats. Open documents, code and HTML artifacts next to the conversation. The current source also supports model-coordinated threads and recurring tasks that run while the app is open.
- **Bring your skills, plugins and tools.** Import `SKILL.md` folders and supported Claude Code-style plugins. Connect MCP servers and inspect tool arguments and results in the activity trace.

## Install on macOS

The [macOS preview](https://github.com/MrTalecky/AnnaCode/releases/tag/v0.1.0) is available as a DMG for Apple Silicon. See the [installation guide](https://annacode.dev/download/) for the checksum, first-launch instructions, and model setup.

### From source

You need Git, [Xcode Command Line Tools](https://v2.tauri.app/start/prerequisites/#macos), Rust with Cargo, Node.js 22.12 or newer, and CMake. If you use Homebrew, install the build tools with `brew install node@22 rust cmake` and put `$(brew --prefix node@22)/bin` on your `PATH`.

```sh
git clone https://github.com/MrTalecky/AnnaCode.git
cd AnnaCode
sh scripts/install-macos.sh --open
```

This builds and verifies the app, installs it in `~/Applications`, and opens it. Set `ANNIECODE_INSTALL_DIR` to use another directory. To build without installing, run `sh scripts/install-macos.sh --build-only`.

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
  cargo test --locked -p harness-core -p anniecode
```

`crates/harness-core` contains the Rust agent loop, model adapters and tools. `src-tauri` connects the core to macOS. `ui` contains the React desktop interface.

[Desktop guide](docs/desktop-guide.md) · [Contributing](CONTRIBUTING.md) · [macOS roadmap](MACOS-V1-ROADMAP.md) · [Report an issue](https://github.com/MrTalecky/AnnaCode/issues)

AnnaCode is available under the [MIT License](LICENSE). Vendored components keep their own license notices.
