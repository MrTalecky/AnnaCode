import { Channel, invoke } from '@tauri-apps/api/core';
import { Terminal } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { Braces, ChevronRight, FileCode2, FileText, Folder, FolderOpen } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { SourceDiscussion } from './highlighted-code';
import { DocumentReader } from './project-document';
import { ProjectEditorMenu } from './project-editor-menu';
import { ProjectHtmlPreview, ProjectPdfPreview } from './project-preview';
import { Button } from './arc/button/button';

type Node = { kind: 'folder'; entries: [string, boolean][] } | { kind: 'file'; text: string; working_path: string };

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

function Directory({ location, workspace, selected, select, onError }: {
  location: Location; workspace: string; selected: string;
  select: (path: string) => void; onError: (message: string) => void;
}) {
  const { node, error } = useProjectNode(location);
  const [open, setOpen] = useState<string[]>([]);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'folder') return <span role="status">Loading…</span>;
  if (!node.entries.length) return <small>Empty folder</small>;
  return <ul>{node.entries.map(([name, folder]) => {
    const path = location.path ? location.path + '/' + name : name;
    const expanded = open.includes(name);
    const FolderIcon = expanded ? FolderOpen : Folder;
    const ext = name.split('.').at(-1)?.toLowerCase();
    const Icon = /^(jsonc?|toml|ya?ml)$/.test(ext ?? '') ? Braces
      : /^(ts|tsx|js|jsx|mjs|rs|go|py|rb|sh|css|html|java|swift|cpp|c|h)$/.test(ext ?? '') ? FileCode2 : FileText;
    return <li key={name}>{folder ? <>
      <button className="project-tree-row" type="button" aria-expanded={expanded} title={name}
        onClick={() => setOpen(items => items.includes(name) ? items.filter(item => item !== name) : [...items, name])}>
        <ChevronRight className="tree-chevron" size={12} aria-hidden="true"/>
        <FolderIcon className="tree-folder" size={14} aria-hidden="true"/>
        <span className="tree-label">{name}</span>
      </button>
      {expanded && <Directory location={{ ...location, path }} workspace={workspace} selected={selected} select={select} onError={onError}/>}
    </> : <ProjectEditorMenu location={{ ...location, path, workingPath: workspace }} onError={onError}>
      <button className="project-tree-row" data-current={selected === path || undefined}
        aria-current={selected === path ? 'true' : undefined} type="button" title={name} onClick={() => select(path)}>
        <span className="tree-chevron" aria-hidden="true"/><Icon className={Icon === FileText ? 'tree-file' : 'tree-code'} size={14} aria-hidden="true"/>
        <span className="tree-label">{name}</span>
      </button>
    </ProjectEditorMenu>}</li>;
  })}</ul>;
}

type SourceProps = { location: Location; workspace: string; actionsTarget?: HTMLDivElement | null; editable: boolean; discussion?: SourceDiscussion; onSave: () => void };

export function Source(props: SourceProps) {
  const [source, setSource] = useState(false);
  const [revision, setRevision] = useState(0);
  const { location, workspace } = props;
  const extension = location.path.split('.').at(-1)?.toLowerCase();
  const nativeLocation = { ...location, workingPath: workspace };
  if (extension === 'pdf') return <ProjectPdfPreview location={nativeLocation}/>;
  if (extension === 'html' || extension === 'htm') return <>
    <div className="document-actions project-preview-actions">
      {!source && <Button variant="ghost" size="sm" onClick={() => setRevision(value => value + 1)}>Reload preview</Button>}
      <Button variant="ghost" size="sm" onClick={() => setSource(value => !value)}>{source ? 'Preview HTML' : 'View HTML source'}</Button>
    </div>
    {source ? <SourceText {...props}/> : <ProjectHtmlPreview location={nativeLocation} key={revision}/>}
  </>;
  return <SourceText {...props}/>;
}

function SourceText({ location, editable, discussion, onSave, actionsTarget }: SourceProps) {
  const { node, error } = useProjectNode(location);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'file') return <span role="status">Loading…</span>;
  return <DocumentReader location={{...location, workingPath: node.working_path}} text={node.text} editable={editable} discussion={discussion} onSave={onSave} actionsTarget={actionsTarget}/>;
}

export function ProjectFiles({ sessionId, project, workspace, selected, select }: {
  sessionId: string; project: string; workspace: string; selected: string; select: (path: string) => void;
}) {
  const [error, setError] = useState('');
  return <div className="changes-content project-files"><section className="project-tree" aria-label="Project files">
    {error && <p className="activity-error" role="alert">{error}</p>}
    <Directory location={{ sessionId, project, path: '' }} workspace={workspace} selected={selected} select={select} onError={setError}/>
  </section></div>;
}

export function ProjectTerminal({ sessionId }: { sessionId: string }) {
  const target = useRef<HTMLDivElement>(null);
  const [error,setError] = useState('');
  useEffect(() => {
    if (!target.current) return;
    const fontSize = () => Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) * 13 / 16);
    const terminal = new Terminal({cursorBlink:true, fontSize:fontSize(), scrollback:2000});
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
    const appearance = new MutationObserver(() => {
      terminal.options.fontSize = fontSize();
      if (target.current?.clientWidth) fit.fit();
    });
    appearance.observe(document.documentElement, { attributes: true, attributeFilter: ['data-font-size'] });
    const size = terminal.onResize(({cols,rows}) => { if (ready) void invoke('resize_console',{id,cols,rows}).catch(report); });
    const input = terminal.onData(data => { if (ready) void invoke('console_input',{id,data}).catch(report); });
    return () => { active=false; observer.disconnect(); appearance.disconnect(); input.dispose(); size.dispose(); terminal.dispose(); if (ready) void close(); };
  }, [sessionId]);
  return <>{error && <p role="alert">{error}</p>}<div ref={target} className="project-terminal" aria-label="Project terminal"/></>;
}
