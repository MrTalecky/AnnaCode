import { useState } from 'react';
import * as Tabs from '@radix-ui/react-tabs';
import { MotionConfig, motion } from 'motion/react';
import {
  ArrowDownToLine, ArrowDownRight, ArrowUpRight, Braces, ChevronDown, CirclePlay,
  FolderOpen, GitBranch, Layers3, Monitor, Moon, PanelsTopLeft, Sun,
} from 'lucide-react';

const repository = 'https://github.com/MrTalecky/AnnaCode';
const release = repository + '/releases/tag/v0.1.0';
const dmg = repository + '/releases/download/v0.1.0/AnnieCode_0.1.0_arm64-local.dmg';
const scenarios = [
  { id: 'projects', label: 'Projects', icon: FolderOpen, light: 'projects-light.png', dark: 'projects-dark.png', alt: 'AnnaCode project conversation next to the project’s Threads panel', caption: 'Project conversations, context, and threads in one place.' },
  { id: 'split', label: 'Split sessions', icon: PanelsTopLeft, light: 'split.png', alt: 'Two AnnaCode coding sessions with separate conversations and composers', caption: 'Two sessions with their own context and composer.' },
  { id: 'preview', label: 'Live Preview', icon: CirclePlay, light: 'preview.png', alt: 'AnnaCode conversation beside the local website running in Live Preview', caption: 'Review a running local site beside the conversation.' },
];

const features = [
  { icon: Braces, title: 'Choose your model', text: 'Connect OpenAI, Anthropic, or an OpenAI-compatible provider. Use Ollama and LM Studio for local models.' },
  { icon: GitBranch, title: 'Work in parallel', text: 'Run sessions side by side and keep Git work separate with worktrees. Review changes in the workspace.' },
  { icon: Layers3, title: 'Bring your toolkit', text: 'Give projects their own instructions, files, and memory. Reuse skills and connect tools through MCP.' },
];

function Brand() {
  return <a className="brand" href="#" aria-label="AnnaCode home"><span className="brand-icon"><Layers3 size={19} aria-hidden="true" /></span>AnnaCode</a>;
}

function Download({ secondary = false }) {
  return <a className={'button ' + (secondary ? 'button-outline' : 'button-primary')} href={dmg}><ArrowDownToLine size={17} aria-hidden="true" /> Download for Mac</a>;
}

function Workspace() {
  const [active, setActive] = useState('projects');
  const [dark, setDark] = useState(false);
  return <Tabs.Root id="workspace" className="workspace wrap" value={active} onValueChange={setActive}>
    <div className="demo-toolbar">
      <Tabs.List className="demo-tabs" aria-label="Workspace views">
        {scenarios.map(({ id, label, icon: Icon }) => <Tabs.Trigger key={id} value={id}>
          {active === id && <motion.span layoutId="demo-selection" className="demo-selection" transition={{ type: 'spring', duration: .32, bounce: 0 }} aria-hidden="true" />}
          <span><Icon size={16} aria-hidden="true" />{label}</span>
        </Tabs.Trigger>)}
      </Tabs.List>
      <button className="theme-toggle" type="button" aria-label="Dark screenshot" aria-pressed={dark} disabled={active !== 'projects'} onClick={() => setDark(value => !value)}>
        {dark ? <Moon size={16} aria-hidden="true" /> : <Sun size={16} aria-hidden="true" />}
        <span>{dark ? 'Dark' : 'Light'}</span>
      </button>
    </div>
    {scenarios.map(scenario => {
      const image = './images/' + ((dark && scenario.dark) || scenario.light);
      return <Tabs.Content key={scenario.id} value={scenario.id} className="demo-panel">
        <figure>
          <div className="screenshot-surface">
            <a href={image} aria-label={'Open full-size ' + scenario.label + ' screenshot'}>
              <motion.img key={image} initial={{ opacity: .7 }} animate={{ opacity: 1 }} transition={{ duration: .17 }} src={image}
                alt={scenario.alt} width={scenario.id === 'preview' ? 1200 : 1440} height={scenario.id === 'preview' ? 850 : 900}
                loading={scenario.id === 'projects' ? 'eager' : 'lazy'} fetchPriority={scenario.id === 'projects' ? 'high' : 'auto'} />
            </a>
          </div>
          <figcaption>{scenario.caption} <a href={image}>View screenshot <ArrowUpRight size={13} aria-hidden="true" /></a></figcaption>
        </figure>
      </Tabs.Content>;
    })}
  </Tabs.Root>;
}

