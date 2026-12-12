# Live Preview and browser scenarios

Attach a project in **Code** and ask the agent to start its development server and check desktop and mobile. The approval inside the chat shows the executable, arguments, working directory, and local address. The command should serve HTTP on the selected `127.0.0.1` port. For Vite, one example is `npm run dev -- --host 127.0.0.1 --port 5173 --strictPort`.

**Live preview** opens on the right when the server responds. Switch between Desktop (1365 × 900) and Mobile (390 × 844), reload, open the URL in your browser, or inspect server logs. The server stays up across turns and when the pane is closed. **Stop server**, changing projects, deleting the session, or closing the app ends its process group.

Enter a route in the address bar to navigate within the local server. Open additional tabs with **+**. Each tab keeps its own address and back and forward history.

**Check both sizes** and the agent's `inspect_preview` tool use an installed Chrome or Chromium in a temporary profile. The check reports HTTP status, rendered dimensions, horizontal overflow, and console errors. It saves PNG screenshots alongside other project artifacts. An image-capable model can optionally review those screenshots. The automated check blocks cross-origin HTTP requests, so it can render external assets differently. Use **Open preview in browser** if the project disallows embedding.

On macOS, click **Select element** and then click the part of the live page you want to discuss. The preview highlights the element and captures the visible area around it in the current page state. Review the image, add a comment, and choose **Send to agent**. The conversation receives the comment, PNG, CSS selector, page path, viewport, and visible element text. If a response is in progress, the comment joins the existing message queue. Choose a model that accepts images to send the screenshot.

To test a user journey, ask the agent to run a browser scenario on the live preview. For example, “Fill the checkout form with test data, submit it, and verify that the receipt appears on mobile.” The agent can discover visible controls, click or tap them, enter text, select an option, and assert visible text or the current route. Each run starts a fresh Chromium session scoped to the project's local preview server.

Expand the scenario in the activity trace to see which steps are running, passed, failed, or skipped. The browser stops at the first failed step. **View screenshot** opens the failure or final success image in the right pane. Ask the agent to capture every step when you need a full visual record.

When a scenario fails, the agent receives the failed steps and, with an image-capable model, observations from the failure screenshot. The agent can propose focused edits through the inline approval. After approved edits, AnnaCode reruns the original route, device, steps and expectations in a fresh browser. The trace groups the original failure and up to two retries, with the applied before/after snippets and screenshots on each attempt. Ask for verification only to disable automatic repair for a scenario.

Choose **Save scenario** in a Code trace to save its steps, fixture values, route and viewport in the project. Open **Projects → Saved scenarios** to run it directly or browse the history of runs. Each attempt keeps its step results and screenshot links. Saved reruns use the running project preview or start the previously approved server command in a temporary session. A copied scenario on a new machine can use an approved preview once to remember its local launch command. Definitions and run history live under the project's `.agent-harness/` directory.

## Browser on macOS

Use the globe in the chat or Code toolbar to open a live browser beside the conversation. Enter a web address, follow links, switch tabs and close individual tabs. Each live tab retains its navigation history during the app session. Browser cards from the agent keep their captured screenshots in the conversation. Choose **Open live page** to load the captured address in a new tab.

[![Live Preview beside a Code conversation](https://annacode.dev/images/preview-preview.webp)](https://annacode.dev/images/preview-retina.png)
