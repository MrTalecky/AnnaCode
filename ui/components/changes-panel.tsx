import { CodeBlock, CodeBlockHeader, CodeBlockTitle, CodeBlockCopyButton } from './shadcn/code-block';
import { highlightDiffLine, type SourceDiscussion, type SourceRange } from './highlighted-code';
import { ProjectEditorMenu } from './project-editor-menu';
import { WorkspaceDock } from './workspace-dock';
import { ProjectFiles, ProjectTerminal, Source } from './project-tools';
import { ChevronRight, GitBranch, GitCompareArrows, PanelRightClose, PictureInPicture2, RefreshCw, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { applyWorktreeReview, readDiffSource, readWorktreeReview, type DiffSource, type WorktreeDiff, type WorktreeReview } from '../desktop';
import { diffFiles, diffLocation, type DiffComment, type DiffLineAnchor } from '../diff-review';
import type { LiveChat } from '../sessions';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './arc/tabs/tabs';

export type ProjectPane = "git" | "files" | "terminal";
export type ReviewChoice = { id: string; title: string };

export function ChangesPanel({ hidden, ownerName, panes, preview, sideChat, project, workspace, consoleAvailable, sessionId, selection, choices, state, discussion, initialFile, fileRequest, onFileRequest, onDetach, onDock, onSelect, onClose, onCloseTerminal, onCloseSideChat, onRefresh }: {
  hidden?: boolean; ownerName?: string; panes?: ProjectPane[]; preview?: ReactNode; sideChat?: ReactNode; project: string; workspace: string; consoleAvailable: boolean; sessionId: string; selection: string; choices: ReviewChoice[]; state: LiveChat;
  discussion?: DiffDiscussion; initialFile?: string; fileRequest?: { path: string; range?: SourceRange }; onFileRequest?: (request: { path: string }) => void;
  onDetach?: () => void; onDock?: () => void;
  onCloseTerminal?: () => void; onCloseSideChat?: () => void;
  onSelect: (id: string) => void; onClose: () => void; onRefresh: () => void;
}) {
  const fileKey = 'annacode/open-file/' + sessionId;
  const [editorError, setEditorError] = useState('');
  const [fileActions, setFileActions] = useState<HTMLDivElement | null>(null);
  const [path, setPath] = useState(() => fileRequest?.path ?? localStorage.getItem(fileKey) ?? initialFile ?? '');
  const [range, setRange] = useState(fileRequest?.range);
  useEffect(() => {
    if (!fileRequest) return;
    setPath(fileRequest.path);
    setRange(fileRequest.range);
    setEditorError('');
    localStorage.setItem(fileKey, fileRequest.path);
    onFileRequest?.(fileRequest);
  }, [fileKey, fileRequest, onFileRequest]);
  function openFile(next: string) {
    setPath(next);
    setRange(undefined);
    setEditorError('');
    if (next) localStorage.setItem(fileKey, next);
    else localStorage.removeItem(fileKey);
  }
  const reading = !!path;
  const sourceDiscussion: SourceDiscussion | undefined = discussion && !discussion.readOnly ? {
    add: (line, text, note) => discussion.onAdd({ workspace, path, line, text }, note),
  } : undefined;
  const [tab, setTab] = useState("changes");
  useEffect(() => { setTab("changes"); }, [selection]);
  const [terminalSession, setTerminalSession] = useState<string>();
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => { if (!ownerName) close.current?.focus({ preventScroll: true }); }, []);

  const files = (panes ? panes.includes("files") : tab === "files") &&
    <ProjectFiles select={openFile} key={JSON.stringify([sessionId, workspace])} sessionId={sessionId} project={project} workspace={workspace} selected={path}/>;
  const terminal = consoleAvailable && (panes ? panes.includes("terminal") : terminalSession === sessionId && tab === "terminal") &&
    <div className="terminal-pane"><ProjectTerminal key={sessionId} sessionId={sessionId}/></div>;
  const git = (panes ? panes.includes("git") : tab === "changes") && <section className="project-git">
    {choices.length > 0 && <label className="changes-source">
      Compare
      <select value={selection} onChange={event => onSelect(event.target.value)}>
        <option value="">Project working tree</option>
        <optgroup label="Subagent patches">
          {choices.map((choice, index) => <option key={choice.id} value={choice.id}>{index + 1}. {choice.title}</option>)}
        </optgroup>
      </select>
    </label>}
    {selection ? <SubagentReview key={selection} sessionId={sessionId} reviewId={selection}
      running={state.running} onApplied={onRefresh} /> : <>
      <div className="changes-content">
        <div className="git-context">
          <GitBranch size={14} aria-hidden="true" />
          <code title={state.diff?.base ?? undefined}>{state.diff?.base?.slice(0, 8) || 'HEAD'}</code>
          <span aria-hidden="true">→</span>
          <span>{workspace !== project ? 'Session worktree' : 'Working tree'}</span>
          <Button className="git-context-refresh" size="sm" variant="ghost" aria-label="Refresh" title="Refresh changes" onClick={onRefresh}>
            <RefreshCw size={14} aria-hidden="true" />
          </Button>
        </div>
        {discussion && <LineComments sessionId={sessionId} discussion={discussion} />}
        {state.diffError ? <p className="activity-error" role="alert">{state.diffError}</p>
          : state.diff?.status ? <DiffTabs patch={state.diff.patch} diff={state.diff} files={<pre className="patch">{state.diff.status}</pre>}
            onAdd={discussion?.readOnly ? undefined : discussion?.onAdd} />
          : <p className="subtle" role="status">{state.diff && !state.diff.summary ? 'No Git changes.' : 'Loading project changes…'}</p>}
      </div>

    </>}
    </section>;
  const reader = reading && <aside className="document-reader" aria-label="File reader" onKeyDown={event => {
    if (event.key === 'Escape' && !event.defaultPrevented) { event.stopPropagation(); openFile(''); }
  }}>
    <header className="document-tabs">
      <div className="document-location" title={path}>
        <strong>{path.split('/').at(-1)}</strong>
        {path.includes('/') && <span>{path.slice(0, path.lastIndexOf('/'))}</span>}
      </div>
      <div className="file-actions-slot" ref={setFileActions}/>
      <ProjectEditorMenu location={{sessionId, project, workingPath: workspace, path}} onError={setEditorError}/>
      <Button variant="ghost" size="sm" aria-label="Close document" onClick={() => openFile('')}><X size={15}/></Button>
    </header>
    {editorError && <p className="activity-error" role="alert">{editorError}</p>}
    <Source key={JSON.stringify([workspace, path])} location={{sessionId, project, path}} workspace={workspace} actionsTarget={fileActions} editable={consoleAvailable} range={range} discussion={sourceDiscussion} onSave={onRefresh}/>
    {discussion && <LineComments sessionId={sessionId} discussion={{...discussion, comments: discussion.comments.filter(comment =>
      comment.anchor.workspace === workspace && comment.anchor.path === path && !comment.anchor.base)}}/>}
  </aside>;
  return <aside hidden={hidden} id={hidden ? undefined : "workspace-changes"} className="changes-panel" aria-label="Changes">
    {(onDock || !panes || panes.length > 0) && <header className="changes-heading">
      <GitCompareArrows size={16} aria-hidden="true"/>
      <h2 title={ownerName}>{ownerName || (panes ? 'Workspace' : 'Changes')}</h2>
      {onDetach && <Button variant="ghost" size="sm" aria-label="Detach workspace" title="Open workspace in a separate window" onClick={onDetach}>
        <PictureInPicture2 size={16} aria-hidden="true"/>
      </Button>}
      {onDock ? <Button ref={close} variant="ghost" size="sm" aria-label="Return to main window" title="Return to main window" onClick={onDock}>
        <PanelRightClose size={16} aria-hidden="true"/>
      </Button> : <Button ref={close} variant="ghost" size="sm" aria-label="Close changes" onClick={onClose}><X size={16}/></Button>}
    </header>}
    {!panes && <nav className="project-tool-tabs" aria-label="Project tools">{(consoleAvailable ? ["changes", "files", "terminal"] : ["changes", "files"]).map(name =>
      <button key={name} aria-pressed={tab === name} onClick={() => { setTab(name); if (name === "terminal") setTerminalSession(sessionId); }}>{name}</button>)}</nav>}
    <WorkspaceDock readerPath={path} content={{ files: files || null, git: git || null, terminal: terminal || null,
      reader: reader || null, browser: preview, sideChat }} onClose={{ terminal: onCloseTerminal, sideChat: onCloseSideChat }}/>
  </aside>;
}

