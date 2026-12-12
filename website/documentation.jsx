import { desktopGuide, guideLinks } from './site.js';

const sections = [
  {
    id: 'chat', title: 'Chat and project context', image: 'answers',
    caption: 'An answer with a comparison table and follow-up steps.',
    steps: ['Start a Chat and select a connected model. Use + to attach a file. Choose an image-capable model when attaching screenshots.', 'For recurring work, open a project and add instructions, notes or reference files. Use workspace search to return to a conversation.'],
    prompt: 'Compare the two proposals in the attached notes. Put cost, trade-offs and open questions in a table.',
  },
  {
    id: 'code', title: 'Code, diffs and verification', image: 'code',
    caption: 'A Git diff beside the conversation and test results.',
    steps: ['Open a Code session and attach a local project. Choose a model that supports tool calling. Use Plan mode to review an approach before making edits.', 'Review requested approvals in the conversation. Open the file tree and Git diff to inspect the patch, then review the commands and results in the activity trace.'],
    prompt: 'Find why the cache can stay stale after a refresh. Propose a plan, make the smallest fix after approval, and run the relevant tests.',
    link: [desktopGuide + '#task-check', 'Read about Blastcheck and task verification'],
  },
  {
    id: 'parallel', title: 'Parallel sessions and live preview', image: 'split',
    caption: 'Two Code sessions with independent conversations and composers.',
    steps: ['Open Workspace panels → Split-screen and select another Code session. Drag the divider to resize the panes. Use separate Git worktrees when both sessions need to edit the same repository.', 'Ask the agent to start the project’s local development server. Review the launch approval, then use Live preview to inspect desktop and mobile layouts.'],
    prompt: 'Start the local preview. Check the pricing page at desktop and mobile sizes and report any horizontal overflow.',
    link: [guideLinks.sessions, 'Set up parallel sessions'],
  },
  {
    id: 'design', title: 'Design, sketches and canvas', image: 'canvas',
    caption: 'Six poster concepts arranged on a single Design canvas.',
    steps: ['Open Design and name your project. Describe the brief, attach references or start with a sketch.', 'Open Canvas to arrange pages and compare directions. For interactive HTML, describe the selected changes in chat so the agent can update the source.'],
    prompt: 'Create three poster directions for a botanical exhibition. Use the same event details in each and arrange the concepts side by side.',
    link: [desktopGuide + '#project-context-and-design', 'Read about project context and Design'],
  },
  {
    id: 'artifacts', title: 'Artifacts, apps and diagrams', image: 'diagram',
    caption: 'A flow diagram with a selected node and its connections.',
    steps: ['Ask for a document, an interactive app, a chart or a diagram. Open its artifact in the workspace beside the conversation.', 'For a flow diagram, inspect nodes and their relationships. For a dashboard, give the agent sample data and specify which charts should share filters.'],
    prompt: 'Draw a flow diagram for a map tile request. Include cache hit, cache miss, retry and offline fallback paths.',
    extra: 'Build a dashboard from this CSV with weekly totals and a district filter shared by both charts.',
  },
  {
    id: 'plugins', title: 'Skills and connectors', image: 'plugins',
    caption: 'A connector expanded to show its available tools.',
    steps: ['Open Plugins → Skills and add a reusable workflow. Describe when it should apply and write its instructions in Markdown.', 'Use Plugins → Connectors to inspect a configured MCP server and its tools. Review the tool names before enabling the ones you need.'],
    prompt: 'Use my meeting-notes skill to extract decisions, owners and deadlines from these notes.',
    link: [desktopGuide + '#skills-and-mcp', 'Configure skills and MCP'],
  },
  {
    id: 'appearance', title: 'Appearance and updates', image: 'appearance',
    caption: 'Appearance settings with Anna, Paper and Slate.',
    steps: ['Open Settings → Appearance. Choose Anna, Paper or Slate, then choose Light, Dark or System and set an accent if desired.', 'Use Settings → Updates to check for a new build. Settings → Usage shows the local usage snapshot with filters by session type and model.'],
  },
];

export function Documentation() {
  return <>
    <p>Set up AnnaCode and follow a worked example for Chat, Code, Design, artifacts or plugins. The screenshots use sample projects.</p>
    <section aria-labelledby="quick-start">
      <h2 id="quick-start">Quick start</h2>
      <ol>
        <li><a href={guideLinks.download}>Install AnnaCode on an Apple Silicon Mac</a>.</li>
        <li>Open <strong>Settings → Models &amp; API keys</strong> and <a href={guideLinks.models}>connect a local or cloud model</a>.</li>
        <li>Try a prompt in <strong>Chat</strong>, open a project in <strong>Code</strong>, or create a workspace in <strong>Design</strong>.</li>
      </ol>
    </section>
    <nav className="docs-topics" aria-label="On this page">
      {sections.map(({ id, title }) => <a key={id} href={'#' + id}>{title}</a>)}
    </nav>
    {sections.map(({ id, title, image, caption, steps, prompt, extra, link }) => {
      const screenshot = '/images/v0110/anna-' + image + '-light';
      return <section className="docs-section" key={id} aria-labelledby={id}>
        <h2 id={id}>{title}</h2>
        <ol>{steps.map(step => <li key={step}>{step}</li>)}</ol>
        {prompt && <div className="docs-example"><h3>Example prompt</h3><p>{prompt}</p>{extra && <p>{extra}</p>}</div>}
        <figure>
          <a href={screenshot + '-retina.png'} aria-label={'Open full-size screenshot for ' + title}>
            <img src={screenshot + '-preview.webp'} srcSet={screenshot + '-mobile.webp 720w, ' + screenshot + '-preview.webp 1440w'} sizes="(max-width: 760px) 94vw, 704px" width="1440" height="900" loading="lazy" decoding="async" alt={caption} />
          </a>
          <figcaption>{caption} Click the image to view it full size.</figcaption>
        </figure>
        {link && <p><a href={link[0]}>{link[1]}</a></p>}
      </section>;
    })}
    <p><a href="/#workspace">Explore more screenshots in the interactive gallery</a> · <a href={desktopGuide}>Read the full desktop reference</a></p>
  </>;
}
