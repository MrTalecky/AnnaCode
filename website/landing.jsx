import { TaskCheck } from './task-check.jsx';
import { useCallback, useEffect, useState, useRef } from 'react';
import { ArrowDownToLine, ArrowUpRight, Braces, ChevronDown, CirclePlay, Play,
  FolderOpen, GitBranch, Layers3, Palette, AppWindow, Monitor } from 'lucide-react';
import { desktopGuide, dmg, guideLinks, release, repository, previewVersion } from './site.js';
import { Frame, Workspace } from './gallery.jsx';
import { scenarios } from './scenes.js';

const features = [
  { icon: Braces, title: 'Choose your model and provider', text: 'Use Claude through Anthropic, GPT through OpenAI, or an OpenAI-compatible provider such as OpenRouter. Run local models with Ollama or LM Studio.', link: guideLinks.models, label: 'Connect a model' },
  { icon: GitBranch, title: 'Run agents in parallel', text: 'Open two Code sessions side by side or delegate independent tasks to agents in separate Git worktrees. Plan in read-only mode, inspect diffs, and approve changes.', link: guideLinks.sessions, label: 'Try parallel sessions' },
  { icon: Palette, title: 'Design from a sketch', text: 'Draw a layout, compare directions on a canvas and select an element to refine its type, color or spacing. Send changes for an interactive prototype back to chat.' },
  { icon: AppWindow, title: 'Try the app inside your chat', text: 'Open an interactive HTML artifact alongside the conversation. Install a supported artifact as an offline Mac app to use it on its own.' },
  { icon: CirclePlay, title: 'Verify against the original task', text: 'Ask AnnaCode to run its built-in independent review agent. It checks the proposed result against your request and available evidence, including the Git diff and test results when present.' },
  { icon: Monitor, title: 'Build and verify in the browser', text: 'Preview a local site alongside the chat, check desktop and mobile layouts, and send a selected page element to an image-capable model.' },
  { icon: FolderOpen, title: 'Keep context with the project', text: 'Share instructions, reference files and memory across project chats. Open code, documents and HTML prototypes alongside the conversation.' },
  { icon: Layers3, title: 'Bring your skills, plugins and tools', text: 'Import SKILL.md folders and supported Claude Code-style plugins. Connect MCP servers and inspect tool calls in the activity trace.', link: '/docs/plugins/', label: 'Read the extensions guide' },
];
const faq = [
  ['Which Macs can run the preview?', 'The downloadable preview is for Apple Silicon. The installation guide covers first launch and the source build.', guideLinks.download, 'Installation guide'],
  ['Can I use a local model?', 'Yes. Use Ollama, LM Studio, or a local OpenAI-compatible server. Code needs a model and endpoint that support tool calls.', guideLinks.models, 'Local model setup'],
  ['What are GEPA and HALO?', 'An optional experiment in Settings. HALO reviews traces for evidence gaps. GEPA tests a proposed instruction on nine synthetic CI scenarios. You can preview anonymous events from one chat before including them. Runs use paid OpenRouter requests and require confirmation. Applying an instruction to your chat is a separate decision.', desktopGuide + '#gepa-and-halo', 'See limits and data use'],
  ['Is AnnaCode free?', 'Yes. AnnaCode is free and open source under the MIT license. Local models run on your hardware, and cloud API providers may charge for usage.'],
];

function Brand() {
  return <a className="brand" href="#" aria-label="AnnaCode home">
    <img src="/images/annacode-mac.png" alt="" width="40" height="40" />AnnaCode
  </a>;
}

function Download() {
  return <a className="download-button" href={dmg}>
    <ArrowDownToLine size={18} aria-hidden="true" /> Download for Mac
  </a>;
}

const highlights = [
  ['Code', 'From source to diff', 'Find a file, inspect a patch, then run another agent alongside it.', ['tree', 'code', 'split']],
  ['Design', 'From sketch to canvas', 'Sketch the layout, compare directions, and fine-tune the details.', ['sketch', 'canvas', 'design']],
  ['Apps', 'From idea to app', 'Try an interactive app or review a document alongside the chat.', ['apps', 'artifacts', 'answers']],
  ['Visuals', 'From data to diagrams', 'Follow a request through a system or compare trends in a dashboard.', ['diagram', 'dashboard', 'chart']],
];

function Highlight({ scheme, story: [name, title, copy, ids], inspect }) {
  const [id, select] = useState(ids[0]);
  const view = scenarios.find(scene => scene.id === id);
  return <article className={'story ' + ids[0]}>
    <h3 className="story-title">{title}</h3>
    <p className="story-copy">{copy}</p>
    <div className="story-tabs" role="group" aria-label={name + ' details'}>
      {ids.map(key => <button key={key} aria-pressed={key === id} onClick={() => select(key)}>
        {scenarios.find(item => item.id === key).label}
      </button>)}
    </div>
    <button className={'detail crop-' + id} aria-label={'Inspect ' + view.label} onClick={event => inspect(id, event)}>
      <Frame scheme={scheme} view={view} dark={name === 'Code'} lazy />
      <span><ArrowUpRight size={17} aria-hidden="true"/></span>
    </button>
  </article>;
}

