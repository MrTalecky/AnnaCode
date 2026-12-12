import { useLayoutEffect, useRef, useState } from 'react';
import * as Tabs from '@radix-ui/react-tabs';
import { animate } from 'motion/mini';
import {
  ArrowDown, ArrowDownToLine, ArrowUpRight, Braces, ChevronDown, CirclePlay,
  FolderOpen, GitBranch, Layers3, MessageSquare, Moon, PanelsTopLeft, Sun,
  GitCompare, FolderTree, PanelRight, LayoutGrid, MousePointer2, Pencil, Palette,
  AppWindow, FileText, Blocks, Workflow, ChartColumn, ChartLine, ChartCandlestick,
} from 'lucide-react';

import { desktopGuide, dmg, guideLinks, release, repository } from './site.js';
const scenarios = [
  { group: 'Code', id: 'code', label: 'Git diff', icon: GitCompare, alt: 'Split Git diff for a map tile cache with a table of test results', caption: 'Compare the patch with the test results before you accept a change.' },
  { group: 'Code', id: 'tree', label: 'Files', icon: FolderTree, alt: 'Project tree with cache.ts open in the source viewer', caption: 'Follow a file from the project tree into its source without leaving the conversation.' },
  { group: 'Code', id: 'panels', label: 'Panels', icon: PanelRight, alt: 'Files above a Git diff in the right sidebar, with projects on the left', caption: 'Keep the project tree and the working diff open in the same sidebar.' },
  { group: 'Code', id: 'split', label: 'Split', icon: PanelsTopLeft, alt: 'Two Code sessions with separate tasks and composers', caption: 'Work on two tasks side by side, each with its own chat and controls.' },
  { group: 'Design', id: 'canvas', label: 'Canvas', icon: LayoutGrid, alt: 'Six exhibition poster concepts arranged on the Design canvas', caption: 'Compare six poster directions on one canvas.' },
  { group: 'Design', id: 'design', label: 'Editor', icon: MousePointer2, alt: 'Wild Forms poster with its headline selected and typography inspector open', caption: 'Select a headline and adjust its typography alongside the design.' },
  { group: 'Design', id: 'sketch', label: 'Sketch', icon: Pencil, alt: 'Annotated website sketch with hero, pricing and FAQ sections', caption: 'Sketch a layout and annotate the sections you want AnnaCode to build.' },
  { group: 'Design', id: 'system', label: 'System', icon: Palette, alt: 'Design system navigation with colors, typography, spacing and components', caption: 'Keep colors, type, spacing and component guidance together.' },
  { group: 'Apps & chat', id: 'apps', label: 'Apps', icon: AppWindow, alt: 'Studio timer with a circular countdown next to its chat', caption: 'Try an interactive HTML app beside the conversation that created it.' },
  { group: 'Apps & chat', id: 'artifacts', label: 'Artifacts', icon: FileText, alt: 'Exhibition brief open beside the chat, with a print schedule and checklist', caption: 'Review a document, its schedule and its checklist next to the original request.' },
  { group: 'Apps & chat', id: 'answers', label: 'Answers', icon: MessageSquare, alt: 'Technical answer comparing map tile caching policies in a table', caption: 'Compare approaches in a table and follow the steps for handling offline requests.' },
  { group: 'Apps & chat', id: 'plugins', label: 'Plugins', icon: Blocks, alt: 'Plugins view with search, filters and a sample documentation connector', caption: 'Find installed tools and filter plugins by category.' },
  { group: 'Data', id: 'diagram', label: 'Diagrams', icon: Workflow, alt: 'Map tile flow diagram with the cache node selected and its connections listed', caption: 'Select a step to inspect its inputs and outputs, then follow the next branch.' },
  { group: 'Data', id: 'dashboard', label: 'Dashboard', icon: ChartColumn, alt: 'Bike share dashboard with shared filters, ride totals and district breakdown', caption: 'Filter a dashboard and compare weekly rides with district totals.' },
  { group: 'Data', id: 'chart', label: 'Charts', icon: ChartLine, alt: 'Two lines comparing weekend bike trips over twelve weeks', caption: 'Compare weekend trends across two routes.' },
  { group: 'Data', id: 'candles', label: 'OHLC', icon: ChartCandlestick, alt: 'Candlestick chart showing daily open, high, low and close values', caption: 'Inspect individual sessions and compare their trading ranges.' },
];
const groups = [...new Set(scenarios.map(scenario => scenario.group))];

