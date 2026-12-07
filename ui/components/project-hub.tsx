import { InlineName } from './inline-name';
import { ProjectFileList } from './project-file-list';
import * as Menu from '@radix-ui/react-dropdown-menu';
import type { HistoryAnchor } from '../chat-history';
import { ArrowLeft, ArrowUpRight, ChartNoAxesColumn, Clock, Ellipsis, FileText, Settings, FolderOpen, Files, GitBranch, CloudDownload, MessageSquare, PanelRight, Palette, Pin, PinOff, Plus, Search, Upload, X } from 'lucide-react';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { changeProjectFolder, addProjectReferences, getProjectContext, importProjectReferences, pinProjectReference, removeProjectReference, revealProject, saveProjectContext, type Artifact, type ProjectContext } from '../desktop';
import { folderName, type Chat, type LiveChat, type ModelSelection } from '../sessions';
import { Button } from './arc/button/button';
import { ProjectMemoryPanel } from './project-memory';
import type { ProjectAction } from './project-actions';
import { ArtifactCard } from './artifact-panel';
import { ProjectImport, type ProjectImportSource } from './project-import';
import { ProjectSettings, projectUsage, type ProjectSettingsPage } from './project-settings';
import { scheduleLabel, type ProjectSchedule } from '../project-schedule';
import { ProjectScenarios } from './project-scenarios';