type DiffDiscussion = {
  comments: DiffComment[];
  readOnly: boolean;
  canSend: boolean;
  onAdd: (anchor: DiffLineAnchor, text: string) => void;
  onRemove: (id: string) => void;
  onSend: (comment: DiffComment) => Promise<void>;
};

type DiffLayout = 'split' | 'inline';

function ReviewPatch({ diff, onAdd, layout }: { diff: WorktreeDiff; onAdd?: DiffDiscussion['onAdd']; layout: DiffLayout }) {
  const files = useMemo(() => diffFiles(diff), [diff]);
  const [editing, setEditing] = useState<{ index: number; anchor: DiffLineAnchor }>();
  const [draft, setDraft] = useState('');
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { input.current?.focus(); }, [editing]);

  return <div className="patch review-patch" aria-label="Git diff" data-layout={layout}>
    {files.map((file, fileIndex) => <details className="diff-file" key={file.label + '-' + fileIndex} open>
      <summary className="diff-file-title">
        <ChevronRight className="disclosure" size={14} aria-hidden="true" />
        <code title={file.label}>{file.label}</code>
        <span className="diff-file-counts">
          {file.added > 0 && <span data-added title={file.added + ' added lines'}>+{file.added}</span>}
          {file.removed > 0 && <span data-removed title={file.removed + ' removed lines'}>−{file.removed}</span>}
        </span>
      </summary>
      {file.rows.map(({ row, index }) => {
        if ('label' in row) return <div className="split-diff-label" key={index} data-omitted={row.omitted || undefined}>{row.label}</div>;
        const anchor = editing?.index === index ? editing.anchor : undefined;
        const current = anchor && [row.left, row.right].some(cell =>
          cell?.anchor && diffLocation(cell.anchor) === diffLocation(anchor) && cell.anchor.text === anchor.text &&
          cell.anchor.workspace === anchor.workspace && cell.anchor.base === anchor.base);
        const sides = layout === 'inline' && row.left === row.right ? ['right'] as const : ['left', 'right'] as const;
        return <div key={index}>
          <div className="split-diff-row">
            {sides.map(side => {
              const cell = row[side];
              if (!cell) return layout === 'split' ? <div key={side} className="split-diff-empty"/> : null;
              const number = side === 'left' ? cell.oldLine : cell.newLine;
              const text = cell.raw.slice(1);
              const html = highlightDiffLine(text, row.path);
              const target = cell.anchor;
              return <div key={side} className={'split-diff-cell ' + (cell.kind ?? '')}>
                {onAdd && target && (side === 'right' || cell.kind === 'removed') ?
                  <button type="button" title={'Comment on ' + diffLocation(target)} aria-label={'Comment on ' + diffLocation(target)}
                    onClick={() => { setEditing({ index, anchor: target }); setDraft(''); }}>{number}</button> :
                  <span className="split-diff-number">{number}</span>}
                {layout === 'inline' && <span className="diff-line-sign" aria-hidden="true">{cell.kind === 'added' ? '+' : cell.kind === 'removed' ? '−' : ''}</span>}
                {html ? <code dangerouslySetInnerHTML={{ __html: html }}/> : <code>{text}</code>}
              </div>;
            })}
          </div>
          {current && <form className="review-note-form" onSubmit={event => {
            event.preventDefault();
            if (!draft.trim()) return;
            onAdd?.(anchor, draft.trim());
            setEditing(undefined);
            setDraft('');
          }}>
            <textarea ref={input} aria-label="Line comment" placeholder={`Comment on ${diffLocation(anchor)}`}
              value={draft} maxLength={2000} rows={3} onChange={event => setDraft(event.currentTarget.value)}
              onKeyDown={event => {
                if (event.key === 'Escape') {
                  event.preventDefault();
                  setEditing(undefined);
                }
              }} />
            <div className="review-note-actions">
              <Button type="submit" size="sm" disabled={!draft.trim()}>Add comment</Button>
              <Button type="button" size="sm" variant="ghost" onClick={() => setEditing(undefined)}>Cancel</Button>
            </div>
          </form>}
        </div>;
      })}
    </details>)}
  </div>;
}

