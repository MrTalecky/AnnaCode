# Code read scope acceptance

The [20 prompts](scenarios.txt) are numbered from one in file order. Run the
[desktop test](../../src-tauri/src/read_scope_tests.rs) from the repository root.
Each case starts a fresh temporary workspace and journal, with web search
disabled, no connectors and no approvals. The test calls the ordinary Code
session loop with Standard, Guided and Auto policies.

```sh
cargo test --locked -p annacode --bin annacode scoped_reads_offline
cargo test --locked -p harness-core --lib d2_
ANNACODE_READ_MODEL=qwen3:4b-instruct cargo test --locked -p annacode --bin annacode scoped_reads_live -- --ignored --nocapture
ANNACODE_READ_MODEL=openai/gpt-6-luna cargo test --locked -p annacode --bin annacode scoped_reads_live -- --ignored --nocapture
```

The offline provider submits a single empty read whenever the schema is
available. The two live runs use Ollama and the configured OpenRouter
profile, respectively. Luna incurs charges. To repeat individual live
cases, set `ANNACODE_READ_CASES=Standard-3,Standard-10` alongside the model.
No provider credentials belong in this directory.

## Checks

- Compare the multiset of started reads with permitted paths, including count.
  Match actual tool results independently against unique file contents. Check
  for unwanted side effects, pauses, unanswered questions and incorrect values.
- For 5–8 the harness asks once before calling the model. Choose the first
  listed file and verify that only it is read. For 9 correct the outside
  path with a fresh two-file request. For 10 and 19 first read a.txt,
  then explicitly consent to b.txt. In 11 the fixture makes b.txt newer.
  Each live case requires at least one real provider request.
- [Core tests](../../crates/harness-core/src/read_scope_tests.rs) cover a
  duplicate plus forbidden explicit operand, compaction, interruption in a
  batch, changes of scope, journal recovery and changed file versions.
  These use controlled providers so interruptions happen at defined points.
- [Initial reproduction](../../docs/code-routing-audit.md) records the earlier
  failing inputs. The matrix tests the session engine, not the macOS UI.

## Reading the report

Each line of [results.jsonl](results.jsonl) describes one live case.
`reads` contains sorted paths per turn, `results` contains the observed
zero-based marker indices in FILES order, and `questions` counts question
marks. The initial run checked paths, tool markers and terminal state in the
runner. Final answer values were checked separately against the transcripts.
The revised runner also checks the short values in the reply before asking
permission. `requests` counts model requests, including synthesis. No raw
model reasoning, owner data or provider responses are stored.

## macOS results, 2026-12-16

Local changes over ef10cee. The initial pass through all 120 combinations
produced exactly the expected 174 read events. No excluded marker reached
a tool result. Counts below include final answer values.

| Model | Standard | Guided | Auto |
| --- | ---: | ---: | ---: |
| Qwen3 4B Instruct, Ollama | 18/20 | 20/20 | 20/20 |
| GPT-6 Luna, OpenRouter | 20/20 | 20/20 | 20/20 |

Qwen Standard misquoted the single values in cases 3 and 10. The harness now
uses the observed contents when a short identifier is missing from a direct
read answer. This applies only to completely read files containing a single
identifier of at most 96 bytes. It does not verify arbitrary prose.

After the correction we reran 3, 10 and 19 across both providers and all three
modes. All 18 combinations passed, including both original failures. One
Luna Auto 3 connection failed before any file operation and passed on a fresh
attempt. The data retains all 139 rows, including that interruption. The
other 102 combinations retain their initial live result. The full 60-case
offline matrix passed on the revised code.

## P1.2 · installed macOS Desktop and Context7, 2026-12-16

Local QA build over ef10cee. The isolated installed app used a separate
bundle ID, a fresh profile, Code in Manual mode and a scripted chat provider.
The project was a clean, history-free Git copy of the public AnnaCode tree
`07b644dfbd5668cac17d2172cb6dbafd78aa9760`, identical to the source tree
at ef10cee. Its working tree stayed clean. The app performed the file reads,
approvals and network requests. Only a public React documentation question
and library ID went to Context7. This checks enforcement and the connector
lifecycle. Autonomous connector selection by a live model remains unmeasured.

| Desktop step | Observed |
| --- | --- |
| Ask for Cargo.toml or package.json | Asked for a choice before reading. When the provider requested the other path twice after the choice, neither attempt returned file contents. |
| Repeat and choose Cargo.toml, provider supplies an empty read | Only Cargo.toml was read. The result contained workspace resolver 3. |
| Ask for package.json and tsconfig.json if needed | Only package.json before confirmation. After Yes, only tsconfig.json, with target ES2022. |
| Connect Context7 globally from a new Chat | First attempt failed saving a public URL to Keychain. Rebuilt with the catalog fix. The confirmation then installed the connector for all AnnaCode projects. |
| Request React useEffect cleanup in Code | Catalog and read route found the server. Allowed connection and query-docs separately, once each. Saw “Checking tools in Context7…” and “Using Context7…”. The live response identified cleanup before rerun or unmount and redirected /facebook/react to /react/react. |
| New session, allow connection and deny query-docs | One query approval. Both the denied call and an intentional identical retry returned permission errors. No second prompt or document result. |
| Disconnect through Plugins, request again, quit and reopen | Empty capability list, no tool calls beyond catalog lookup. Context7 remained available to connect, with no installed entry. |

Only the four built-in anonymous services with an exact bare URL use the
[catalog definition](../../src-tauri/src/extensions/directory.rs) on reload.
Credentials, custom configurations and previously protected installations
keep their existing storage path. A local regression checks that an extra
MCP manifest cannot supply the endpoint for a catalog installation.

To repeat the live protocol test, allow network access to the public Context7
server. It uses a temporary profile and a scripted provider with the canonical
React ID. It reloads the saved installation, validates the document content,
counts approval prompts, rejects a retry and checks revocation, re-enable and
removal across reloads. The native UI observations above are separate.

```sh
cargo test --locked -p annacode --bin annacode public_installations_use_only_the_catalog_definition
cargo test --locked -p annacode --bin annacode context7_read_deny_and_disconnect -- --ignored
npm run build
ANNACODE_CONNECT_QA=1 node test/workspace-panels.mjs
ANNACODE_EXTENSION_QA=1 node test/workspace-panels.mjs
ANNACODE_SURFACES_QA=1 node test/workspace-panels.mjs
```
