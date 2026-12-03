import { CodeBlock, CodeBlockContent, CodeBlockLine, CodeBlockHeader, CodeBlockTitle, CodeBlockCopyButton } from './shadcn/code-block';
import type { SourceDiscussion } from './highlighted-code';
import { ProjectFiles, ProjectTerminal, Source } from './project-tools';
import { GitCompareArrows, MessageSquarePlus, RefreshCw, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState, type ReactNode, type CSSProperties } from 'react';
import { applyWorktreeReview, readDiffSource, readWorktreeReview, type DiffSource, type WorktreeDiff, type WorktreeReview } from '../desktop';
import { diffLocation, reviewRows, type DiffComment, type DiffLineAnchor } from '../diff-review';
import type { LiveChat } from '../sessions';
import { Button } from './arc/button/button';
import { Tabs, TabsContent, TabsList, TabsTrigger } from './arc/tabs/tabs';

export type ProjectPane = "git" | "files" | "terminal";
export type ReviewChoice = { id: string; title: string };

const paneOrder: ProjectPane[] = ['files', 'git', 'terminal'];
const paneSizesKey = 'annacode/workspace-pane-sizes/v1';
type PaneSizes = Record<ProjectPane, number>;

function loadPaneSizes(): PaneSizes {
  const defaults = { files: 1, git: 1, terminal: 1 };
  try {
    const saved = JSON.parse(localStorage.getItem(paneSizesKey) ?? 'null');
    if (saved && paneOrder.every(key => Number.isFinite(saved[key]) && saved[key] > 0)) return saved;
  } catch { /* Use the default layout when storage is unavailable. */ }
  return defaults;
}

function PaneDivider({ above, below, sizes, change }: {
  above: ProjectPane; below: ProjectPane; sizes: PaneSizes; change: (sizes: PaneSizes) => void;
}) {
  const drag = useRef<{ y: number; upper: number; total: number } | null>(null);
  function measure(el: HTMLElement) {
    const parent = el.parentElement!;
    const height = (pane: ProjectPane) => parent.querySelector(pane === 'terminal' ? '.terminal-pane' : '.project-' + pane)!.getBoundingClientRect().height;
    return { upper: height(above), total: height(above) + height(below) };
  }
  function adjust(upper: number, total: number) {
    if (total < 100) return;
    const fraction = Math.max(48, Math.min(total - 48, upper)) / total;
    const combined = sizes[above] + sizes[below];
    change({ ...sizes, [above]: combined * fraction, [below]: combined * (1 - fraction) });
  }
  return <div className={'workspace-split before-' + below} role="separator" tabIndex={0}
    aria-label={'Resize ' + above + ' and ' + below} aria-orientation="horizontal"
    aria-valuenow={Math.round(100 * sizes[above] / (sizes[above] + sizes[below]))}
    onPointerDown={e => {
      if (e.button !== 0) return;
      drag.current = { ...measure(e.currentTarget), y: e.clientY };
      e.currentTarget.setPointerCapture(e.pointerId);
    }} onPointerMove={e => {
      if (drag.current) adjust(drag.current.upper + e.clientY - drag.current.y, drag.current.total);
    }} onPointerUp={() => { drag.current = null; }} onLostPointerCapture={() => { drag.current = null; }}
    onKeyDown={e => {
      if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
      e.preventDefault();
      const { upper, total } = measure(e.currentTarget);
      adjust(upper + (e.key === 'ArrowUp' ? -24 : 24), total);
    }}/>;
}