function LineComments({ sessionId, discussion }: { sessionId: string; discussion: DiffDiscussion }) {
  const [source, setSource] = useState<{ id: string; value?: DiffSource; error?: string }>();
  const [sending, setSending] = useState<string>();
  const [sendError, setSendError] = useState('');
  const latestSource = useRef(0);

  async function openSource(comment: DiffComment) {
    const request = ++latestSource.current;
    setSource({ id: comment.id });
    try {
      const value = await readDiffSource(sessionId, comment.anchor);
      if (latestSource.current === request) setSource({ id: comment.id, value });
    } catch (reason) {
      if (latestSource.current === request) setSource({ id: comment.id, error: String(reason) });
    }
  }

  async function send(comment: DiffComment) {
    setSending(comment.id);
    setSendError('');
    try {
      await discussion.onSend(comment);
    } catch (reason) {
      setSendError(reason instanceof Error ? reason.message : String(reason));
    } finally {
      setSending(undefined);
    }
  }

  if (!discussion.comments.length) return null;
  return <section className="review-notes" aria-label="Diff comments">
    <h3>Diff comments</h3>
    {discussion.comments.map(comment => <article className="review-note" key={comment.id}>
      <Button type="button" variant="ghost" size="sm" title="Open source"
        aria-label={`Open source ${diffLocation(comment.anchor)}`}
        aria-expanded={source?.id === comment.id}
        onClick={() => {
          if (source?.id === comment.id) {
            latestSource.current++;
            setSource(undefined);
          } else {
            void openSource(comment);
          }
        }}>
        <code>{diffLocation(comment.anchor)}</code>
      </Button>
      <p>{comment.text}</p>
      {source?.id === comment.id && (source.error ? <p className="activity-error" role="alert">{source.error}</p>
        : source.value ? <pre className="patch review-source" tabIndex={0} aria-label={`Source at ${diffLocation(comment.anchor)}`}>
          {source.value.lines.map((line, index) => {
            const number = (source.value?.first_line ?? 1) + index;
            return <span key={number} data-current={number === comment.anchor.line || undefined}>{number}  {line}{'\n'}</span>;
          })}
        </pre> : <p className="changes-meta" role="status">Opening source…</p>)}
      <div className="review-note-actions">
        {comment.sent ? <span className="changes-meta" role="status">Sent to agent</span> : !discussion.readOnly && <>
          <Button type="button" size="sm" disabled={!discussion.canSend || !!sending} onClick={() => void send(comment)}>
            {sending === comment.id ? 'Sending…' : 'Send to agent'}
          </Button>
          <Button type="button" size="sm" variant="ghost" disabled={sending === comment.id}
            onClick={() => discussion.onRemove(comment.id)}>Remove</Button>
        </>}
      </div>
    </article>)}
    {sendError && <p className="activity-error" role="alert">{sendError}</p>}
  </section>;
}

