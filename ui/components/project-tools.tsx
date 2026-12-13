import { Channel, invoke } from '@tauri-apps/api/core';
import { Terminal, type ITheme } from '@xterm/xterm';
import { FitAddon } from '@xterm/addon-fit';
import '@xterm/xterm/css/xterm.css';
import { ChevronRight, Folder, FolderOpen, Search } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import type { SourceDiscussion, SourceRange } from './highlighted-code';
import { FileIcon } from '@react-symbols/icons/utils';
import { DocumentReader } from './project-document';
import { ProjectEditorMenu } from './project-editor-menu';
import { ProjectHtmlPreview, ProjectPdfPreview } from './project-preview';
import { listProjectAttachments } from '../desktop';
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
  const prefix = location.path ? location.path + '/' : '';
  const nested = selected.startsWith(prefix) ? selected.slice(prefix.length).split('/') : [];
  const selectedFolder = nested.length > 1 ? nested[0] : undefined;
  const [open, setOpen] = useState<string[]>(() => selectedFolder ? [selectedFolder] : []);
  useEffect(() => {
    if (selectedFolder) setOpen(items => items.includes(selectedFolder) ? items : [...items, selectedFolder]);
  }, [selected, selectedFolder]);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'folder') return <span role="status">Loading…</span>;
  if (!node.entries.length) return <small>Empty folder</small>;
  return <ul>{node.entries.map(([name, folder]) => {
    const path = location.path ? location.path + '/' + name : name;
    const expanded = open.includes(name);
    const FolderIcon = expanded ? FolderOpen : Folder;
    return <li key={name}>{folder ? <>
      <button className="project-tree-row" type="button" aria-expanded={expanded} title={name}
        onClick={() => setOpen(items => expanded ? items.filter(item => item !== name) : [...items, name])}>
        <ChevronRight className="tree-chevron" size={12} aria-hidden="true"/>
        <FolderIcon className="tree-folder" size={14} aria-hidden="true"/>
        <span className="tree-label">{name}</span>
      </button>
      {expanded && <Directory location={{ ...location, path }} workspace={workspace} selected={selected} select={select} onError={onError}/>}
    </> : <ProjectEditorMenu location={{ ...location, path, workingPath: workspace }} onError={onError}>
      <button className="project-tree-row" data-current={selected === path || undefined}
        aria-current={selected === path ? 'true' : undefined} type="button" title={name} onClick={() => select(path)}>
        <span className="tree-chevron" aria-hidden="true"/><FileIcon fileName={name} autoAssign width={16} height={16} aria-hidden="true"/>
        <span className="tree-label">{name}</span>
      </button>
    </ProjectEditorMenu>}</li>;
  })}</ul>;
}

type SourceProps = { location: Location; workspace: string; actionsTarget?: HTMLDivElement | null; editable: boolean; range?: SourceRange; discussion?: SourceDiscussion; onSave: () => void };