export function ChangesPanel({ panes, project, workspace, consoleAvailable, sessionId, selection, choices, state, discussion, onSelect, onClose, onRefresh }: {
  panes?: ProjectPane[]; project: string; workspace: string; consoleAvailable: boolean; sessionId: string; selection: string; choices: ReviewChoice[]; state: LiveChat;
  discussion?: DiffDiscussion;
  onSelect: (id: string) => void; onClose: () => void; onRefresh: () => void;
}) {
  const [sizes, setSizes] = useState(loadPaneSizes);
  useEffect(() => {
    try { localStorage.setItem(paneSizesKey, JSON.stringify(sizes)); } catch { /* Layout remains usable. */ }
  }, [sizes]);
  const visible = paneOrder.filter(key => panes?.includes(key) && (key !== 'terminal' || consoleAvailable));
  const [path, setPath] = useState('');
  const reading = !!path;
  const sourceDiscussion: SourceDiscussion | undefined = discussion && !discussion.readOnly ? {
    add: (line, text, note) => discussion.onAdd({ workspace, path, line, text }, note),
  } : undefined;
  const [tab, setTab] = useState("changes");
  useEffect(() => { setTab("changes"); }, [selection]);
  const [terminalSession, setTerminalSession] = useState<string>();
  const close = useRef<HTMLButtonElement>(null);
  useEffect(() => { close.current?.focus({ preventScroll: true }); }, []);

  return <div className="workspace-layout" data-reader-open={reading || undefined}><aside id="workspace-changes" style={{ '--files-grow': sizes.files, '--git-grow': sizes.git, '--terminal-grow': sizes.terminal } as CSSProperties} className="changes-panel tab-reveal" aria-label="Changes"
    onKeyDown={event => {
      if (event.key === 'Escape' && !reading && !(event.target instanceof Element && event.target.closest('.terminal-pane')) && !event.defaultPrevented) {
        event.stopPropagation();
        onClose();
      }
    }}>
    <header className="changes-heading">
      <GitCompareArrows size={16} aria-hidden="true" />
      <h2>{panes ? 'Workspace' : 'Changes'}</h2>
      <Button ref={close} variant="ghost" size="sm" aria-label="Close changes" title="Close changes" onClick={onClose}>
        <X size={16} aria-hidden="true" />
      </Button>
    </header>
    {!panes && <nav className="project-tool-tabs" aria-label="Project tools">{(consoleAvailable ? ["changes", "files", "terminal"] : ["changes", "files"]).map(name =>
      <button key={name} aria-pressed={tab === name} onClick={() => { setTab(name); if (name === "terminal") setTerminalSession(sessionId); }}>{name}</button>)}</nav>}
    {visible.slice(1).map((below, i) => <PaneDivider key={below} above={visible[i]} below={below} sizes={sizes} change={setSizes}/>)}
    {consoleAvailable && (panes ? panes.includes("terminal") : terminalSession === sessionId) && <div className="terminal-pane" hidden={!panes && tab !== "terminal"}><ProjectTerminal key={sessionId} sessionId={sessionId}/></div>}
    {(panes ? panes.includes("files") : tab === "files") && <ProjectFiles select={next => {setPath(next);}} key={sessionId + project} sessionId={sessionId} project={project}/>}
    {(panes ? panes.includes("git") : tab === "changes") && <section className="project-git">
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
        <p className="changes-meta">Project working tree · Git HEAD</p>
        {discussion && <LineComments sessionId={sessionId} discussion={discussion} />}
        {state.diffError ? <p className="activity-error" role="alert">{state.diffError}</p>
          : state.diff?.status ? <DiffTabs patch={state.diff.patch} files={<pre className="patch">{state.diff.status}</pre>}
            renderPatch={discussion && !discussion.readOnly && state.diff.patch
              ? <ReviewPatch diff={state.diff} onAdd={discussion.onAdd} /> : undefined} />
          : <p className="subtle" role="status">{state.diff ? 'No Git changes.' : 'Loading project changes…'}</p>}
      </div>
      <footer className="changes-actions">
        <Button size="sm" variant="ghost" onClick={onRefresh}><RefreshCw size={14} aria-hidden="true" />Refresh</Button>
      </footer>
    </>}
    </section>}
  </aside>
  {reading && <aside className="document-reader" aria-label="File reader" onKeyDown={event => {
    if (event.key === 'Escape' && !event.defaultPrevented) { event.stopPropagation(); setPath(''); }
  }}>
    <header className="document-tabs"><span className="document-path">{path}</span>
      <Button variant="ghost" size="sm" aria-label="Close document" onClick={() => setPath('')}><X size={15}/></Button>
    </header>
    <Source key={path} location={{sessionId, project, path}} editable={consoleAvailable} discussion={sourceDiscussion}/>
    {discussion && <LineComments sessionId={sessionId} discussion={{...discussion, comments: discussion.comments.filter(comment =>
      comment.anchor.workspace === workspace && comment.anchor.path === path && !comment.anchor.base)}}/>}
  </aside>}
  </div>;
}

