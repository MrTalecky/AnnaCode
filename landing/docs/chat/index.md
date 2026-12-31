# Chat, files and context

Use Cmd+N or Ctrl+N to start a new conversation in the current mode. An empty chat keeps the greeting, project buttons and composer together. Type `/` in the empty composer to pick an editable prompt template. The composer grows with the draft. Stop is available beside the send button while the model is working.

In Chat, Code and Design, the AnnaCode icon marks the current action. Click **Thinking…** to see available details before a tool runs. Once tools run, expand an activity row to inspect the calls, timing and results. The agent’s updates stay between groups. If you scroll up, look above the input for the current status. Reasoning text depends on what the selected provider exposes. [OpenAI reasoning summaries](https://developers.openai.com/api/docs/guides/reasoning?api-mode=responses) · [Claude thinking](https://platform.claude.com/docs/en/build-with-claude/thinking)

While the agent works, check the shortcut hint in the empty composer. With Enter to send enabled on Mac, **Enter** queues a follow-up for the next turn. **⌘ + Enter** sends the current draft to the running agent when offered, leaving earlier queued messages in place. If Enter inserts a new line, **⌘ + Enter** queues the draft. **Send now** passes the first queued message to the active agent. It interrupts model streaming or waits for the current tool action to finish, then applies the follow-up with the completed tool results in context. Outstanding tools from the previous request are skipped. The queue stays available if you stop a response or reopen a conversation. A question from the agent pauses automatic delivery until you answer. Edit and remove messages from the queue above the composer.

Start a tool-enabled turn with `/background <task>` to let AnnaCode work while you are away. Queued turns that start in an inactive chat also use this mode. The agent states its working assumption, can read project files and saves drafts in the chat’s artifacts. Before a consequential action it asks for your decision in the original chat. You can reopen the question, keep the draft or authorize the next step. On macOS a separate worker continues after you quit the app. Reopen the original chat to see its result or answer its question. If the worker itself stops unexpectedly, the chat shows the interruption.


Finished answers include **Copy response** and **Repeat request**. Repeat sends the associated prompt and its attachments again using the current conversation and model. GFM tables use lightweight row separators, preserve numeric alignment and highlight rows whose cells are all bold. **Copy table** puts tab-separated values on the clipboard.

Use **+ → Attach files…** in Chat or Code to add up to four files to a message, with or without a project. UTF-8 files include source code, Markdown, CSV and JSON. PNG, JPEG and WebP need a vision-capable model. PDF needs a supported OpenAI or Anthropic model. Text files can be up to 128 KiB and images and PDFs up to 4 MiB each. Draft chips let you remove a file before sending. The app keeps the attachment copy in the local conversation until you delete the conversation. The first successful turn can get a short, descriptive title from the selected model. A title you choose from the chat menu takes priority.

Use the ghost button in a new chat or Cmd+Shift+I / Ctrl+Shift+I to open Incognito. It keeps the conversation and draft in memory until you close it and leaves them out of history and search. Incognito supports text and local dictation in a separate chat without project tools, skills or MCP. Requests still go to the selected model and follow its provider's data policy.

## Reply to a passage

In Chat or Code, select text in a message. Type or dictate a comment in the popover. **Return** adds the quote and your comment to the draft. **Shift + Return** inserts a line break and **Esc** cancels the edit.

Select another passage to add a second reply. Click a quote above the input to edit your comment, or click **×** to remove it. You can send the comments together without typing a separate message. While the agent is working, the same queue and **Send now** controls apply.

Use **Export conversation** to save the thread as Markdown. AnnaCode confirms a successful save in the conversation. The export includes your quotes and comments.

[![Commenting on selected text in Code](https://annacode.dev/images/v0136/selection.png)](https://annacode.dev/images/v0136/selection.png)

[See a draft with two replies](https://annacode.dev/images/v0136/multiple.png)

## Comparing earlier decisions

Ask what changed between two conversations in the same project and include a shared task number if you know it. When AnnaCode finds two unambiguous matches, it can read the original messages and link to them. If project and workspace notes disagree, clarify which value applies. A one-time override leaves saved preferences unchanged.

## Context in long conversations

AnnaCode compacts older conversation context automatically when the estimated request exceeds 75% of the model's configured context window. Set the limit in **Models & API keys**, or apply an available limit reported by the model server. The fallback estimate is 8,192 tokens.

If a summary request fails, expand the activity to see which chunk failed and the error category. The selected model summarizes the earlier goal, decisions, tool findings and unfinished work in a separate request. The active user request and recent conversation stay available alongside the handoff. Expand **Context compacted** in the turn trace to see the summary, the number of messages covered in that step and the estimated token counts. The original conversation still opens in full. If the summary request fails, the agent continues with its previous context. Incognito keeps both the conversation and the handoff in memory.

## Public web search

Public web search is available on a fresh install with a tool-capable model. Automatic search uses Exa MCP and can send the public query to Tavily once if Exa hits a limit, times out, or has a temporary error. Both use their free keyless access. A configured web-search MCP takes precedence in Automatic mode. In **Settings → Models & API keys → Web search**, choose Exa or Brave Search to pin a provider, or Off to disable public search. Brave uses an API key saved in macOS Keychain. Opening a known public page and checking current weather remain available with search off. Expand response activity to see each attempt, matching pages, and opened sources. [Exa MCP](https://exa.ai/mcp) · [Tavily keyless access](https://docs.tavily.com/documentation/keyless)

## Voice dictation

Click the microphone beside Send. On first use, AnnaCode downloads the selected model and macOS requests microphone permission. Speak for up to two minutes. Words can change while you speak. Click the microphone again to keep a draft or press Escape to discard the recording. Sending during dictation waits for the final words. If only a partial transcript survives, review it in the draft and send it yourself.

Choose **Settings → Composer → Dictation engine** for messages and replies to selected text.

- [Whisper Small](https://github.com/ggml-org/whisper.cpp/tree/master/models) (190 MB) remains the default. Check technical terms before sending, especially when switching languages.
- [TinyASR](https://huggingface.co/TelegramMessenger/TinyASR) (Preview) downloads about 35 MB for a fixed language or 39 MB with automatic detection. Auto chooses a primary language for the recording. When it detects Russian, it also considers English spellings for technical words. Review names and abbreviations before sending. If Latin letters appear in Russian names, try the fixed Russian setting. You can switch back to Whisper at any time.

Recognition runs locally. Audio stays in memory during processing. TinyASR uses the current project label and attached file names as temporary vocabulary hints outside Incognito. An attachment name such as `winter-harvest.md` can suggest both words together or separately. File contents and chat history are excluded. Downloaded models stay on disk. TinyASR keeps model weights in memory for about a minute after use. Each recording gets a new decoder and vocabulary.

[Compare the two engines on 100 clips](https://github.com/MrTalecky/AnnaCode/blob/v0.1.49/test/voice/README.md). The mixed-language examples used synthetic voices. Results may differ on your microphone.

[![Composer settings with TinyASR Preview and automatic language detection](https://annacode.dev/images/v0149/anna-dictation-light-preview.webp)](https://annacode.dev/images/v0149/anna-dictation-light-retina.png)

Enter sends messages by default and Shift+Enter adds a line. Open **Settings → Composer** to switch to Cmd or Ctrl with Enter for sending, or set the dictation language to automatic, Russian, or English.

[![A structured answer with a table](https://annacode.dev/images/v0110/anna-answers-light-preview.webp)](https://annacode.dev/images/v0110/anna-answers-light-retina.png)

## Answer a question

[![Choosing a different answer from the recommendation](https://annacode.dev/images/v0149/anna-question-dark-preview.webp)](https://annacode.dev/images/v0149/anna-question-dark-retina.png)

When you see **Needs your input**, select it to return to the pending question. The recommendation and your selection can differ. With the question focused, press a letter or number to select an option. Choose **Something else** to type or dictate a separate answer without changing the main draft. Choose **Next** for each remaining question, then **Send**. On a Mac, ⌘ Return confirms the current answer when the card has focus. Closing the card defers the question. **Skip** is available only for optional decisions that allow a reversible default.

Menus and settings stay in English. The model is asked to use the language of your latest substantive request. Question controls use local language detection independently of dictation. Short or mixed-language requests can be ambiguous. Unsupported labels appear in English.

## Partial web results

For a request such as “Find examples of learning dashboards with practice exercises”, AnnaCode can return a partial selection when only some pages open. If a draft repeatedly mixes cited examples with unsupported prose, AnnaCode can submit the separately cited lines for another evidence check. Only supported results are shown as findings. When that fails, you may see links to pages the reader opened, marked as unverified leads. A link alone does not establish that the product matches your request.

When you compare two sources and only one opens, look for a note about the missing page. AnnaCode can keep the facts that passed review, with their citations. A dated price is evidence for that date. If a current price cannot be verified, treat it as unknown.

Requests for a complete list still need coverage of the full list. A search quota or a page denying anonymous access does not prove that no results exist.

When the saved trace includes web errors, Markdown export includes a short **Web diagnostics** section. It counts failed and skipped search attempts, page reads, access denials and citation issues. These counters do not include queries, page contents, rejected drafts or URLs. The conversation itself may still contain private information. Review it before sharing.
