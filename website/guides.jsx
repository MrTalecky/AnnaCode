import { Blastcheck } from './blastcheck.jsx';
import { Documentation } from './documentation.jsx';
import { desktopGuide, dmg, dmgName, dmgSha256, previewVersion, guideLinks, release, repository } from './site.js';

function Install() {
  return <>
    <p>Download the AnnaCode macOS preview for Apple Silicon, or build the open-source desktop app from GitHub.</p>
    <a className="download-button" href={dmg}>Download for Mac</a>
    <p>New in {previewVersion} · Open Settings → Appearance to try Anna, warm Paper or cool Slate. Each works in light and dark mode and follows the same colors across chats, files and Design. <a href="/#workspace">Explore the updated screens</a>.</p>
    <h2>Install the Apple Silicon preview</h2>
    <ol>
      <li>Download the DMG and its SHA-256 checksum from the <a href={release}>preview release</a>. Save both in the same folder and verify the download there.</li>
      <li>Open the DMG, drag the app to Applications, and launch it.</li>
      <li>The preview is signed for development and has yet to be notarized by Apple. If macOS blocks launch and you trust the verified download, follow the <a href="https://support.apple.com/en-us/102445">first-launch instructions from Apple</a>.</li>
    </ol>
    <pre><code>{`shasum -a 256 -c ${dmgName}.sha256`}</code></pre>
    <p>SHA-256 for AnnaCode {previewVersion}</p>
    <code className="checksum">{dmgSha256}</code>
    <p>Python, GEPA and HALO are bundled in this preview. Running a paid experiment is optional. <a href={desktopGuide + '#gepa-and-halo'}>Review the limits</a> before you start.</p>
    <h2>Update an existing installation</h2>
    <p>If you have 0.1.2 or earlier, quit AnnaCode and install this DMG once. Starting with 0.1.3, open Settings → Updates to install future releases and restart AnnaCode.</p>
    <h2>Build from source</h2>
    <p>The <a href={repository + '#from-source'}>GitHub README</a> lists prerequisites and the install command, including an installation prompt you can give to a coding agent with shell access.</p>
    <h2>Connect a model</h2>
    <p>Open <strong>Model settings</strong>, choose your provider and model, and select <strong>Test connection</strong>. See <a href={guideLinks.models}>model setup</a> for Ollama, LM Studio and compatible APIs.</p>
  </>;
}

function Models() {
  return <>
    <p>AnnaCode runs the same coding workflow with models from Anthropic, OpenAI and providers offering an OpenAI-compatible Chat Completions API. Ollama and LM Studio can serve models on your Mac.</p>
    <h2>Connect a local model</h2>
    <ol>
      <li>Start Ollama or turn on the local server in LM Studio. Make a model with tool calling available if you want to use Code mode.</li>
      <li>Open <strong>Model settings</strong> in AnnaCode and choose your provider. The default Ollama base URL is <code>http://127.0.0.1:11434/v1</code>. LM Studio defaults to <code>http://127.0.0.1:1234/v1</code>. Use the address shown by your server if it differs.</li>
      <li>Enter the model ID shown by your server, then select <strong>Test connection</strong>. AnnaCode checks streamed text and tool calling separately. Use Chat only with a text-only model or endpoint.</li>
    </ol>
    <h2>Connect a cloud model or gateway</h2>
    <p>Use the OpenAI or Anthropic preset for their native APIs. For a gateway such as OpenRouter, choose the OpenAI-compatible option and enter the provider's HTTPS base URL, model ID and API key if required. The selected model and provider must both support the features you use.</p>
    <h2>Where your data goes</h2>
    <p>AnnaCode saves chats and workspace state on your Mac and stores saved API keys in macOS Keychain. Model requests include your prompt and relevant project context and go to the endpoint you select. Connected tools may use their own services.</p>
    <p><a href={desktopGuide + '#model-connections'}>Read the full model connection guide</a></p>
  </>;
}

function ParallelSessions() {
  return <>
    <p>Run two Code sessions with separate conversations and composers. Keep independent agents' edits isolated in Git worktrees and review their diffs before combining changes.</p>
    <h2>Open two sessions side by side</h2>
    <ol>
      <li>Open a Code session and attach a project folder.</li>
      <li>Choose <strong>Workspace panels → Split-screen…</strong> and select a second Code session. It can belong to a different project.</li>
      <li>Give each session an independent task. When both agents will edit the same Git repository, create a worktree for each session from the toolbar before sending the first request.</li>
      <li>Review the proposed changes in the Git panel. For exploration before edits, enable <strong>Plan</strong> to work with read-only tools.</li>
    </ol>
    <figure>
      <img src="/images/v0110/anna-split-light-preview.webp" alt="Two AnnaCode Code sessions side by side, each with its own conversation and composer" width="1440" height="900" decoding="async" />
    </figure>
    <h2>Preview and check the result</h2>
    <p>Ask the agent to start the project's development server on loopback. Review the launch command in the approval, then use <strong>Live Preview</strong> to check desktop and mobile layouts. You can send a selected page element and screenshot back to an image-capable model.</p>
    <p><a href={desktopGuide + '#live-preview-in-code'}>Read the full Live Preview guide</a></p>
    <h2>Coordinate work inside a project</h2>
    <p>The current source can split a request into threads for independent deliverables and schedule recurring tasks from the project chat. Scheduled work runs while AnnaCode is open.</p>
    <p><a href={desktopGuide + '#sidebar'}>Read the project workspace guide</a></p>
  </>;
}

