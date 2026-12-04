# AnnaCode

AnnaCode is an MIT-licensed coding-agent harness with a macOS desktop app. If you like the Claude Code workflow, open a project, pick a model, and get to work. Use a local model through Ollama or LM Studio, bring your own OpenAI or Anthropic key, or connect an OpenAI-compatible endpoint.

![AnnaCode running two Code sessions side by side](docs/images/split.png)

[See Live Preview](docs/images/preview.png) · [Project website](https://annacode.dev/)

## What you can do

- **Work on two sessions side by side.** Open Code sessions from different projects in Split-screen. Each has its own conversation and composer. Resize or swap the panels, and dock the terminal, file tree, or Git view alongside them.
- **Browse and preview inside the app.** Open websites in the tabbed browser. Use Code Preview to run a local site, open routes in separate tabs, and test desktop and mobile layouts. Point to a preview element and send it to an image-capable model.
- **Delegate coding work and review the result.** Use read-only Explorers or send independent edits to Editors in separate Git worktrees. Inspect a patch and apply selected files. Plan mode lets you explore before editing.
- **Bring your own tools.** Import `SKILL.md` folders, supported Claude Code-style plugins and agents, or MCP servers. Review tool arguments, approvals, and results in the activity trace.
- **Keep project work together.** Store instructions, reference files and project memory alongside chats. Open code, HTML prototypes and document artifacts next to the conversation. Dictate a prompt locally or open an incognito chat.

## Install on macOS

If a `.dmg` is available on [GitHub Releases](https://github.com/MrTalecky/AnnaCode/releases), download the one for your Mac, open it and drag the app to Applications. The source install below is available now. The desktop app has been tested on Apple Silicon.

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