const faq = [
  ['Which Macs can run the preview?', 'The downloadable preview is for Apple Silicon. See the installation guide for build requirements and first-launch instructions.'],
  ['Can I use a local model?', 'Yes. Connect a model running in Ollama, LM Studio, or through an OpenAI-compatible local endpoint.'],
  ['Is AnnaCode open source?', 'Yes. The source code and build instructions are available on GitHub under the MIT license.'],
];

export function Landing() {
  return <MotionConfig reducedMotion="user">
    <a className="skip" href="#main">Skip to content</a>
    <header className="top"><nav className="wrap nav" aria-label="Main navigation">
      <Brand />
      <div className="nav-links"><a href="#workspace">Workspace</a><a href="#install">Install</a></div>
      <a className="source-link" href={repository}>GitHub <ArrowUpRight size={15} aria-hidden="true" /></a>
    </nav></header>
    <main id="main">
      <section className="hero wrap" aria-labelledby="headline">
        <div>
          <a className="preview-link" href={release}><span /> macOS preview <ArrowUpRight size={13} aria-hidden="true" /></a>
          <h1 id="headline">A desk for your<br className="desktop-break" /> coding agents<span>.</span></h1>
          <p>Run sessions side by side, see what changed, and preview the result. Bring the model you already use.</p>
          <div className="hero-actions"><Download /><a href="#workspace" className="button button-outline">Explore workspace <ArrowDownRight size={16} aria-hidden="true" /></a></div>
          <div className="download-note"><Monitor size={14} aria-hidden="true" /> Apple Silicon <span aria-hidden="true">·</span> <a href={release}>First-launch instructions</a></div>
        </div>
        <aside className="hero-note">
          <div className="hero-rule" aria-hidden="true" />
          <p>Built for Mac.<br />Open source by design.</p>
          <a href={repository}>MIT licensed <ArrowUpRight size={14} aria-hidden="true" /></a>
        </aside>
      </section>
      <Workspace />
      <section className="product wrap" aria-labelledby="product-heading">
        <h2 id="product-heading">Make the workspace yours.</h2>
        <div className="feature-grid">{features.map(({ icon: Icon, title, text }) =>
          <article key={title}><span className="feature-icon"><Icon size={21} aria-hidden="true" /></span><h3>{title}</h3><p>{text}</p></article>)}</div>
      </section>
      <section id="install" className="install wrap" aria-labelledby="install-heading">
        <div className="install-panel"><div><h2 id="install-heading">Ready for your next project?</h2><p>Get the macOS preview or build AnnaCode from source.</p></div><div className="install-links"><Download /><a href={repository + '#install-on-macos'}>Build from source <ArrowUpRight size={14} aria-hidden="true" /></a></div></div>
      </section>
      <section className="faq wrap" aria-labelledby="faq-heading">
        <h2 id="faq-heading">Before you install</h2>
        <div>{faq.map(([question, answer]) => <details key={question}>
          <summary>{question}<ChevronDown size={17} aria-hidden="true" /></summary><p>{answer}</p>
        </details>)}</div>
      </section>
    </main>
    <footer className="wrap footer"><Brand /><div><a href={repository}>Source</a><a href={release}>Release notes</a><a href={repository + '/blob/main/LICENSE'}>MIT License</a></div></footer>
  </MotionConfig>;
}