function SubagentReview({ sessionId, reviewId, running, onApplied }: {
  sessionId: string; reviewId: string; running: boolean; onApplied: () => void;
}) {
  const [review, setReview] = useState<WorktreeReview>();
  const [error, setError] = useState('');
  const [applying, setApplying] = useState(false);
  const [excluded, setExcluded] = useState<string[]>([]);
  const pending = review?.files.filter(file => !review.applied_files.includes(file)) ?? [];
  const selected = pending.filter(file => !excluded.includes(file));
  useEffect(() => {
    let current = true;
    void readWorktreeReview(sessionId, reviewId).then(
      result => { if (current) setReview(result); },
      reason => { if (current) setError(String(reason)); },
    );
    return () => { current = false; };
  }, [sessionId, reviewId]);

  async function apply() {
    if (running || applying || selected.length === 0) return;
    setError('');
    setApplying(true);
    try {
      setReview(await applyWorktreeReview(sessionId, reviewId, selected));
      onApplied();
    } catch (reason) {
      setError(String(reason));
    } finally {
      setApplying(false);
    }
  }

  return <>
    <div className="changes-content">
      {review && <>
        <p className="changes-meta">Base commit <code title={review.base}>{review.base.slice(0, 10)}</code>
          {' · '}{review.files.length} {review.files.length === 1 ? 'file' : 'files'}</p>
        <DiffTabs patch={review.patch} files={<ul className="changes-files">
          {review.files.map(file => {
            const applied = review.applied_files.includes(file);
            return <li key={file}><label>
              <input type="checkbox" checked={applied || !excluded.includes(file)} disabled={applied || applying}
                onChange={event => {
                  const checked = event.currentTarget.checked;
                  setExcluded(items => checked ? items.filter(item => item !== file) : [...items, file]);
                }} />
              <code>{file}</code>{applied && <span className="changes-meta">Applied</span>}
            </label></li>;
          })}
        </ul>} />
      </>}
      {!review && !error && <p className="subtle" role="status">Loading subagent patch…</p>}
    </div>
    {(review || error) && <footer className="changes-actions">
      {error && <p className="activity-error" role="alert">{error}</p>}
      {review && pending.length === 0 ? <p className="changes-meta" role="status">Applied to the project.</p> : review && <>
        {running && <p className="changes-meta">You can apply this patch after the turn ends.</p>}
        <Button size="sm" disabled={running || applying || selected.length === 0} onClick={() => void apply()}>
          {applying ? 'Applying…' : `Apply ${selected.length} ${selected.length === 1 ? 'file' : 'files'}`}
        </Button>
      </>}
    </footer>}
  </>;
}

