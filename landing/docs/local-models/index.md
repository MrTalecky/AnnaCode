# Connect models

1. Open **Settings → Models & API keys** and pick a provider.
2. For Ollama or LM Studio, start the local server and enter the model ID shown by that server. Defaults are `http://127.0.0.1:11434/v1` for Ollama and `http://127.0.0.1:1234/v1` for LM Studio.
3. For an OpenAI-compatible provider such as OpenRouter, enter its HTTPS endpoint, model ID and API key. Use the OpenAI and Anthropic presets for their native APIs.
4. Select **Test connection**. It checks streaming and tool calling separately. Choose a tool-capable combination for Code or use Chat only for a text-only endpoint.

## Model profiles


Open **Model settings** to choose Ollama, LM Studio, an OpenAI-compatible endpoint, OpenAI or Anthropic. Official cloud presets use their fixed API addresses. **Save key** stores the key in macOS Keychain. An OpenAI-compatible endpoint can use an optional Bearer key scoped to its exact API address. Remote addresses with keys use HTTPS. Loopback addresses can use HTTP. Enter the model ID shown by your provider.

**Test connection** makes separate sample requests for streamed text and a tool call. If an OpenAI-compatible provider rejects the sample with `Model not found`, the test checks the model list at the same endpoint. It shows whether the configured ID is listed or reports the IDs returned by the provider. Use **Chat only** for a text model in a session with an attached project. The composer shows the selected provider and model.

Named local models can be defined in `model-profiles.yaml` in the app data directory. On macOS, that directory is `~/Library/Application Support/com.mrtalecky.agentharness/`. At startup, the app loads these profiles into **Model settings → Provider**. Profiles can set the context window, generation limit, sampling options and Qwen reasoning level. Use `apiKeyEnv` or the OMP alias `apiKey` with an environment variable name, or save the key in Keychain through Model settings. [Qwen request format](https://github.com/can1357/oh-my-pi/blob/main/docs/models.md)

Enter a context limit in Model settings or apply the value reported by the connection test. The test can read the active context window from Ollama and LM Studio or `context_length` from a compatible server's model list. The composer displays the selected value as a reference.

**Settings → Usage** shows the last limits reported by each model connection and the reset times supplied with that reading. The activity chart counts requests on this Mac over the last seven days. The tables show usage and reporting coverage by model or session. Refresh rereads the locally recorded data.

[App privacy and data handling](https://annacode.dev/privacy/)

## Small or slow models

Open **Settings → Models & API keys**. Leave **Harness mode** on **Auto** for most connections. It guides small models and adapts after tool failures. Choose **Guided** if the model often picks the wrong tool or leaves out arguments. It focuses the first step on a likely source and can ask the model to correct one malformed call before execution. That request counts toward your budget. Choose **Standard** to keep the usual instructions and tool selection.

Under **Response timeouts**, choose **Slow model** to allow 30 seconds to connect, 10 minutes for the first event including connection time, 5 minutes between events and 5 minutes for a context summary. Use **Reset timeouts** to restore the defaults without changing the mode. An active stream can continue past 15 minutes. You can still stop it.

If a stream breaks after a tool has run, inspect the saved results. When Code offers `/resume`, send it to continue from the journal. Check the destination before repeating any external action whose outcome is uncertain.
