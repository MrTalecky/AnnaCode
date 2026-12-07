# AnnieCode design system

## Visual foundation

UIArc supplies the foundations, components and motion. The workbench defaults to the system appearance, with light and dark overrides in the user menu. It uses regular-weight system typography with bundled Geist as a fallback and keeps the violet accent. A neutral sidebar holds Chat and Code navigation and the main pane gives the active conversation or catalog the rest of the window. [UIArc introduction](https://uiarc.dev/docs/introduction), [UIArc theming](https://uiarc.dev/docs/theming)

## Upcoming P0 states

The [macOS roadmap](MACOS-V1-ROADMAP.md) tracks navigation, composer controls, usage, artifacts, and decisions within the [macOS release plan](MACOS-V1-ROADMAP.md#интерфейсные-референсы-перед-реализацией). Build these flows with the AnnieCode components and visual tokens described here.

The [P0 implementation backlog](CLAUDE-CODE-HARNESS.md#ближайший-бэклог-p0) defines these planned interaction states.

| Surface | P0 behavior |
| --- | --- |
| Task start | Show a brief start message for a long task. Show an actionable question for a costly ambiguity, or the prepared result and pending decision when work stops before an irreversible action. |
| Access | Display an unavailable tool, a pending permission and a denied permission distinctly. When the user chose a browser, ask before switching it. |
| Delivery | Show verbatim questions, drafts and important background results in the transcript. A work response starts with the outcome. The activity disclosure holds interim summaries. |
| Result and verification | Open the result in its chosen destination. In the activity disclosure, show skill and tool loading, source lookups, and check outcomes linked to evidence. |

An explicit website-design request opens the ready preview. Implementation source is available in the activity disclosure and Source. A widget follow-up fills a draft. Sending the message and authorizing an external action are separate. [Implementation stages](CLAUDE-CODE-HARNESS.md#дополнения-к-p0-и-порядок-реализации)

## Components

| Surface | Components and states |
| --- | --- |
| Chat sidebar | New and Search are the first navigation rows. Recent chats use a flat list, with optional per-date grouping under Filter chats. Neutral dots mark idle chats. Activity keeps its status color, and the active row uses a quiet accent edge. |
| Workspace toolbar | A compact row gives access to the sidebar toggle, back and forward history, and direct Chat and Code buttons. The conversation title opens its actions. Project, diff and local Markdown export controls appear when available. |
| Sidebar | Search opens the workspace palette from above New chat or New session. Recent conversations are grouped by local date. Pinned conversations and named groups have their own sections. A title and project filter and an expanded recent list help find older sessions. Status dots indicate active work, waiting and unviewed results. |
| Code start screen | Pending questions and approvals appear in a list above Code activity. Each row opens the requesting session at the question or approval. The inactive mode also signals pending decisions and new results. |
| Catalog pages | Projects appear as tiles with their own action menu. Installed plugins use expandable rows with type and status filters. Both pages use UIArc controls and adapt to the available width. |
| Workspace search | A UIArc dialog keeps the active page visible behind it. The search field retains focus during result navigation. Type filters, row icons and keyboard hints help distinguish chats, sessions, projects and artifacts. |
| Composer | The UIArc Textarea grows to five lines, then scrolls. Attachments, skills, dictation and send stay with the text field. Type `@` in an open project to find a file by name or path. The file list accepts arrow keys, Enter, Tab and Escape. The composer highlights file drops and keeps the selected files in removable chips until send. The plus menu shows connector access and links to plugin and search settings. Its memory and history switches use the current workspace preferences. The row below shows the project on the left and the model, available reasoning effort and Code permission mode on the right. The model menu opens its full connection settings. Enter sends by default and Shift+Enter inserts a newline. |
| Agent activity | The gray row shows progress and becomes a duration or terminal status. It expands during and after a turn into a timed trace of model requests, tool calls and approval decisions. The flat disclosure shows provider reasoning when available. Tool details expose arguments and output. Context compaction adds a disclosure with the handoff and estimated token counts. A delegated Explorer adds a nested disclosure with its assignment, its own timed calls, and its report to the parent. A batch shows how many are still running and updates each branch as it finishes. Reduced motion shows the status without a shimmer. |
| Incognito | A focus view has its own heading, close action and space for the provider data note. The composer retains model selection and local dictation. |
| Settings | A searchable UIArc dialog with a section rail groups workspace preferences, the active chat model, API keys, and keyboard shortcuts. Its selection indicator and short panel reveal match the workspace mode switch and catalog filters. |
| Dictation | A compact glyph waveform sits inside the composer. Recognized words animate into the message field during recording, and the final text becomes an editable draft. The animation respects reduced motion. |
| Conversation actions | The title menu, three-dot button and right-click menu offer the same actions. The menu eases in near its trigger and respects reduced motion. |
| Changes | The right panel opens from the toolbar or an Editor trace. It offers the current project's changes and each subagent's patch. Diff and Files share the workspace tab style. File checkboxes control the selection and applied files stay marked. |
| Transcript | One borderless disclosure per turn holds the full tool trace, including running and failed steps. Verified web sources expand separately. Errors use the [UIArc Alert](https://uiarc.dev/components/alert). Agent replies support Markdown headings, lists, tables and code. Chat font controls the transcript and composer independently of the interface. Scrolling up reveals a button to jump to the latest message. Switching conversations preserves the reader's scroll position for the current app run. |
| User menu | The UIArc User Menu sits at the bottom of the sidebar. It opens above the trigger and exposes appearance and model settings. The next theme reveals outward from the selected option and respects reduced motion. [User Menu](https://uiarc.dev/components/user-menu) |
| Approval | Inline action details with Deny, Allow once and Allow for session. The session grant covers the same action and destination until the app exits. Escape declines a focused request. |
| Agent question | An inline panel above the composer shows the pending question, numbered options and the recommendation. Click an option or press its number while the panel has focus. Writing a reply moves focus to the composer. Reply later collapses the panel and keeps the question pending. Using a default is available for explicitly skippable reversible choices. |
| Changes | UIArc Dialog and Tabs for Diff and Files. Patch markers and foreground colors distinguish additions and removals. |
| Empty workspace | UIArc Empty State and Button with SmoothUI Arcade Pixel for the greeting. Each conversation keeps one of five greetings. The letters appear in sequence once per appearance. The palette follows the theme, and reduced motion displays the full greeting immediately. [Arcade Pixel](https://smoothui.dev/docs/components/arcade-pixel) |

Registry source is vendored in `ui/components/arc` from the official free registry. The profile uses [Arc Avatar](https://uiarc.dev/components/avatar) from its [registry source](https://uiarc.dev/r/avatar.json). The MIT notice is retained in `ui/components/arc/LICENSE`. A local random seed supplies the default portrait. The sidebar composes those components around the app's own session data. The ready-made UIArc Sidebar and AI Composer blocks are Pro components. [Installation](https://uiarc.dev/docs/installation), [Sidebar](https://uiarc.dev/components/blocks/sidebar), [AI Composer](https://uiarc.dev/components/blocks/ai-composer)

The visual card uses [Arc Bar Chart](https://uiarc.dev/components/bar-chart) for one labeled series of up to 48 nonnegative integer values. Its keyboard and pointer selection feed the card’s follow-up and export actions. The vendored MIT implementation includes a selection callback and preserves precision in the mean. Labeled line series use [Arc Line Chart](https://uiarc.dev/components/line-chart). Its crosshair is linked to [Arc Slider](https://uiarc.dev/components/slider), which selects one point. Scatter plots and signed or grouped bars use lazy-loaded Recharts with numeric axes, tooltips and legend toggles. Chart and forecast tables use [Arc Sortable Data Table](https://uiarc.dev/components/sortable-data-table). Project files use [React Symbols](https://github.com/pheralb/react-symbols) filename and extension mappings. A gauge requires an explicit range, a treemap requires meaningful areas, and distribution and stream charts need grouped samples or aligned series. Chart selection should preserve the supplied measure and its scale.

## Inline visuals

The transcript owns the title and actions. Plot and diagram stages use a neutral inset surface, with one primary series in the active app accent. Additional series use theme-specific color roles, keyed labels and distinct scatter shapes. Axis units sit beside the plot, with exact values in the inspector and data table. A diagram uses neutral groups and nodes, with color reserved for node roles and selected connections. Scenario metrics use tabular numbers and keep their order as the slider changes. These same components power the expanded view. The chart and diagram remain available when loading a saved conversation.
