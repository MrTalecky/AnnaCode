# Skills, plugins and local agents

Open **Settings → Plugins** for installed items. Filter by type or status. Use the row menu for details, enablement and removal. Under **Skills**, hover or focus a row to select it for chat. **Find and add more plugins** opens the full directory.

Open **Explore** from the sidebar for available services and starter skills. Select a template, edit the Markdown and save it as a personal skill. The directory shows installed items first. Select **Show all** for the full list.

[![Installed plugins and available connectors](https://annacode.dev/images/extensions/anna-plugins-dark-preview.webp)](https://annacode.dev/images/extensions/anna-plugins-dark-preview.webp)



[![Manage installed plugins in Settings](https://annacode.dev/images/v0132/settings-plugins.webp)](https://annacode.dev/images/v0132/settings-plugins.webp)

## Skills

Select **Skills** to find a personal skill or start with a template. For example, open **test-plan**, add the platforms your team supports and save it. Select **Use skill** and describe a change in chat.

[![Installed skills and templates](https://annacode.dev/images/v0132/skills.webp)](https://annacode.dev/images/v0132/skills.webp)



[![Edit the instructions before saving a personal skill](https://annacode.dev/images/v0132/template.webp)](https://annacode.dev/images/v0132/template.webp)



[![Filter installed skills in Settings](https://annacode.dev/images/v0132/settings-skills.webp)](https://annacode.dev/images/v0132/settings-skills.webp)

## Install a package

Open **Plugins → Add → Create skill** to create a skill. Enter a name, describe when it should be used and write the instructions in Markdown. Select **Save skill**, then switch between the preview and the source to check the result.

Open **Plugins → Connectors** to inspect a server and choose which tools to allow. If a chat suggests a disabled connector, choose **Review connector** to inspect its settings or **Dismiss** to continue without it.

In **Plugins → Add**, choose how to bring in a package.

- **Install plugin or skill…** copies a Markdown skill, ZIP or ZIP-based `.skill` into AnnaCode. An archive should contain `SKILL.md` or `.claude-plugin/plugin.json` at the root or inside one enclosing folder. Include referenced files in the archive. A single Markdown import copies only that file. Archives allow up to 16 MB compressed, 32 MB expanded and 1,024 entries. Links are rejected.
- **Import MCP configuration…** reads a JSON file containing a server map or an `mcpServers` object with up to 16 servers. On macOS, press Cmd+Shift+Period in the file picker to show hidden files. Use a dedicated configuration file. AnnaCode stores the server map in macOS Keychain, including headers, arguments and environment variables. This also covers declared MCP settings in installed plugin archives. Installation stops if Keychain refuses the write. Uninstall removes the Keychain entry. Server names and permissions remain local. The original file, linked directories and unrelated files in an archive stay outside Keychain. Protect those separately. Local servers need the command and dependencies already installed. Use absolute paths for external scripts.
- **Link plugin or skill folder…** reads the original directory in place. Keep that folder available. Removing a link leaves the folder untouched.

[![Install a package, import MCP settings or link a folder](https://annacode.dev/images/v0132/add.webp)](https://annacode.dev/images/v0132/add.webp)

Review new packages before enabling them. A model with tool calling can discover enabled skills. Clear the selection in the composer to stop explicitly requesting a skill.

A skill can declare when to load its instructions in the YAML frontmatter.

```yaml
harness_workflow:
  phase: assembly
  formats: [xlsx]
```

`research` is the default and is available immediately. `assembly` requires the relevant data or source material. `after_outline` requires ordered section headings. Both staged phases require a result format and use the route returned by `route_result`. The chat trace shows the chosen phase and a preparation call before `read_skill`. The route discloses `prepare_skill` for assembly or `prepare_document_outline` for headings. An enabled matching skill takes precedence over the built-in guide. Explicit selection takes precedence among matching skills.

Desktop includes assembly guides for XLSX and PPTX and an outline guide for new DOCX files. The DOCX writer inserts the prepared headings and fills them with the section bodies supplied by the model. XLSX and PPTX exports require an editor or an approved workspace workflow capable of writing the format.

## Local agents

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

[![A personal skill and its Markdown source](https://annacode.dev/images/v0110/anna-skill-light-preview.webp)](https://annacode.dev/images/v0110/anna-skill-light-retina.png)
