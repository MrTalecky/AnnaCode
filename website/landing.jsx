import { useLayoutEffect, useRef, useState } from 'react';
import * as Tabs from '@radix-ui/react-tabs';
import { animate } from 'motion/mini';
import {
  ArrowDown, ArrowDownToLine, ArrowUpRight, Braces, ChevronDown, CirclePlay,
  FolderOpen, GitBranch, Layers3, MessageSquare, Moon, PanelsTopLeft, Sun,
} from 'lucide-react';

import { desktopGuide, dmg, guideLinks, release, repository } from './site.js';
const scenarios = [
  { id: 'chat', label: 'Answers', icon: MessageSquare, light: 'v016-chat-light', dark: 'v016-chat-dark', alt: 'AnnaCode answers a technical question with a comparison table', caption: 'Ask a technical question and get a structured answer in the workspace.' },
  { id: 'code', label: 'Code', icon: Braces, light: 'v016-code-light', dark: 'v016-code-dark', alt: 'AnnaCode Code session with a Git diff and test results', caption: 'Read project files, review Git diffs, and verify changes in Code.' },
  { id: 'split', label: 'Split', icon: PanelsTopLeft, light: 'v016-split-light', dark: 'v016-split-dark', alt: 'Two AnnaCode coding sessions with separate conversations and composers', caption: 'Run two Code sessions side by side, each with its own conversation and composer.' },
  { id: 'diagram', label: 'Diagrams', icon: GitBranch, light: 'v016-diagram-light', dark: 'v016-diagram-dark', alt: 'AnnaCode diagram of checkout, payment and fulfillment', caption: 'Explore a process in an interactive diagram with selectable steps.' },
  { id: 'chart', label: 'Charts', icon: Layers3, light: 'v016-chart-light', dark: 'v016-chart-dark', alt: 'Two-series line chart in an AnnaCode chat', caption: 'Compare trends with labeled axes and series controls.' },
  { id: 'candles', label: 'OHLC', icon: Layers3, light: 'v016-candles-light', dark: 'v016-candles-dark', alt: 'Candlestick chart showing sample opening, high, low and closing prices', caption: 'Examine OHLC candles and individual sessions using sample data.' },
  { id: 'dashboard', label: 'Dashboard', icon: PanelsTopLeft, light: 'v016-dashboard-light', dark: 'v016-dashboard-dark', alt: 'Operations dashboard with shared week and region filters', caption: 'Update metrics and charts together with shared filters.' },
];
const features = [
  { icon: Braces, title: 'Choose your model and provider', text: 'Use Claude through Anthropic, GPT through OpenAI, or an OpenAI-compatible provider such as OpenRouter. Run local models with Ollama or LM Studio.', link: guideLinks.models, label: 'Connect a model' },
  { icon: GitBranch, title: 'Run agents in parallel', text: 'Open two Code sessions side by side or delegate independent tasks to agents in separate Git worktrees. Plan in read-only mode, inspect diffs, and approve changes.', link: guideLinks.sessions, label: 'Try parallel sessions' },
  { icon: CirclePlay, title: 'Verify against the original task', text: 'Ask AnnaCode to run its built-in independent review agent. It checks the proposed result against your request and available evidence, including the Git diff and test results when present.' },
  { icon: CirclePlay, title: 'Build and verify in the browser', text: 'Preview a local site alongside the chat, check desktop and mobile layouts, and send a selected page element to an image-capable model.' },
  { icon: FolderOpen, title: 'Keep context with the project', text: 'Share instructions, reference files and memory across project chats. Open code, documents and HTML prototypes alongside the conversation.' },
  { icon: Layers3, title: 'Bring your skills, plugins and tools', text: 'Import SKILL.md folders and supported Claude Code-style plugins. Connect MCP servers and inspect tool calls in the activity trace.', link: desktopGuide + '#skills-and-mcp', label: 'Read the extensions guide' },
];
const faq = [
  ['Which Macs can run the preview?', 'The downloadable preview is for Apple Silicon. The installation guide covers first launch and the source build.', guideLinks.download, 'Installation guide'],
  ['Can I use a local model?', 'Yes. Use Ollama, LM Studio, or a local OpenAI-compatible server. Code needs a model and endpoint that support tool calls.', guideLinks.models, 'Local model setup'],
  ['Is AnnaCode free?', 'Yes. AnnaCode is free and open source under the MIT license. Local models run on your hardware, and cloud API providers may charge for usage.'],
];

function Brand() {
  return <a className="brand" href="#" aria-label="AnnaCode home">
    <span className="brand-icon"><Layers3 size={20} aria-hidden="true" /></span>AnnaCode
  </a>;
}

function Download() {
  return <a className="download-button" href={dmg}>
    <ArrowDownToLine size={17} aria-hidden="true" /> Download for Mac
  </a>;
}