function Privacy() {
  return <>
    <p>AnnaCode measures app activations, app starts, website visits and download clicks to understand product use.</p>
    <h2>App statistics</h2>
    <p>A build with statistics enabled sends a random installation ID, a random event ID, the app version and whether the app already had local data. First activation is recorded once. Subsequent launches let us count active installations by day. Turn this off in Settings → Privacy → Anonymous app statistics.</p>
    <p>These are installation counts. A download does not prove installation, and an installation does not identify a person. Reinstalling after deleting local data creates a new ID.</p>
    <h2>Task checks and optional experiments</h2>
    <p>Blastcheck compares file changes and recorded checks locally. In Settings → Experiments, you can separately authorize a paid GEPA and HALO run through OpenRouter. The default input is synthetic. You can also preview and include up to 40 event categories from one Code chat, in order. This excludes chat text, paths, commands and tool output.</p>
    <p>Experiment reports and logs are stored on your Mac separately from chat history. Deleting a chat clears its instruction override and leaves experiment reports in place. <a href={desktopGuide + '#gepa-and-halo'}>Read about experiment data and limits</a>.</p>
    <h2>Website statistics</h2>
    <p>We count page views and clicks on the Mac DMG download link using a random browser ID stored in local storage. We record only the named site page. We exclude query strings, referrers, browser fingerprints and cross-site tracking. Use the statistics button in the footer to turn this off. Do Not Track and Global Privacy Control are respected.</p>
    <h2>Data and infrastructure</h2>
    <p>Statistics payloads exclude chats, prompts, project files, paths, account details and API keys. The collector stores the allowed event fields. It does not record IP addresses in the event database. Hosting providers necessarily receive network requests and may keep their own operational logs.</p>
    <p>Statistics IDs are pseudonymous. They let us recognize an installation or browser without an account. Counts can include automated or repeated activity and do not establish the number of people using AnnaCode.</p>
    <p><a href={repository + '/issues'}>Contact the project about privacy</a></p>
  </>;
}

export const guides = [
  { path: "/docs/blastcheck/", title: "Verify Code tasks with Blastcheck", description: "Declare allowed files, require exact checks, and read the local evidence in an AnnaCode Task check report.", Content: Blastcheck },
  { path: guideLinks.docs, title: "AnnaCode documentation", description: "Get started with AnnaCode using step-by-step guides, example prompts and screenshots for Chat, Code, Design and plugins.", Content: Documentation },
  { path: '/privacy/', title: 'Privacy and anonymous statistics', description: 'What AnnaCode counts, what is excluded, and how to turn statistics off.', Content: Privacy },
  { path: guideLinks.download, title: 'Download AnnaCode for macOS', description: 'Install the Apple Silicon preview, verify the DMG, or build AnnaCode from source.', Content: Install },
  { path: guideLinks.models, title: 'Connect local and cloud models', description: 'Set up Ollama, LM Studio, OpenAI, Anthropic, or an OpenAI-compatible provider in AnnaCode.', Content: Models },
  { path: guideLinks.sessions, title: 'Run AI coding sessions in parallel', description: 'Open two AnnaCode sessions side by side, isolate edits with Git worktrees, and verify changes in Live Preview.', Content: ParallelSessions },
];

export function GuidePage({ guide: { title, Content } }) {
  return <>
    <a className="skip" href="#main">Skip to content</a>
    <header className="top"><nav className="wrap nav" aria-label="Main navigation">
      <a className="brand" href="/"><img src="/images/annacode-mac.png" alt="" width="40" height="40" />AnnaCode</a>
      <div className="nav-links"><a className="docs-link" href={guideLinks.docs}>Docs</a><a href="/#workspace">Workspace</a><a href={guideLinks.download}>Install</a></div>
      <a className="source-link" href={repository}>GitHub</a>
    </nav></header>
    <main id="main" className="wrap guide-content">
      <h1>{title}</h1>
      <Content />
    </main>
    <footer className="wrap footer"><a className="brand" href="/"><img src="/images/annacode-mac.png" alt="" width="40" height="40" />AnnaCode</a><div>
      <a href={guideLinks.docs}>Documentation</a><a href={guideLinks.models}>Model setup</a><a href={guideLinks.sessions}>Parallel sessions</a><a href="/llms.txt">For AI agents</a><a href="/privacy/">Privacy</a>
    </div></footer>
  </>;
}