export function Source(props: SourceProps) {
  const [source, setSource] = useState(!!props.range);
  useEffect(() => { if (props.range) setSource(true); }, [props.range]);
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

function SourceText({ location, editable, discussion, onSave, actionsTarget, range }: SourceProps) {
  const { node, error } = useProjectNode(location);
  if (error) return <p role="alert">{error}</p>;
  if (node?.kind !== 'file') return <span role="status">Loading…</span>;
  return <DocumentReader location={{...location, workingPath: node.working_path}} text={node.text} editable={editable} discussion={discussion} range={range} onSave={onSave} actionsTarget={actionsTarget}/>;
}

export function ProjectFiles({ sessionId, project, workspace, selected, select }: {
  sessionId: string; project: string; workspace: string; selected: string; select: (path: string) => void;
}) {
  const [error, setError] = useState('');
  const [query, setQuery] = useState('');
  const [result, setResult] = useState<{ query: string; paths?: string[]; error?: string }>();
  const filter = query.trim();
  const matches = result?.query === filter ? result : undefined;
  useEffect(() => {
    if (!filter) return;
    let active = true;
    const timer = window.setTimeout(() => {
      void listProjectAttachments(sessionId, project, filter).then(
        paths => { if (active) setResult({ query: filter, paths }); },
        reason => { if (active) setResult({ query: filter, error: String(reason) }); },
      );
    }, 140);
    return () => { active = false; window.clearTimeout(timer); };
  }, [sessionId, project, filter]);

  return <div className="changes-content project-files">
    <label className="project-file-filter">
      <Search size={14} aria-hidden="true" />
      <input type="search" aria-label="Filter project files" placeholder="Find a file…" value={query}
        onChange={event => {
          if (event.currentTarget.value.trim() !== filter) setResult(undefined);
          setQuery(event.currentTarget.value);
        }} onKeyDown={event => {
          if (event.key === 'Escape' && query) { event.preventDefault(); setQuery(''); setResult(undefined); }
        }} />
    </label>
    <section className="project-tree" aria-label="Project files">
      {error && <p className="activity-error" role="alert">{error}</p>}
      <div hidden={!!filter}>
        <Directory location={{ sessionId, project, path: '' }} workspace={workspace} selected={selected} select={select} onError={setError}/>
      </div>
      {filter && (matches?.error ? <p className="activity-error" role="alert">{matches.error}</p> : matches?.paths ?
        matches.paths.length ? <ul>
          {matches.paths.map(path => <li key={path}><button className="project-tree-row project-file-match" type="button" title={path}
            aria-current={selected === path ? 'true' : undefined} data-current={selected === path || undefined}
            onClick={() => { setError(''); select(path); }}>
            <FileIcon fileName={path.slice(path.lastIndexOf('/') + 1)} autoAssign width={16} height={16} aria-hidden="true"/>
            <span className="tree-label">{path}</span>
          </button></li>)}
        </ul> : <p className="project-files-caption" role="status">No matching files</p>
        : <p className="project-files-caption" role="status">Searching…</p>)}
    </section>
  </div>;
}

const shellColors: Record<'light' | 'dark', ITheme> = {
  light: {
    black: '#292d38', red: '#a63653', green: '#27704d', yellow: '#805517', blue: '#2555ac', magenta: '#803981', cyan: '#216e78', white: '#535a69',
    brightBlack: '#646b7a', brightRed: '#a63653', brightGreen: '#27704d', brightYellow: '#805517', brightBlue: '#2555ac', brightMagenta: '#803981', brightCyan: '#216e78', brightWhite: '#252a37',
  },
  dark: {
    black: '#232939', red: '#ff8b9b', green: '#86cea5', yellow: '#eac081', blue: '#92b8ff', magenta: '#dfabfa', cyan: '#8fd2da', white: '#dce0ec',
    brightBlack: '#8c98ad', brightRed: '#ffadba', brightGreen: '#a6e4bc', brightYellow: '#f8db9c', brightBlue: '#b4ccff', brightMagenta: '#efc3ff', brightCyan: '#a6e6ec', brightWhite: '#f7f8ff',
  },
};

export function ProjectTerminal({ sessionId }: { sessionId: string }) {
  const target = useRef<HTMLDivElement>(null);
  const [error,setError] = useState('');
  useEffect(() => {
    if (!target.current) return;
    const fontSize = () => Math.round(parseFloat(getComputedStyle(document.documentElement).fontSize) * 13 / 16);
    const theme = (): ITheme => {
      const root = document.documentElement;
      const style = getComputedStyle(root);
      // xterm needs literal colors for its canvas. Keep ANSI syntax colors independent.
      const color = (token: string) => style.getPropertyValue(token).trim();
      return {
        ...shellColors[root.dataset.theme === 'dark' ? 'dark' : 'light'],
        background: color('--scheme-canvas'), foreground: color('--scheme-ink'),
        cursor: color('--scheme-accent'), selectionBackground: color('--scheme-selection'),
      };
    };
    const terminal = new Terminal({ cursorBlink: true, fontSize: fontSize(), lineHeight: 1.18,
      fontFamily: 'ui-monospace, SFMono-Regular, Menlo, monospace', theme: theme(), scrollback: 2000 });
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
      fit.fit(); void invoke('resize_console',{id,cols:terminal.cols,rows:terminal.rows}).catch(report);
      if (target.current && !target.current.closest('[hidden], [data-middle]')) terminal.focus();
    }).catch(report);
    const observer = new ResizeObserver(() => { if (target.current?.clientWidth) fit.fit(); }); observer.observe(target.current);
    const appearance = new MutationObserver(() => {
      terminal.options.fontSize = fontSize();
      terminal.options.theme = theme();
      if (target.current?.clientWidth) fit.fit();
    });
    appearance.observe(document.documentElement, { attributes: true, attributeFilter: ['data-font-size', 'data-theme', 'data-scheme'] });
    const size = terminal.onResize(({cols,rows}) => { if (ready) void invoke('resize_console',{id,cols,rows}).catch(report); });
    const input = terminal.onData(data => { if (ready) void invoke('console_input',{id,data}).catch(report); });
    return () => { active=false; observer.disconnect(); appearance.disconnect(); input.dispose(); size.dispose(); terminal.dispose(); if (ready) void close(); };
  }, [sessionId]);
  return <>{error && <p role="alert">{error}</p>}<div ref={target} className="project-terminal" aria-label="Project terminal"/></>;
}