type DiffDiscussion = {
  comments: DiffComment[];
  readOnly: boolean;
  canSend: boolean;
  onAdd: (anchor: DiffLineAnchor, text: string) => void;
  onRemove: (id: string) => void;
  onSend: (comment: DiffComment) => Promise<void>;
};

function ReviewPatch({ diff, onAdd }: { diff: WorktreeDiff; onAdd: DiffDiscussion['onAdd'] }) {
  const rows = useMemo(() => reviewRows(diff), [diff]);
  const [editing, setEditing] = useState<{ index: number; anchor: DiffLineAnchor }>();
  const [draft, setDraft] = useState('');
  const input = useRef<HTMLTextAreaElement>(null);
  useEffect(() => { input.current?.focus(); }, [editing]);

  return <div className="patch review-patch" aria-label="Git diff">
    {rows.map(({ raw, oldLine, newLine, kind, anchor }, index) => {
      const current = editing?.index === index && anchor && diffLocation(editing.anchor) === diffLocation(anchor)
        && editing.anchor.workspace === anchor.workspace && editing.anchor.base === anchor.base && editing.anchor.text === anchor.text;
      return <div key={index}>
        <div className={`review-patch-row ${kind ?? ''}`}>
          {anchor ? <button type="button" className="review-line-add" title={`Comment on ${diffLocation(anchor)}`}
            aria-label={`Comment on ${diffLocation(anchor)}`} aria-expanded={!!current}
            onClick={() => { setEditing({ index, anchor }); setDraft(''); }}>
            <MessageSquarePlus size={14} aria-hidden="true" />
          </button> : <span />}
          <span className="review-line-number" aria-hidden="true">{oldLine}</span>
          <span className="review-line-number" aria-hidden="true">{newLine}</span>
          <code>{raw || ' '}</code>
        </div>
        {current && <form className="review-note-form" onSubmit={event => {
          event.preventDefault();
          if (!draft.trim()) return;
          onAdd(anchor, draft.trim());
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

function DiffTabs({ patch, files, renderPatch }: { patch: string; files: ReactNode; renderPatch?: ReactNode }) {
  return <Tabs defaultValue="patch">
    <TabsList aria-label="Change views">
      <TabsTrigger value="patch">Diff</TabsTrigger>
      <TabsTrigger value="files">Files</TabsTrigger>
    </TabsList>
    <TabsContent value="patch">
      {patch ? <CodeBlock className="source-block"><CodeBlockHeader><CodeBlockTitle>Git diff</CodeBlockTitle><CodeBlockCopyButton value={patch}/></CodeBlockHeader>
        {renderPatch ?? <CodeBlockContent aria-label="Git diff">{patch.trimEnd().split('\n').map((line, index) =>
          <CodeBlockLine key={index} variant={line.startsWith('+') && !line.startsWith('+++') ? 'added'
            : line.startsWith('-') && !line.startsWith('---') ? 'removed' : 'default'}>{line}</CodeBlockLine>
        )}</CodeBlockContent>}
      </CodeBlock> : <p className="subtle">No tracked diff. Check Files for untracked changes.</p>}
    </TabsContent>
    <TabsContent value="files">{files}</TabsContent>
  </Tabs>;
}