export function Landing() {
  const [current, setCurrent] = useState(scenarios.findIndex(scene => scene.id === 'canvas'));
  const [scheme, setScheme] = useState('Anna');
  const [dark, setDark] = useState(false);
  const [mode, setMode] = useState(null);
  const opener = useRef(null);
  function openViewer(event, nextMode) {
    opener.current = event.currentTarget;
    setMode(nextMode);
  }
  function closeViewer() {
    setMode(null);
    requestAnimationFrame(() => opener.current?.focus({ preventScroll: true }));
  }
  const choose = useCallback(index => setCurrent((index + scenarios.length) % scenarios.length), []);
  useEffect(() => {
    const keyboard = () => document.body.toggleAttribute('data-keyboard', true);
    const pointer = () => document.body.removeAttribute('data-keyboard');
    document.addEventListener('keydown', keyboard, true);
    document.addEventListener('pointerdown', pointer, true);
    return () => {
      document.removeEventListener('keydown', keyboard, true);
      document.removeEventListener('pointerdown', pointer, true);
    };
  }, []);
  return <>
    <a className="skip" href="#main">Skip to content</a>
    <div className="landscape" aria-hidden="true"/>
    <header className="top"><nav className="wrap nav" aria-label="Main navigation">
      <Brand />
      <div className="nav-links"><a href="#workspace">Workspace</a><a href="#features">Features</a><a href={guideLinks.download}>Install</a><a href="#faq">FAQ</a><a className="docs-link" href={guideLinks.docs}>Docs</a></div>
      <a className="source-link" href={repository}>GitHub <ArrowUpRight size={16} aria-hidden="true" /></a>
    </nav></header>
    <main id="main">
      <section className="hero wrap" aria-labelledby="headline">
        <h1 id="headline">Code. Design. <em>Visualize.</em></h1>
        <p>Run coding agents, prototype interfaces, and explore data in one open-source Mac app. Bring your own AI model.</p>
        <div className="hero-actions"><Download />
          <button className="tour" onClick={event => { choose(0); openViewer(event, 'tour'); }}><Play size={15} fill="currentColor"/> Take a tour</button>
        </div>
        <div className="release-note"><a href={release}>v{previewVersion}</a> <span>·</span> Apple Silicon preview <span>·</span> <a href={guideLinks.download}>Install guide</a></div>
      </section>
      <Workspace scheme={scheme} setScheme={setScheme} current={current} choose={choose} mode={mode} openViewer={openViewer} closeViewer={closeViewer} dark={dark} setDark={setDark} />
      <section className="wrap latest-views" aria-labelledby="latest-title">
        <h2 id="latest-title">Plugins, skills and agent routing</h2>
        <div>{[
          ['plugins', 'Browse connectors', 'connectors'],
          ['skills', 'Start with a skill template', 'plugins'],
          ['routing', 'Choose models by role', 'parallel-sessions'],
        ].map(([image, label, guide]) => <a key={image} href={`/docs/${guide}/`}>
          <img loading="lazy" src={`/images/v0132/${image}.webp`} alt="" />
          {label} <ArrowUpRight size={14} aria-hidden="true"/>
        </a>)}</div>
      </section>
      <section id="features" className="wrap highlights" aria-labelledby="features-title">
        <h2 id="features-title">A closer look.</h2>
        <div className="stories">{highlights.map(story =>
          <Highlight scheme={scheme} key={story[0]} story={story} inspect={(id, event) => {
            setDark(story[0] === 'Code');
            choose(scenarios.findIndex(item => item.id === id)); openViewer(event, 'inspect');
          }}/>
        )}</div>
      </section>
      <TaskCheck />
      <section className="wrap capabilities" aria-labelledby="product-heading">
        <h2 id="product-heading">Inside AnnaCode</h2>
        <div className="capability-list">{features.map(({ icon: Icon, title, text, link, label }) =>
          <article key={title}><Icon className="capability-icon" size={22} aria-hidden="true" /><div><h3>{title}</h3><p>{text}</p>{link && <a className="feature-link" href={link}>{label} <ArrowUpRight size={14} aria-hidden="true" /></a>}</div></article>)}</div>
      </section>
      <section id="faq" className="faq wrap" aria-labelledby="faq-heading">
        <h2 id="faq-heading">Before you install</h2>
        <div>{faq.map(([question, answer, link, label]) => <details key={question}>
          <summary>{question}<ChevronDown size={18} aria-hidden="true" /></summary>
          <p>{answer} {link && <a href={link}>{label} <ArrowUpRight size={13} aria-hidden="true" /></a>}</p>
        </details>)}</div>
      </section>
      <section id="install" className="install"><div className="wrap install-inner">
        <img src="/images/annacode-mac.png" alt="" width="82" height="82" loading="lazy" />
        <h2>AnnaCode for Mac</h2>
        <div className="hero-actions"><Download /><a href={repository + '#from-source'}>Build from source <ArrowUpRight size={16}/></a></div>
      </div></section>
    </main>
    <footer className="wrap footer"><Brand /><div><a href={guideLinks.docs}>Documentation</a><a href={repository}>Source</a><a href={release}>Release notes</a><a href="/llms.txt">For AI agents</a><a href="/privacy/">Privacy</a><a href={repository + '/blob/main/LICENSE'}>MIT License</a></div></footer>
  </>;
}
