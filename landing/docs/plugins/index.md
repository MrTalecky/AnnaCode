# Skills, plugins and local agents

Open **Plugins → Skills** and select **+** to create a skill. Enter a name, describe when it should be used and write the instructions in Markdown. Select **Save skill**, then switch between the preview and the source to check the result.

Open **Plugins → Connectors** to inspect a server and choose which tools to allow. If a chat suggests a disabled connector, choose **Review connector** to inspect its settings or **Dismiss** to continue without it.

Import a folder with `SKILL.md` or a local package with `.claude-plugin/plugin.json`, then enable it. **Use skill** selects the skill in the current session. A model with tool calling can also discover and read enabled skills during a task. The composer shows the selected skill and lets you clear it.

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