export function ProjectHub({ displayName, project, chats, root, related, live, conversation, renderThread, startWithContext, onNewThreads, onOpenThread, busy, memoryRevision, onBack, onNew, onDesign, onChat, onHistoryLink, onFiles, onScreenshot, schedules, onToggleSchedule, scheduledWakeups, settingsRequest, onSettingsOpened, onManage, onRename, connections, threadModel, onCoordinatorModel, onThreadModel, onModelSettings }: {
  displayName?: string;
  settingsRequest?: object;
  onSettingsOpened: () => void;
  onRename: (name: string) => void;
  onManage: (action: ProjectAction) => void;
  connections: Chat[];
  threadModel?: ModelSelection;
  onCoordinatorModel: (model: ModelSelection) => void;
  onThreadModel: (model: ModelSelection | undefined) => void;
  onModelSettings: () => void;
  schedules: ProjectSchedule[];
  onToggleSchedule: (task: ProjectSchedule) => void;
  scheduledWakeups?: { enabled: boolean; error: string; toggle: () => void };
  project: string;
  chats: Chat[];
  root?: Chat;
  related: Chat[];
  live: Record<string, LiveChat>;
  conversation?: ReactNode;
  renderThread: (thread: Chat) => ReactNode;
  startWithContext: boolean;
  onNewThreads: (drafts: string[]) => Promise<Chat[]>;
  onOpenThread: (thread: Chat) => void;
  busy: boolean;
  memoryRevision: number;
  onBack: () => void;
  onNew: () => void;
  onDesign: () => void;
  onChat: (chat: Chat) => void;
  onHistoryLink: (anchor: HistoryAnchor) => boolean;
  onFiles: () => void;
  onScreenshot: (file: Artifact) => void;
}) {
  const [context, setContext] = useState<ProjectContext>();
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [revision, refresh] = useState(0);
  const [tab, setTab] = useState<'threads' | 'context' | 'scheduled'>(startWithContext ? 'context' : 'threads');
  const [importSource, setImportSource] = useState<ProjectImportSource>();
  const [settings, setSettings] = useState<ProjectSettingsPage>();
  const lastSettings = useRef<ProjectSettingsPage>('general');
  useEffect(() => { if (settings) lastSettings.current = settings; }, [settings]);
  useEffect(() => { if (settingsRequest) { setSettings('general'); onSettingsOpened(); } }, [settingsRequest, onSettingsOpened]);
  const body = useRef<HTMLDivElement>(null);
  const [ratio, setRatio] = useState(() => {
    try {
      const value = Number(localStorage.getItem('annacode/project-sidebar-width'));
      return value >= 28 && value <= 64 ? value : 42;
    } catch { return 42; }
  });
  useEffect(() => {
    try { localStorage.setItem('annacode/project-sidebar-width', String(ratio)); } catch {}
  }, [ratio]);
  function resize(value: number) { setRatio(Math.max(28, Math.min(64, value))); }
  const [threadOptions, setThreadOptions] = useState(false);
  const artifacts = [...new Map(chats.flatMap(item => item.entries.flatMap(entry =>
    entry.kind === 'artifact' ? [[JSON.stringify([entry.file.project, entry.file.path]), entry.file] as const] : []
  ))).values()];
  const scheduleCount = useRef(schedules.length);
  useEffect(() => {
    if (schedules.length > scheduleCount.current) {
      setTab('scheduled');
      setThreadId(undefined);
      setSearch(false);
      setQuery('');
      setPanel(true);
    }
    scheduleCount.current = schedules.length;
  }, [schedules.length]);
  const [renaming, setRenaming] = useState(false);
  const [panel, setPanel] = useState(true);
  const [threadId, setThreadId] = useState<string>();
  const [creating, setCreating] = useState(false);
  const [search, setSearch] = useState(false);
  const [query, setQuery] = useState('');
  const [taskListOpen, setTaskListOpen] = useState(false);
  const [taskList, setTaskList] = useState('');
  const [threadFilter, setThreadFilter] = useState<'active' | 'all'>('active');
  const thread = chats.find(item => item.id === threadId);
  const shown = (text: string) => text.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase());
  const threads = chats.filter(item => item.id !== root?.id && (threadFilter === 'all' || !item.archived));
  function showTab(next: typeof tab) {
    setTab(next);
    setThreadId(undefined);
    setQuery('');
    setSearch(false);
  }
  async function newThreads(drafts = ['']) {
    setCreating(true);
    try {
      const created = await onNewThreads(drafts);
      if (created.length) {
        showTab('threads');
        if (created.length === 1) setThreadId(created[0].id);
        setPanel(true);
        setTaskList(drafts.slice(created.length).join('\n'));
        if (created.length === drafts.length) setTaskListOpen(false);
      }
    } finally { setCreating(false); }
  }


  useEffect(() => {
    if (saving) return;
    let current = true;
    let timer: number | undefined;
    function load() {
      getProjectContext(project).then(result => {
        if (!current) return;
        setContext(result);
        if (result.learned_memory?.pending) timer = window.setTimeout(load, 750);
      }).catch(error => { if (current) setError(String(error)); });
    }
    load();
    return () => { current = false; window.clearTimeout(timer); };
  }, [project, revision, memoryRevision, saving]);

  async function change(operation: () => Promise<ProjectContext | null>) {
    setSaving(true);
    setError('');
    try {
      const result = await operation();
      if (result) setContext(result);
      return true;
    } catch (error) {
      setError(String(error));
      return false;
    } finally { setSaving(false); }
  }

  function referenceRows(files: ProjectContext['files']) {
    return <ProjectFileList rows={files.filter(file => shown(file.name)).map(file => ({ id: file.id, content: <div className="project-reference-row"
      draggable={!!root && !saving} onDragStart={event => event.dataTransfer.setData('application/x-annacode-project-reference', file.id)}>
      <FileText size={16} aria-hidden="true" /><span title={file.name} className="project-reference-name">{file.name}
        {root && <small>{file.name.includes('.') && file.name.split('.').at(-1)?.toUpperCase()}
          {file.bytes ? ' · ' + (file.bytes / 1024).toFixed(1) + ' KB' : ''}</small>}</span>
      {root && file.addedAt && <time dateTime={new Date(file.addedAt).toISOString()}>{new Date(file.addedAt).toLocaleDateString(undefined, { month: 'short', day: 'numeric' })}</time>}
      {root && <Button size="sm" variant="ghost" aria-label={(file.pinned ? 'Unpin ' : 'Pin ') + file.name} disabled={saving}
        onClick={() => void change(() => pinProjectReference(project, file.id, !file.pinned))}>
        {file.pinned ? <PinOff size={14} /> : <Pin size={14} />}
      </Button>}
      <Button size="sm" variant="ghost" aria-label={'Remove reference ' + file.name} disabled={saving}
        onClick={() => void change(() => removeProjectReference(project, file.id))}><X size={14} /></Button>
    </div> }))}/>;
  }

  return <main className={root ? 'project-workspace' : 'section'} aria-label={root ? 'Code project ' + (displayName || folderName(project)) : undefined}>
    <div className={root ? 'project-workspace-inner' : 'section-content project-hub tab-reveal'}>
      <header className="project-hub-heading">
        <Button size="sm" variant="ghost" aria-label="All projects" onClick={onBack}><ArrowLeft size={15} /><span className="project-action-label">All projects</span></Button>
        <div><h1>{renaming ? <InlineName value={displayName || folderName(project)} label="Rename project" onFinish={name => {
          if (name) onRename(name);
          setRenaming(false);
        }} /> : displayName || folderName(project)}</h1>{!root && <p title={project}>{project}</p>}</div>
        <Button className="project-reveal-folder" size="sm" variant="secondary" onClick={() => {
          setError('');
          void revealProject(project).catch(error => setError(String(error)));
        }}><FolderOpen size={16} />Show in Folder</Button>
        <Menu.Root>
          <Menu.Trigger asChild><Button size="sm" variant="ghost" aria-label="Project menu"><Ellipsis size={17} /></Button></Menu.Trigger>
          <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={5}>
            <Menu.Item className="chat-context-item" onSelect={() => {
              setError('');
              void revealProject(project).catch(error => setError(String(error)));
            }}>Show in Folder</Menu.Item>
            <Menu.Item className="chat-context-item" onSelect={() => setRenaming(true)}>Rename</Menu.Item>
            <Menu.Item className="chat-context-item" onSelect={() => setSettings('usage')}>
              Usage <small className="subtle">{projectUsage(chats).reduce((sum, row) => sum + row.tokens, 0).toLocaleString()} output tokens</small>
            </Menu.Item>
            {schedules.length > 0 && <Menu.Item className="chat-context-item" onSelect={() => { showTab('scheduled'); setPanel(true); }}>Scheduled</Menu.Item>}
            <Menu.Item className="chat-context-item" onSelect={() => { showTab('context'); setPanel(true); }}>Context</Menu.Item>
            <Menu.Item className="chat-context-item" onSelect={() => setSettings('extensions')}>Skills &amp; plugins</Menu.Item>
          </Menu.Content></Menu.Portal>
        </Menu.Root>
        <Button size="sm" variant="ghost" aria-label="Usage" onClick={() => setSettings('usage')}><ChartNoAxesColumn size={15} aria-hidden="true" /><span className="project-action-label">Usage</span></Button>
        <Button size="sm" variant="ghost" aria-label="Project settings" onClick={() => setSettings('general')}><Settings size={16} aria-hidden="true" /><span className="project-action-label">Settings</span></Button>
        {root && <Button size="sm" variant="ghost" aria-label="Project sidebar" aria-expanded={panel}
          onClick={() => setPanel(!panel)}><PanelRight size={17} /></Button>}
      </header>
      <div className={root ? 'project-workspace-body' : 'project-hub-body'} data-panel={root && panel || undefined} ref={body} style={{ '--project-rail-ratio': ratio + '%' } as CSSProperties}>
        {root ? <div className="project-conversations project-primary">
          {!!threads.length && <div className="project-related" aria-label="Project thread shortcuts">
            {threads.slice(0, 6).map(item => <Button key={item.id} size="sm" variant="ghost" onClick={() => {
              showTab('threads'); setThreadId(item.id); setPanel(true);
            }}><MessageSquare size={14} aria-hidden="true" />{item.title}</Button>)}
          </div>}
          {!root.entries.length && !!related.length && <div className="project-related" aria-label="Related conversation titles">
            {related.slice(0, 3).map(item => <Button key={item.id} size="sm" variant="ghost" onClick={() => onChat(item)}>{item.title}</Button>)}
          </div>}
          {conversation}
        </div> : <div className="project-conversations">
          <div className="project-hub-actions">
            <Button size="sm" onClick={onNew} disabled={busy}><Plus size={16} />New conversation</Button>
            <Button size="sm" variant="secondary" onClick={onDesign} disabled={busy}><Palette size={16} />New design</Button>
          </div>
          <ProjectScenarios project={project} revision={memoryRevision} onScreenshot={onScreenshot} />
          <h2>Conversations</h2>
          {chats.length ? <ul className="catalog">
            {chats.map(chat => <li key={chat.id}><button className="catalog-row catalog-button" onClick={() => onChat(chat)}>
              <MessageSquare size={17} /><span className="catalog-copy"><strong>{chat.title}</strong><small>{chat.archived ? 'Archived Code' : chat.mode === 'code' ? 'Code' : 'Chat'}</small></span><ArrowUpRight size={15} />
            </button></li>)}
          </ul> : <p className="subtle">Start a conversation using this project’s context.</p>}
        </div>}
        {root && panel && <div role="separator" aria-label="Resize project sidebar" aria-orientation="vertical"
          aria-valuemin={28} aria-valuemax={64} aria-valuenow={ratio} tabIndex={0} className="project-resizer"
          onPointerDown={event => {
            if (event.button !== 0) return;
            event.preventDefault();
            event.currentTarget.focus({ preventScroll: true });
            event.currentTarget.setPointerCapture(event.pointerId);
          }}
          onPointerMove={event => {
            if (!event.currentTarget.hasPointerCapture(event.pointerId)) return;
            const area = body.current?.getBoundingClientRect();
            if (area) resize(100 * (area.right - event.clientX) / area.width);
          }}
          onKeyDown={event => {
            if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
            event.preventDefault();
            resize(event.key === 'Home' ? 28 : event.key === 'End' ? 64 : ratio + (event.key === 'ArrowLeft' ? 4 : -4));
          }} />}
        {(!root || panel) && <aside className={root ? 'project-side' : undefined} aria-label={root ? 'Project sidebar' : undefined}>
          {root && <div className="project-side-toolbar" aria-label="Project panel views">
            <Button size="sm" variant="ghost" aria-pressed={tab === 'threads'} onClick={() => showTab('threads')}>Threads</Button>
            <Button size="sm" variant="ghost" aria-pressed={tab === 'context'} onClick={() => showTab('context')}>Context</Button>
            {schedules.length > 0 && <Button size="sm" variant="ghost" aria-pressed={tab === 'scheduled'} onClick={() => showTab('scheduled')}>Scheduled</Button>}
            <Button size="sm" variant="ghost" aria-label="New project thread" disabled={busy || creating} onClick={() => void newThreads()}><Plus size={16} /></Button>
            {tab === 'threads' && <Button size="sm" variant="ghost" aria-label="Thread options" aria-expanded={threadOptions} onClick={() => setThreadOptions(!threadOptions)}><Ellipsis size={16} /></Button>}
            <Button size="sm" variant="ghost" className="project-side-search" aria-label="Search project pane" disabled={tab === 'scheduled'} aria-expanded={search}
              onClick={() => { setSearch(!search); setQuery(''); }}><Search size={16} /></Button>
          </div>}
          {root && search && tab !== 'scheduled' && <input className="project-side-filter" autoFocus aria-label={tab === 'threads' ? 'Search threads' : 'Search context'}
            value={query} onChange={event => setQuery(event.currentTarget.value)} />}
          {tab === 'scheduled' ? <section className="project-schedules workspace-content-in" aria-label="Scheduled tasks">
            {schedules.length ? <ul className="catalog">{schedules.map(task => <li className="catalog-row" key={task.id}>
              <Clock size={17} aria-hidden="true" />
              <div className="catalog-copy"><strong title={task.prompt}>{task.prompt}</strong>
                <small>{scheduleLabel(task)} · {task.enabled ? task.dispatch ? 'Waiting to dispatch' : `Next run ${new Date(task.next).toLocaleString()}` : 'Paused'}</small></div>
              <button type="button" className="project-schedule-switch" role="switch" aria-checked={task.enabled}
                aria-label={task.prompt} onClick={() => onToggleSchedule(task)}><span /></button>
            </li>)}</ul> : <div className="project-side-empty"><Clock size={25} aria-hidden="true" />
              <p>Ask in a project conversation to schedule recurring work, like a daily digest or a weekly report.</p>
            </div>}
            {scheduledWakeups && <label className="project-schedule-wakeup">
              <input type="checkbox" checked={scheduledWakeups.enabled} onChange={scheduledWakeups.toggle}/>
              Open AnnaCode in the background when a task is due
            </label>}
            {scheduledWakeups?.error && <p className="subtle project-schedule-note" role="alert">{scheduledWakeups.error}</p>}
            <p className="subtle project-schedule-note">Uses this device’s time zone. {scheduledWakeups ? 'Calendar wakeups apply to all enabled project schedules while you’re logged in to macOS.' : 'AnnaCode needs to be open at the scheduled time.'}</p>
          </section> : root && tab === 'threads' ? thread ? <div className="project-thread workspace-content-in" key={thread.id}>
            <div className="project-thread-heading"><Button variant="ghost" size="sm" onClick={() => setThreadId(undefined)}><ArrowLeft size={15} />Threads</Button><strong>{thread.title}</strong><Button size="sm" variant="ghost" aria-label="Open thread in workspace" onClick={() => onOpenThread(thread)}><ArrowUpRight size={16} /></Button></div>
            {renderThread(thread)}
          </div> : <section className="project-thread-list workspace-content-in" aria-label="Project threads">
            {artifacts.length > 0 && <section className="project-thread-artifacts" aria-label="Project thread artifacts">
              <h3 className="project-section-label"><Files size={14} aria-hidden="true" />Artifacts</h3><ProjectFileList rows={artifacts.map(file => ({ id: JSON.stringify([file.project, file.path]), content: <ArtifactCard compact file={file} onPreview={onScreenshot} /> }))}/>
            </section>}
            {threadOptions && <div className="project-thread-list-actions">
              <Button size="sm" variant="ghost" disabled={busy || creating} aria-expanded={taskListOpen}
                onClick={() => setTaskListOpen(!taskListOpen)}>Create threads from a list</Button>
              {taskListOpen && <form onSubmit={event => {
                event.preventDefault();
                const drafts = taskList.split(/\r?\n/).map(line => line.trim().replace(/^(?:[-*]|\d+[.)])\s+/, '')).filter(Boolean);
                if (drafts.length && drafts.length <= 6) void newThreads(drafts);
              }}>
                <label>One task per line, up to six<textarea value={taskList} disabled={creating} maxLength={3000}
                  onChange={event => setTaskList(event.currentTarget.value)} /></label>
                <Button size="sm" type="submit" disabled={creating || !taskList.trim() || taskList.trim().split(/\r?\n/).filter(line => line.trim()).length > 6}>Create thread drafts</Button>
              </form>}
            </div>}
            {threadOptions && chats.some(item => item.id !== root.id) && <label className="project-thread-filter">Show <select value={threadFilter} onChange={event => setThreadFilter(event.currentTarget.value === 'all' ? 'all' : 'active')}>
              <option value="active">Active</option><option value="all">All threads</option>
            </select></label>}
            {threads.some(item => shown(item.title)) ? <ul className="catalog">{threads.filter(item => shown(item.title)).map(item =>
              <li key={item.id}><button type="button" className="catalog-row catalog-button" onClick={() => setThreadId(item.id)}>
                <MessageSquare size={16} aria-hidden="true" /><span className="catalog-copy"><strong>{item.title}</strong>{(item.archived || live[item.id]?.running || item.queued?.length || item.entries.length > 0) ? <small>{item.archived ? 'Archived' : live[item.id]?.running ? live[item.id].status : item.queued?.length ? 'Queued' :
                  item.entries.filter(entry => entry.kind === 'artifact').length ? `${item.entries.filter(entry => entry.kind === 'artifact').length} artifacts` : 'Conversation'}</small> : null}</span><ArrowUpRight size={15} aria-hidden="true" />
              </button></li>)}</ul> : <div className="project-side-empty"><MessageSquare size={25} aria-hidden="true" />
              <p>{query ? 'No matching threads.' : 'No threads yet. Ask for work in the project chat or start a thread.'}</p>
            </div>}
          </section> : <section className="project-context workspace-content-in" aria-label="Project context">
          <div className="project-context-title">
            <h2>All files</h2>
            {<Menu.Root>
              <Menu.Trigger asChild><Button size="sm" variant="ghost" disabled={saving || !context} aria-label="Add project context"><Plus size={16} /></Button></Menu.Trigger>
              <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={5}>
                <Menu.Item className="chat-context-item" onSelect={() => void change(() => addProjectReferences(project))}><FileText size={16} />Add files…</Menu.Item>
                <Menu.Item className="chat-context-item" onSelect={() => void change(() => changeProjectFolder(project))}><FolderOpen size={16} />Link a folder…</Menu.Item>
                <Menu.Item className="chat-context-item" onSelect={() => setImportSource('drive')}><CloudDownload size={16} />Add a Google Drive file…</Menu.Item>
                <Menu.Item className="chat-context-item" onSelect={() => setImportSource('github')}><GitBranch size={16} />Add a GitHub file…</Menu.Item>
                <Menu.Item className="chat-context-item" onSelect={() => setImportSource('artifact')}><Files size={16} />Add an artifact…</Menu.Item>
              </Menu.Content></Menu.Portal>
            </Menu.Root>}
          </div>
          {error && <p className="activity-error" role="alert">{error}</p>}
          {!context ? error ? <Button size="sm" variant="secondary" onClick={() => { setError(''); refresh(value => value + 1); }}>Retry</Button>
            : <p className="subtle" role="status">Loading context…</p> : <>
            <section>
              <div className="project-context-heading">
                <h3 className="project-section-label"><FileText size={14} aria-hidden="true" />Instructions</h3>
                {!editing && <Button size="sm" variant="ghost" disabled={saving || !!editing} onClick={() => {
                  setDraft(context.instructions); setEditing(true);
                }}>{context.instructions ? 'Edit' : 'Add'}</Button>}
              </div>
              {editing ? <form onSubmit={async event => {
                event.preventDefault();
                if (saving) return;
                if (await change(() => saveProjectContext(project,
                  draft, context.memory))) setEditing(false);
              }}>
                <textarea autoFocus aria-label="Project instructions" value={draft} maxLength={4096}
                  onChange={event => setDraft(event.currentTarget.value)} />
                <div className="project-hub-actions">
                  <Button size="sm" disabled={saving} type="submit">Save</Button>
                  <Button size="sm" disabled={saving} variant="ghost" type="button" onClick={() => setEditing(false)}>Cancel</Button>
                </div>
              </form> : <p className="project-context-note">{context.instructions || 'None yet'}</p>}
            </section>
            <section>

              {!context.files.length && <div className="project-context-drop" onDragOver={event => {
                if (!saving && event.dataTransfer.types.includes('Files')) {
                  event.preventDefault(); event.stopPropagation(); event.dataTransfer.dropEffect = 'copy';
                }
              }} onDrop={event => {
                event.preventDefault(); event.stopPropagation();
                const dropped = Array.from(event.dataTransfer.files);
                if (!saving && dropped.length) void change(() => importProjectReferences(project, dropped));
              }}>
                <Upload size={19} aria-hidden="true" />
                <strong>Drag files in</strong>
                <span>Files here are shared with project threads.</span>
                <Button size="sm" variant="secondary" disabled={saving} onClick={() => void change(() => addProjectReferences(project))}>Upload files</Button>
              </div>}
              {root && !!context.files.length && <div className="project-context-pinned" onDragOver={event => {
                if (!saving && event.dataTransfer.types.includes('application/x-annacode-project-reference')) event.preventDefault();
              }} onDrop={event => {
                event.preventDefault();
                const id = event.dataTransfer.getData('application/x-annacode-project-reference');
                if (!saving && context.files.some(file => file.id === id)) void change(() => pinProjectReference(project, id, true));
              }}>
                <h4>Pinned</h4>
                {context.files.some(file => file.pinned) ? referenceRows(context.files.filter(file => file.pinned))
                  : <p className="subtle">Drag a reference here or use its pin button.</p>}
              </div>}
              {context.files.length ? referenceRows(root ? context.files.filter(file => !file.pinned) : context.files)
                : null}
            </section>
            {!!context.folders?.length && <ul className="project-references">{context.folders.filter(shown).map(path => <li key={path}><FolderOpen size={15} /><span title={path}>{path}</span><Button size="sm" variant="ghost" aria-label={'Remove folder '+path} disabled={saving} onClick={() => void change(() => changeProjectFolder(project,path))}><X size={14} /></Button></li>)}</ul>}
          </>}
          <section><Button size="sm" variant="ghost" onClick={onFiles}><ArrowUpRight size={15} />Project artifacts</Button></section>
        </section>}
        </aside>}
      </div>
      {importSource && <ProjectImport source={importSource} project={project} onClose={() => setImportSource(undefined)}
        onImported={next => { setContext(next); setError(''); setImportSource(undefined); }} />}
      <ProjectSettings open={!!settings} page={settings ?? lastSettings.current} onPage={setSettings} onClose={() => setSettings(undefined)}
        onContext={() => { setSettings(undefined); showTab('context'); setPanel(true); }}
        name={displayName || folderName(project)} folder={project} chats={chats} files={context?.files.length}
        root={root} connections={connections} threadModel={threadModel} onCoordinatorModel={onCoordinatorModel}
        onThreadModel={onThreadModel} onModelSettings={onModelSettings}
        onRename={() => { setSettings(undefined); setRenaming(true); }}
        onArchive={() => { setSettings(undefined); onManage('archive'); }}
        instructions={context?.instructions} saveInstructions={value => context ? change(() => saveProjectContext(project, value, context.memory)) : Promise.resolve(false)}
        memory={context && <>
          {context.learned_memory && <ProjectMemoryPanel project={project} memory={context.learned_memory} chats={chats}
            saving={saving} onChange={change} onChat={onChat} onHistoryLink={onHistoryLink} />}
        </>}
        manualMemory={context?.memory} saveMemory={value => context ? change(() => saveProjectContext(project, context.instructions, value)) : Promise.resolve(false)}
        error={error} />
    </div>
  </main>;
}
