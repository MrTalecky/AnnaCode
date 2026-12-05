import { useLayoutEffect, useRef, useState } from 'react';
import * as Tabs from '@radix-ui/react-tabs';
import { animate } from 'motion/mini';
import {
  ArrowDown, ArrowDownToLine, ArrowUpRight, Braces, ChevronDown, CirclePlay,
  FolderOpen, GitBranch, Layers3, Moon, PanelsTopLeft, Sun,
} from 'lucide-react';

const repository = 'https://github.com/MrTalecky/AnnaCode';
const release = repository + '/releases/tag/v0.1.0';
const dmg = repository + '/releases/download/v0.1.0/AnnieCode_0.1.0_arm64-local.dmg';
const scenarios = [
  { id: 'projects', label: 'Projects', icon: FolderOpen, light: 'projects-light', dark: 'projects-dark', alt: 'AnnaCode project conversation next to the Threads panel', caption: 'Project conversations, context, and threads in one place.' },
  { id: 'split', label: 'Split sessions', icon: PanelsTopLeft, light: 'split', alt: 'Two AnnaCode coding sessions with separate conversations and composers', caption: 'Two sessions with their own context and composer.' },
  { id: 'preview', label: 'Live Preview', icon: CirclePlay, light: 'preview', alt: 'AnnaCode conversation beside the local website running in Live Preview', caption: 'Review a running local site beside the conversation.' },
];
const features = [
  { icon: Braces, title: 'Choose your model', text: 'Connect OpenAI, Anthropic, or an OpenAI-compatible provider. Use Ollama and LM Studio for local models.' },
  { icon: GitBranch, title: 'Work in parallel', text: 'Run sessions side by side and keep Git work separate with worktrees. Review changes in the workspace.' },
  { icon: Layers3, title: 'Bring your toolkit', text: 'Give projects their own instructions, files, and memory. Reuse skills and connect tools through MCP.' },
];
const faq = [
  ['Which Macs can run the preview?', 'The downloadable preview is for Apple Silicon. See the installation guide for build requirements and first-launch instructions.', release],
  ['Can I use a local model?', 'Yes. Connect a model running in Ollama, LM Studio, or through an OpenAI-compatible local endpoint.'],
  ['Is AnnaCode open source?', 'Yes. The source code and build instructions are available on GitHub under the MIT license.'],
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
  const [active, setActive] = useState('projects');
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
          {active === 'projects' && <button className="theme-toggle" type="button" aria-label="Dark screenshot"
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
      <div className="nav-links"><a href="#workspace">Workspace</a><a href="#install">Install</a></div>
      <a className="source-link" href={repository}>GitHub <ArrowUpRight size={16} aria-hidden="true" /></a>
    </nav></header>
    <main id="main">
      <section className="hero wrap" aria-labelledby="headline">
        <h1 id="headline">Your coding agents, <span>side by side.</span></h1>
        <div className="hero-copy">
          <p>A workspace for coding on your Mac. Run parallel sessions, inspect changes, and preview your project with the model you choose.</p>
          <div className="hero-actions"><Download /><a href="#workspace" className="explore-link">Explore the workspace <ArrowDown size={16} aria-hidden="true" /></a></div>
          <p className="download-note">macOS preview for Apple Silicon <a href={release}>First-launch instructions <ArrowUpRight size={13} aria-hidden="true" /></a></p>
        </div>
      </section>
      <Workspace />
      <section className="capabilities wrap" aria-labelledby="product-heading">
        <h2 id="product-heading">Make the workspace yours.</h2>
        <div className="capability-list">{features.map(({ icon: Icon, title, text }) =>
          <article key={title}><Icon className="capability-icon" size={22} aria-hidden="true" /><div><h3>{title}</h3><p>{text}</p></div></article>)}</div>
      </section>
      <section id="install" className="install" aria-labelledby="install-heading">
        <div className="wrap install-inner"><div><h2 id="install-heading">Ready for your next project?</h2><p>Get the macOS preview or build AnnaCode from source.</p></div>
          <div className="install-links"><Download /><a href={repository + '#install-on-macos'}>Build from source <ArrowUpRight size={15} aria-hidden="true" /></a></div>
        </div>
      </section>
      <section className="faq wrap" aria-labelledby="faq-heading">
        <h2 id="faq-heading">Before you install</h2>
        <div>{faq.map(([question, answer, link]) => <details key={question}>
          <summary>{question}<ChevronDown size={18} aria-hidden="true" /></summary>
          <p>{answer} {link && <a href={link}>Read the release notes <ArrowUpRight size={13} aria-hidden="true" /></a>}</p>
        </details>)}</div>
      </section>
    </main>
    <footer className="wrap footer"><Brand /><div><a href={repository}>Source</a><a href={release}>Release notes</a><a href={repository + '/blob/main/LICENSE'}>MIT License</a></div></footer>
  </>;
}
