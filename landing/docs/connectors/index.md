# MCP connectors and permissions

In **Plugins → Connectors**, search for a service, select its row and review the destination. AnnaCode checks the server’s tool list before enabling it. Turn off any tools you don’t want available to the agent. Use **Refresh tools** to check the connection again.

- For a first test, choose **DeepWiki** under **Available connectors**. Ask “Use DeepWiki to show the documentation structure of facebook/react.” OpenAI Docs and Cloudflare Docs also work without an account. Queries go to the selected service.
- **Context7** provides public library documentation. Search for Context7, inspect the server tools, then ask “Use Context7 to look up the React useState reference.” Review the query before allowing it. Keep private code and project details out of public documentation requests.
- **Canva**, **Linear** and **Notion** open your browser for authorization. Canva and Linear request read access. Review the permissions offered by Notion before granting access. Your workspace may restrict third-party clients. Return to AnnaCode after signing in.
- **GitHub** uses a personal access token and requests read-only repository, issue and pull request tools. Limit the token to the repositories you need.
- **GitLab** accepts an HTTPS origin such as `https://gitlab.com`. Confirm that your instance supports MCP and the token has MCP Tool Execute and the required resource permissions.
- **Figma** uses the desktop MCP server. Enable it in Dev Mode and leave Figma running.
- **Slack** requires a Slack MCP user token issued for a registered app permitted by your workspace.

AnnaCode keeps connection settings in macOS Keychain. When the provider issues a refresh token, AnnaCode renews expiring OAuth credentials on connection. **Disconnect** removes the local connection and its Keychain entry. Revoke provider-side access separately in your account settings. To switch accounts, disconnect and reconnect.

[![Review the GitHub connection before submitting a token](https://annacode.dev/images/v0132/github-service.webp)](https://annacode.dev/images/v0132/github-service.webp)

Open **Plugins → Connectors** to inspect a server and choose which tools to allow. If a chat suggests a disabled connector, choose **Review connector** to inspect its settings or **Dismiss** to continue without it.

The package can declare MCP servers in `.mcp.json` or the manifest's `mcpServers` entry. Supported transports are stdio and Streamable HTTP. AnnaCode shows the destination when it requests permission to connect, then shows the tool and arguments before a call. Connections last for the turn. Disabling a package closes its active extension connections and removes its skills and servers from future turns. [MCP transports](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports), [Claude Code manifest](https://code.claude.com/docs/en/plugins/manifest-reference)



[![Inspect MCP tools and change tool permissions](https://annacode.dev/images/v0132/connectors.webp)](https://annacode.dev/images/v0132/connectors.webp)

## Adapter profiles and read-back

A browser adapter can expose a public `render` operation through `harnessCapabilities.browser_tools`. For a page card, return `action_url`, `final_url` and an optional `title` in the structured result. Both URLs must satisfy the approved route. A PNG image content block up to 2 MiB in base64 is shown as a screenshot. The activity trace shows when the approved browser call ran. Click a page card to reopen its preview beside the chat, switch between captured pages, or open the live page in the system browser.

For a native macOS window, install an app-specific MCP adapter and declare its tools in the server’s `harnessCapabilities`. For example, a read-only adapter for Notes can declare the following profile.

```json
{
  "kind": "native_app",
  "aliases": ["Notes"],
  "operations": ["read"],
  "native_tools": { "read_window": "read" }
}
```

The server implements the named tool and handles macOS permissions. AnnaCode discovers the tools for the selected operation and returns any MCP initialization instructions with their schemas. The model can request an action after receiving that result. The approval inside the chat shows the adapter, tool and arguments.

For file connectors, `harnessCapabilities.file_write` can bind an existing MCP writer to its destination argument. For example, `{"tool":"store_file","destination_arg":"path"}` identifies a writer that takes a string path. Include `write` in the connector’s operations when the connection supports writing. AnnaCode checks the discovered schema and the exact path against the selected route before requesting approval. A read-only connection can use the same binding to keep the writer out of discovery. Attaching a copy from another environment leaves its original untouched.

For read-back after an uncertain write, add `"read_back":{"tool":"read_file","target_arg":"path"}` inside `file_write` and include `read` in the connector’s operations. AnnaCode temporarily restricts the affected destination to that reader. A public HTTPS destination can also use the built-in reader for the exact URL. Review what the read returned, then enter `/resolve-source <exact target>` to close the target hold. Any later write still uses the normal approval checks.

For binary copies, add `"base64_arg":"data"` to the binding, using the actual name of the writer’s string payload field. AnnaCode exposes an `attachment_id` to the model and resolves that ID against the chat’s saved attachments. After approval, the connector receives the original bytes encoded as standard base64. After writing, the connector must reopen the destination and return MCP `structuredContent` with the exact `destination` string, the integer `bytes` count, and the hex `sha256` of the bytes read back. AnnaCode compares all three to the requested transfer. A missing or mismatched receipt leaves the write unresolved and blocks another attempt in the same turn.

## Protect a remote file from concurrent changes

For file connectors, `harnessCapabilities.file_write` can bind an existing MCP writer to its destination argument. For example, `{"tool":"store_file","destination_arg":"path"}` identifies a writer that takes a string path. Include `write` in the connector’s operations when the connection supports writing. AnnaCode checks the discovered schema and the exact path against the selected route before requesting approval. A read-only connection can use the same binding to keep the writer out of discovery. Attaching a copy from another environment leaves its original untouched.

For a connector with **conditional writes**, add `"revision_arg":"if_match"` alongside `"read_back":{"tool":"read_file","target_arg":"path"}`. Its reader must return a string in `structuredContent.revision`. Its writer must expose the named string argument and atomically reject outdated versions, returning `structuredContent.conflict: true` without modifying the file. AnnaCode requires a read of the exact destination in the current turn, attaches that revision to the approval and blocks a second write after a conflict. Compare the updated original with your draft before requesting a new save. Connectors without this contract do not gain server-side conflict protection.
