import { Channel, invoke } from '@tauri-apps/api/core';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import hljs from 'highlight.js/lib/common';
import { ChevronRight, FileText, Folder } from 'lucide-react';
import { useEffect, useRef, useState, useMemo } from 'react';
import { CopyAction } from './reply-actions';

type Node = { kind: 'folder'; entries: [string, boolean][] } | { kind: 'file'; text: string };

type Location = { sessionId: string; project: string; path: string };

function useProjectNode({ sessionId, project, path }: Location) {
  const [result, setResult] = useState<{ node?: Node; error?: string }>({});
  useEffect(() => {
    let current = true;
    setResult({});
    invoke<Node>('browse_project', { sessionId, project, path }).then(
      node => { if (current) setResult({ node }); },
      error => { if (current) setResult({ error: String(error) }); },
    );
    return () => { current = false; };
  }, [sessionId, project, path]);
  return result;
}

function Directory({ location, select }: { location: Location; select: (path: string) => void }) {
  const { node, error } = useProjectNode(location);
  const [open, setOpen] = useState<string[]>([]);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'folder') return <span role="status">Loading…</span>;
  if (!node.entries.length) return <small>Empty folder</small>;
  return <ul>{node.entries.map(([name, folder]) => {
    const path = location.path ? location.path + '/' + name : name;
    const expanded = open.includes(name);
    return <li key={name}>{folder ? <>
      <button aria-expanded={expanded} onClick={() => setOpen(items => items.includes(name)
        ? items.filter(item => item !== name) : [...items, name])}>
        <ChevronRight size={12} style={{ transform: expanded ? 'rotate(90deg)' : undefined }}/>
        <Folder size={15}/>{name}
      </button>
      {expanded && <Directory location={{ ...location, path }} select={select}/>}
    </> : <button onClick={() => select(path)}><FileText size={15}/>{name}</button>}</li>;
  })}</ul>;
}

function Source({ location }: { location: Location }) {
  const { node, error } = useProjectNode(location);
  const html = useMemo(() => {
    if (node?.kind !== 'file') return;
    const language = location.path.split('.').pop() ?? '';
    if (hljs.getLanguage(language)) return hljs.highlight(node.text, { language }).value;
  }, [node, location.path]);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'file') return <span role="status">Loading…</span>;
  return <section className="source-block"><header><strong>{location.path}</strong>
    <CopyAction label="Copy file contents" getText={() => node.text}/></header>
    <pre tabIndex={0} dir="ltr">{html !== undefined ? <code dangerouslySetInnerHTML={{ __html: html }}/> : <code>{node.text}</code>}</pre></section>;
}

export function ProjectFiles({ sessionId, project }: { sessionId: string; project: string }) {
  const [path, select] = useState('');
  return <div className="changes-content project-files">
    <section className="project-tree" aria-label="Project files"><Directory location={{ sessionId, project, path: '' }} select={select}/></section>
    {path && <Source key={path} location={{ sessionId, project, path }}/>}
  </div>;
}

export function ProjectTerminal({ sessionId }: { sessionId: string }) {
  const target = useRef<HTMLDivElement>(null);
  const [error,setError] = useState('');
  useEffect(() => {
    if (!target.current) return;
    const terminal = new Terminal({cursorBlink:true, fontSize:13, scrollback:2000});
    const fit = new FitAddon(); terminal.loadAddon(fit); terminal.open(target.current); fit.fit();
    const id = crypto.randomUUID();
    let active = true, ready = false;
    const report = (e: unknown) => { if (active) setError(String(e)); };
    const output = new Channel<number[]>(); output.onmessage = data => {
      if (active) { if (data.length) terminal.write(new Uint8Array(data)); else terminal.writeln('\r\n[Shell exited]'); }
    };
    const close = () => invoke('close_console', {id}).catch(report);
    invoke('start_console', {id,sessionId,cols:terminal.cols,rows:terminal.rows,output}).then(() => {
      ready = true;
      if (!active) { void close(); return; }
      fit.fit(); void invoke('resize_console',{id,cols:terminal.cols,rows:terminal.rows}).catch(report); terminal.focus();
    }).catch(report);
    const observer = new ResizeObserver(() => { if (target.current?.clientWidth) fit.fit(); }); observer.observe(target.current);
    const size = terminal.onResize(({cols,rows}) => { if (ready) void invoke('resize_console',{id,cols,rows}).catch(report); });
    const input = terminal.onData(data => { if (ready) void invoke('console_input',{id,data}).catch(report); });
    return () => { active=false; observer.disconnect(); input.dispose(); size.dispose(); terminal.dispose(); if (ready) void close(); };
  }, [sessionId]);
  return <>{error && <p role="alert">{error}</p>}<div ref={target} className="project-terminal" aria-label="Project terminal"/></>;
}
