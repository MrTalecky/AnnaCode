import type { HistoryAnchor } from '../chat-history';
import { ArrowLeft, ArrowUpRight, FileText, FolderOpen, MessageSquare, Palette, Plus, X } from 'lucide-react';
import { useEffect, useState } from 'react';
import { changeProjectFolder, addProjectReferences, getProjectContext, removeProjectReference, revealProject, saveProjectContext, type Artifact, type ProjectContext } from '../desktop';
import { folderName, type Chat } from '../sessions';
import { Button } from './arc/button/button';
import { ProjectMemoryPanel } from './project-memory';
import { ProjectScenarios } from './project-scenarios';

export function ProjectHub({ displayName, project, chats, busy, memoryRevision, onBack, onNew, onDesign, onChat, onHistoryLink, onFiles, onScreenshot }: {
  displayName?: string;
  project: string;
  chats: Chat[];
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
  const [editing, setEditing] = useState<'instructions' | 'memory'>();
  const [draft, setDraft] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [revision, refresh] = useState(0);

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

  return <main className="section">
    <div className="section-content project-hub tab-reveal">
      <Button size="sm" variant="ghost" onClick={onBack}><ArrowLeft size={15} />All projects</Button>
      <header className="project-hub-heading">
        <div><h1>{displayName || folderName(project)}</h1><p title={project}>{project}</p></div>
        <Button size="sm" variant="secondary" onClick={() => {
          setError('');
          void revealProject(project).catch(error => setError(String(error)));
        }}><FolderOpen size={16} />Show in Folder</Button>
      </header>
      <div className="project-hub-body">
        <div className="project-conversations">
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
        </div>
        <section className="project-context" aria-label="Project context">
          <h2>Project context</h2>
          {error && <p className="activity-error" role="alert">{error}</p>}
          {!context ? error ? <Button size="sm" variant="secondary" onClick={() => { setError(''); refresh(value => value + 1); }}>Retry</Button>
            : <p className="subtle" role="status">Loading context…</p> : <>
            {(['instructions', 'memory'] as const).map(field => <section key={field}>
              <div className="project-context-heading">
                <h3>{field === 'instructions' ? 'Instructions' : 'Manual memory'}</h3>
                {editing !== field && <Button size="sm" variant="ghost" disabled={saving || !!editing} onClick={() => {
                  setDraft(context[field]); setEditing(field);
                }}>{context[field] ? 'Edit' : 'Add'}</Button>}
              </div>
              {editing === field ? <form onSubmit={async event => {
                event.preventDefault();
                if (saving) return;
                if (await change(() => saveProjectContext(project,
                  field === 'instructions' ? draft : context.instructions,
                  field === 'memory' ? draft : context.memory))) setEditing(undefined);
              }}>
                <textarea autoFocus aria-label={field === 'instructions' ? 'Project instructions' : 'Project memory'} value={draft} maxLength={4096}
                  onChange={event => setDraft(event.currentTarget.value)} />
                <div className="project-hub-actions">
                  <Button size="sm" disabled={saving} type="submit">Save</Button>
                  <Button size="sm" disabled={saving} variant="ghost" type="button" onClick={() => setEditing(undefined)}>Cancel</Button>
                </div>
              </form> : <p className="project-context-note">{context[field] || (field === 'instructions'
                ? 'Add guidelines for conversations in this project.' : 'Save decisions and facts for future conversations.')}</p>}
            </section>)}
            <section>
              <div className="project-context-heading"><h3>Additional folders</h3>
                <Button size="sm" variant="ghost" disabled={saving} onClick={() => void change(() => changeProjectFolder(project))}><Plus size={15}/>Add folder…</Button>
              </div>
              {!!context.folders?.length && <ul className="project-references">{context.folders.map(path => <li key={path}>
                <FolderOpen size={15}/><span title={path}>{path}</span>
                <Button size="sm" variant="ghost" disabled={saving} aria-label={'Remove folder '+path} onClick={() => void change(() => changeProjectFolder(project,path))}><X size={14}/></Button>
              </li>)}</ul>}
            </section>
            {context.learned_memory && <ProjectMemoryPanel project={project} memory={context.learned_memory} chats={chats}
              saving={saving} onChange={change} onChat={onChat} onHistoryLink={onHistoryLink} />}
            <section>
              <div className="project-context-heading"><h3>Reference files</h3>
                <Button size="sm" variant="ghost" disabled={saving} onClick={() => void change(() => addProjectReferences(project))}><Plus size={15} />Add files</Button>
              </div>
              {context.files.length ? <ul className="project-references">
                {context.files.map(file => <li key={file.id}><FileText size={15} /><span title={file.name}>{file.name}</span>
                  <Button size="sm" variant="ghost" aria-label={'Remove reference ' + file.name} disabled={saving}
                    onClick={() => void change(() => removeProjectReference(project, file.id))}><X size={14} /></Button>
                </li>)}
              </ul> : <p className="subtle">Add text documents or PDFs with selectable text.</p>}
            </section>
          </>}
          <section><Button size="sm" variant="ghost" onClick={onFiles}><ArrowUpRight size={15} />Project artifacts</Button></section>
        </section>
      </div>
    </div>
  </main>;
}
