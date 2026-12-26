import { desktopGuide, dmg, dmgName, dmgSha256, previewVersion, guideLinks, release, repository } from './site.js';

function Install() {
  return <>
    <p>Download the AnnaCode macOS preview for Apple Silicon, or build the open-source desktop app from GitHub.</p>
    <a className="download-button" href={dmg}>Download for Mac</a>
    <p>New in {previewVersion} · <a href="/docs/code/#recover-after-a-connection-loss">Recover after a connection loss</a> and <a href="/docs/code/#verify-an-interrupted-save">verify an interrupted save</a>. Long conversations load in smaller batches. <a href="/docs/visuals/">Explore the updated charts and diagrams</a>.</p>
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
  { path: '/privacy/', title: 'Privacy and anonymous statistics', description: 'What AnnaCode counts, what is excluded, and how to turn statistics off.', Content: Privacy },
  { path: guideLinks.download, title: 'Download AnnaCode for macOS', description: 'Install the Apple Silicon preview, verify the DMG, or build AnnaCode from source.', Content: Install },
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