function Screenshot({ image, scenario, initial }) {
  const frame = useRef(null);
  useLayoutEffect(() => {
    if (initial || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return;
    const transition = animate(frame.current, { opacity: [.68, 1], transform: ['translateY(3px)', 'translateY(0px)'] }, { duration: .22, ease: [.22, 1, .36, 1] });
    return () => transition.stop();
  }, [image, initial]);

  const imagePath = './images/' + image;

  return <a className="screenshot" ref={frame} href={imagePath + '-retina.png'} aria-label={'Open full-size ' + scenario.label + ' screenshot'}>
    <img src={imagePath + '-preview.webp'}
      srcSet={`${imagePath}-mobile.webp 720w, ${imagePath}-preview.webp 1440w, ${imagePath}-retina.webp 2880w`}
      sizes="(max-width: 760px) calc(100vw - 2rem), (max-width: 1410px) 92vw, 81rem"
      alt={scenario.alt} width={1440} height={900}
      fetchPriority={initial ? 'high' : 'auto'} decoding={initial ? 'auto' : 'async'} />
  </a>;
}

function Workspace() {
  const [active, setActive] = useState('chat');
  const [dark, setDark] = useState(false);
  const [interacted, setInteracted] = useState(false);

  return <section id="workspace" className="wrap workspace" aria-label="Explore the AnnaCode workspace">
    <Tabs.Root className="workbench" value={active} onValueChange={value => { setActive(value); setInteracted(true); }} activationMode="manual">
      <div className="workbench-toolbar">
        <Tabs.List className="workspace-tabs" aria-label="Workspace views">
          {scenarios.map(({ id, label, icon: Icon }) => <Tabs.Trigger key={id} value={id}>
            <Icon size={17} aria-hidden="true" /> <span>{label}</span>
          </Tabs.Trigger>)}
        </Tabs.List>
        <div className="workbench-controls">
          {scenarios.find(scenario => scenario.id === active)?.dark && <button className="theme-toggle" type="button" aria-label="Dark screenshot"
            aria-pressed={dark} onClick={() => { setDark(value => !value); setInteracted(true); }}>
            {dark ? <Moon size={16} aria-hidden="true" /> : <Sun size={16} aria-hidden="true" />}
            {dark ? 'Dark' : 'Light'}
          </button>}
        </div>
      </div>
      {scenarios.map(scenario => {
        const image = (dark && scenario.dark) || scenario.light;
        return <Tabs.Content key={scenario.id} value={scenario.id} className="workspace-panel">
          {active === scenario.id && <figure>
            <Screenshot image={image} scenario={scenario} initial={!interacted} />
            <figcaption>{scenario.caption} <a href={'./images/' + image + '-retina.png'}>Full size <ArrowUpRight size={14} aria-hidden="true" /></a></figcaption>
          </figure>}
        </Tabs.Content>;
      })}
    </Tabs.Root>
  </section>;
}

export function Landing() {
  return <>
    <a className="skip" href="#main">Skip to content</a>
    <header className="top"><nav className="wrap nav" aria-label="Main navigation">
      <Brand />
      <div className="nav-links"><a href="#workspace">Workspace</a><a href={guideLinks.download}>Install</a></div>
      <a className="source-link" href={repository}>GitHub <ArrowUpRight size={16} aria-hidden="true" /></a>
    </nav></header>
    <main id="main">
      <section className="hero wrap" aria-labelledby="headline">
        <h1 id="headline">Your coding agents. <span>Your choice of model.</span></h1>
        <div className="hero-copy">
          <p>A free, open-source macOS app for a Claude Code-style workflow with your choice of compatible models. Run agents side by side and ask a built-in independent reviewer to check the work against your original task.</p>
          <div className="hero-actions"><Download /><a href="#workspace" className="explore-link">Explore the workspace <ArrowDown size={16} aria-hidden="true" /></a></div>
          <p className="download-note">macOS preview for Apple Silicon <a href={guideLinks.download}>First-launch instructions <ArrowUpRight size={13} aria-hidden="true" /></a></p>
        </div>
      </section>
      <Workspace />
      <section className="capabilities wrap" aria-labelledby="product-heading">
        <h2 id="product-heading">What you can do with AnnaCode</h2>
        <div className="capability-list">{features.map(({ icon: Icon, title, text, link, label }) =>
          <article key={title}><Icon className="capability-icon" size={22} aria-hidden="true" /><div><h3>{title}</h3><p>{text}</p>{link && <a className="feature-link" href={link}>{label} <ArrowUpRight size={14} aria-hidden="true" /></a>}</div></article>)}</div>
      </section>
      <section id="install" className="install" aria-labelledby="install-heading">
        <div className="wrap install-inner"><div><h2 id="install-heading">Ready for your next project?</h2><p>Get the macOS preview or build AnnaCode from source.</p></div>
          <div className="install-links"><Download /><a href={repository + '#install-on-macos'}>Build from source <ArrowUpRight size={15} aria-hidden="true" /></a></div>
        </div>
      </section>
      <section className="faq wrap" aria-labelledby="faq-heading">
        <h2 id="faq-heading">Before you install</h2>
        <div>{faq.map(([question, answer, link, label]) => <details key={question}>
          <summary>{question}<ChevronDown size={18} aria-hidden="true" /></summary>
          <p>{answer} {link && <a href={link}>{label} <ArrowUpRight size={13} aria-hidden="true" /></a>}</p>
        </details>)}</div>
      </section>
    </main>
    <footer className="wrap footer"><Brand /><div><a href={repository}>Source</a><a href={release}>Release notes</a><a href="/llms.txt">For AI agents</a><a href="/privacy/">Privacy</a><a href={repository + '/blob/main/LICENSE'}>MIT License</a></div></footer>
  </>;
}