const features = [
  { icon: Braces, title: 'Choose your model and provider', text: 'Use Claude through Anthropic, GPT through OpenAI, or an OpenAI-compatible provider such as OpenRouter. Run local models with Ollama or LM Studio.', link: guideLinks.models, label: 'Connect a model' },
  { icon: GitBranch, title: 'Run agents in parallel', text: 'Open two Code sessions side by side or delegate independent tasks to agents in separate Git worktrees. Plan in read-only mode, inspect diffs, and approve changes.', link: guideLinks.sessions, label: 'Try parallel sessions' },
  { icon: Palette, title: 'Design from a sketch', text: 'Draw a layout, compare directions on a canvas and select an element to refine its type, color or spacing. Send changes for an interactive prototype back to chat.' },
  { icon: AppWindow, title: 'Try the app inside your chat', text: 'Open an interactive HTML artifact alongside the conversation. Install a supported artifact as an offline Mac app to use it on its own.' },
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
  const [active, setActive] = useState(scenarios[0].id);
  const group = scenarios.find(scenario => scenario.id === active).group;
  const views = scenarios.filter(scenario => scenario.group === group);
  const [dark, setDark] = useState(false);
  const [interacted, setInteracted] = useState(false);

  function selectView(id) {
    setActive(id);
    setInteracted(true);
  }

  return <section id="workspace" className="wrap workspace" aria-label="Explore the AnnaCode workspace">
    <Tabs.Root className="workbench" value={active} onValueChange={selectView} activationMode="manual">
      <div className="workbench-toolbar">
        <div className="workspace-groups" role="group" aria-label="Screenshot category">
          {groups.map(name => <button key={name} type="button" aria-pressed={name === group}
            onClick={() => name !== group && selectView(scenarios.find(view => view.group === name).id)}>{name}</button>)}
        </div>
        <Tabs.List className="workspace-tabs" aria-label={group + ' views'}>
          {views.map(({ id, label, icon: Icon }) => <Tabs.Trigger key={id} value={id}>
            <Icon size={17} aria-hidden="true" /> <span>{label}</span>
          </Tabs.Trigger>)}
        </Tabs.List>
        <div className="workbench-controls">
          <button className="theme-toggle" type="button" aria-label="Dark screenshot"
            aria-pressed={dark} onClick={() => { setDark(value => !value); setInteracted(true); }}>
            {dark ? <Moon size={16} aria-hidden="true" /> : <Sun size={16} aria-hidden="true" />}
            {dark ? 'Dark' : 'Light'}
          </button>
        </div>
      </div>
      {views.map(scenario => {
        const image = `v017-${scenario.id}-${dark ? 'dark' : 'light'}`;
        return <Tabs.Content key={scenario.id} value={scenario.id} className="workspace-panel">
          {active === scenario.id && <figure>
            <Screenshot image={image} scenario={scenario} initial={!interacted} />
            <figcaption>{scenario.caption} <a href={'./images/' + image + '-retina.png'}>Full size <ArrowUpRight size={14} aria-hidden="true" /></a></figcaption>
          </figure>}
        </Tabs.Content>;
      })}
    </Tabs.Root>
    <p className="gallery-note">Sample projects and data · <a href={repository + '/releases/download/v0.1.7/AnnaCode-0.1.7-screenshots.zip'}>Download all 32 screenshots (PNG, 2880 × 1800)</a></p>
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
          <p>A free, open-source macOS app for a Claude Code-style workflow with your choice of compatible models. Run agents side by side, inspect diffs, design interfaces and try interactive apps right in chat.</p>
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
