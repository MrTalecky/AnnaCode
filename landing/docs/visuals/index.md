# Artifacts, apps and visualizations

Ask in chat for a document, an interactive HTML app, a chart, a diagram or a dashboard. Open the result beside the conversation and inspect it before sharing or applying changes.

| Artifact | Example prompt |
| --- | --- |
| Flow diagram | Draw cache hit, miss, retry and offline fallback paths for a map tile request. |
| Dashboard | From this CSV, show weekly rides and district totals. Use one district filter for both charts. |
| Interactive HTML app | Build a studio timer with start, pause and reset controls. |
| Chart | Compare weekly rides on routes A and B. Label the axes and include the units. |

Select a node to highlight connections and read the step details. Use **Fit diagram** to reset the zoom. On a chart, select **Data** to check the numbers behind each point. For a data task, include the source file and specify the desired units and grouping.


[![Flow diagram with node connections](https://annacode.dev/images/extensions/anna-diagram-dark-preview.webp)](https://annacode.dev/images/extensions/anna-diagram-dark-retina.png)

[![Weekend trip counts for two routes](https://annacode.dev/images/extensions/anna-chart-light-preview.webp)](https://annacode.dev/images/extensions/anna-chart-light-retina.png)

[![Interactive studio timer](https://annacode.dev/images/v0110/anna-apps-light-preview.webp)](https://annacode.dev/images/v0110/anna-apps-light-retina.png)

## Interactive HTML builds

New interactive React artifacts use a fixed build template. Building an artifact may require network access to install the pinned packages. The exported HTML can run offline when all of its content is local.

## Word documents

Ask for an editable document to open a Docs draft next to the chat. The outline appears first, and the pane updates as the agent saves each section. The final save reopens the file and verifies that the saved sections match. Open **Edit document** to change the title, headings or section text in Markdown, then save. **Download Markdown** exports a portable copy.

Ask for a `.docx` to create a Word document with native titles, headings and paragraphs. Attach a DOCX and request a specific text change to save a revised copy with the document formatting. The result appears in the chat and opens in the right pane. The trace shows the chosen delivery format and the file write.