function DiffTabs({ patch, diff, files, onAdd }: { patch: string; diff?: WorktreeDiff; files: ReactNode; onAdd?: DiffDiscussion['onAdd'] }) {
  const [layout, setLayout] = useState<DiffLayout>('split');
  return <Tabs defaultValue="patch">
    <TabsList aria-label="Change views">
      <TabsTrigger value="patch">Diff</TabsTrigger>
      <TabsTrigger value="files">Files</TabsTrigger>
    </TabsList>
    <TabsContent value="patch">
      {patch ? <CodeBlock className="source-block workspace-diff"><CodeBlockHeader>
        <CodeBlockTitle>Git diff</CodeBlockTitle>
        <AnimatedChoices className="diff-layout" label="Diff layout" value={layout} onChange={setLayout}
          choices={[{ value: 'split', label: 'Split' }, { value: 'inline', label: 'Inline' }]} />
        <CodeBlockCopyButton value={patch} />
      </CodeBlockHeader>
        <ReviewPatch diff={diff ?? { patch, status: '', workspace: '', base: null }} layout={layout} onAdd={onAdd} />
      </CodeBlock> : <p className="subtle">No tracked diff. Check Files for untracked changes.</p>}
    </TabsContent>
    <TabsContent value="files">{files}</TabsContent>
  </Tabs>;
}
