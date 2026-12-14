import { SharedMemory } from './shared-memory';
import { ArrowUpRight, Pencil, Trash2 } from 'lucide-react';
import { useState } from 'react';
import { findHistorySource, historyAuthor, type HistoryAnchor } from '../chat-history';
import { editProjectMemory, learnProjectHistory, setProjectMemory, type ProjectContext, type ProjectMemory } from '../desktop';
import { modelConnection, type Chat } from '../sessions';
import { Button } from './arc/button/button';
import { Switch } from './arc/switch/switch';

export function ProjectMemoryPanel({ project, memory, chats, saving, onChange, onChat, onHistoryLink }: {
  project: string;
  memory: ProjectMemory;
  chats: Chat[];
  saving: boolean;
  onChange: (operation: () => Promise<ProjectContext | null>) => Promise<boolean>;
  onChat: (chat: Chat) => void;
  onHistoryLink: (anchor: HistoryAnchor) => boolean;
}) {
  const [action, setAction] = useState<{ id: string; revision: number; kind: 'edit' | 'remove'; topic: string; text: string }>();
  const [draft, setDraft] = useState('');
  const [topic, setTopic] = useState('');
  const previous = chats.filter(chat => chat.entries.some(entry => entry.kind === 'agent'))
    .sort((a, b) => (b.updatedAt ?? 0) - (a.updatedAt ?? 0));
  const recent = previous[0];
  const bytes = new TextEncoder().encode(draft.trim()).length;
  const atCapacity = memory.entries.length >= memory.entry_limit;

  return <section aria-label="Automatic memory">
    <div className="project-context-heading">
      <h3>Automatic memory</h3>
      <Switch aria-label="Use automatic project memory" checked={memory.enabled} disabled={saving}
        onCheckedChange={enabled => void onChange(() => setProjectMemory(project, enabled))} />
    </div>
    <p className="subtle">{memory.enabled
      ? 'Review suggestions from completed conversations before using them here.'
      : 'Updates are paused and saved entries are excluded from model context.'}</p>
    <p className="subtle">{memory.entries.length} of {memory.entry_limit} entries saved.
      {memory.enabled && atCapacity && (memory.entries.every(entry => entry.edited)
        ? ' All saved entries have manual edits. New automatic entries need available space.'
        : ' Remove an entry to make room.')}</p>
    {memory.pending && memory.enabled && <p className="subtle" role="status">Updating project memory…</p>}
    {memory.error && memory.enabled && !memory.pending && <p className="activity-error" role="status">{memory.error}</p>}
    {memory.enabled && !!memory.proposals?.length && <div className="knowledge">
      <h4>Review suggestions · {memory.proposals.length}</h4>
      {memory.proposals.map(e=>{
        const chat = chats.find(c=>c.id===e.chat_id);
        const old = memory.entries.find(note=>note.id===e.id);
        const review = (text:string|null)=>onChange(()=>editProjectMemory(project,e.id,e.revision,{kind:'review',text}));
        return <form key={e.revision} onSubmit={event=>{event.preventDefault(); void review(String(new FormData(event.currentTarget).get('text')));}}>
          <strong>{e.topic}</strong><span>Local project · {e.base===null?'New':'Update'} · {e.kind==='decision'?'User quote':'Unverified result'}</span>
          {chat ? <Button type="button" variant="ghost" size="sm" onClick={()=>onChat(chat)}>{chat.title}</Button>:<span>Source unavailable</span>}
          {old && <p className="subtle">Current · {old.text}</p>}
          <textarea aria-label={'Suggestion for '+e.topic} name="text" required defaultValue={e.text} maxLength={768}/>
          <div className="project-hub-actions"><Button size="sm" type="submit" disabled={saving || !chat || (atCapacity && !old)}>Save locally</Button>
          <Button size="sm" type="button" variant="ghost" disabled={saving} onClick={()=>void review(null)}>Reject</Button></div>
        </form>;
      })}
    </div>}
    {memory.entries.length > 0 && <ul className="project-memory-entries">
      {[...memory.entries].reverse().map(entry => {
        const source = chats.find(chat => chat.id === entry.chat_id);
        const original = source && entry.source_message_id && findHistorySource(source, entry.source_message_id);
        const active = action?.id === entry.id ? action : undefined;
        const changed = !!active && entry.revision !== active.revision;
        return <li key={entry.id}>
          <div className="project-context-heading">
            <h4>{entry.topic}</h4>
            {!active && <div className="project-memory-actions">
              <Button size="sm" variant="ghost" title="Edit memory" aria-label={'Edit ' + entry.topic} disabled={saving}
                onClick={() => { setDraft(entry.text); setTopic(entry.topic); setAction({ ...entry, kind: 'edit' }); }}><Pencil size={14} /></Button>
              <Button size="sm" variant="ghost" title="Remove from memory" aria-label={'Remove ' + entry.topic} disabled={saving}
                onClick={() => setAction({ ...entry, kind: 'remove' })}><Trash2 size={14} /></Button>
            </div>}
          </div>
          {changed && <p className="subtle" role="status">{active.kind === 'edit' ? 'This entry changed. Saving combines edits to different fields.' : 'This entry changed. Reopen it before removing it.'}</p>}
          {active?.kind === 'edit' ? <form onSubmit={async event => {
            event.preventDefault();
            if (!saving && topic.trim() && bytes > 0 && bytes <= 768
              && await onChange(() => editProjectMemory(project, entry.id, active.revision, {
                kind: 'merge', topic, text: draft, base_topic: active.topic, base_text: active.text,
              }))) setAction(undefined);
          }}>
            <label>Topic <input value={topic} onChange={event => setTopic(event.currentTarget.value)} maxLength={100} /></label>
            <textarea autoFocus aria-label={'Memory entry for ' + entry.topic} value={draft} maxLength={768} onChange={event => setDraft(event.currentTarget.value)} />
            <div className="project-hub-actions">
              <Button size="sm" type="submit" disabled={saving || !topic.trim() || bytes === 0 || bytes > 768}>Save</Button>
              <Button size="sm" variant="ghost" type="button" disabled={saving} onClick={() => setAction(undefined)}>Cancel</Button>
              {bytes > 768 && <small className="subtle">Use up to 768 bytes.</small>}
            </div>
          </form> : <p className="project-context-note">{entry.text}</p>}
          {active?.kind === 'remove' ? <div className="project-hub-actions">
            <Button size="sm" variant="secondary" disabled={saving || changed} onClick={async () => {
              if (await onChange(() => editProjectMemory(project, entry.id, active.revision, { kind: 'remove' }))) setAction(undefined);
            }}>Remove from memory</Button>
            <Button size="sm" variant="ghost" disabled={saving} onClick={() => setAction(undefined)}>Cancel</Button>
          </div> : <div className="project-memory-meta">
            <span>{entry.kind === 'decision' ? 'Decision' : entry.kind === 'result' ? 'Result' : 'Note'}{entry.edited && entry.kind !== 'note' ? ' · Edited' : ''}</span>
            {original && source ? <a className="project-memory-source" title={source.title}
              href={`chat-history://${original.chat_id}/${original.message_id}`}
              onClick={event => {
                event.preventDefault();
                onHistoryLink({ chatId: original.chat_id, messageId: original.message_id });
              }}>
              <ArrowUpRight size={13} aria-hidden="true" />
              <span>{source.title}</span>
              <small> · {historyAuthor(original.author)}{original.date && <> · <time dateTime={original.date}>{original.date}</time></>}</small>
            </a> : <div className="project-memory-source-fallback">
              {entry.kind === 'decision' && <span>Source message unavailable</span>}
              {source && <Button size="sm" variant="ghost" title={source.title} onClick={() => onChat(source)}>
                <ArrowUpRight size={13} aria-hidden="true" /><span>{source.title}</span>
              </Button>}
            </div>}
          </div>}
        </li>;
      })}
    </ul>}
    {memory.entries.length === 0 && memory.enabled && !memory.pending && <p className="subtle">No decisions or results saved yet.</p>}
    {recent && <Button size="sm" variant="secondary" className="project-memory-learn"
      title={'Use ' + recent.connection.model + ' to review recent project conversations'}
      disabled={saving || memory.pending || !memory.enabled || !recent.connection.model.trim()}
      onClick={() => void onChange(() => learnProjectHistory(project, previous.slice(0, 24).map(chat => chat.id), modelConnection(recent)))}>
      Learn from past chats
    </Button>}
    {memory.enabled && <SharedMemory key={project} entries={memory.entries} project={project}/>}
  </section>;
}
