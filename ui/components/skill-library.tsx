import { ChevronDown, CodeXml, Eye, FileText, Plus, ScrollText } from 'lucide-react';
import { useEffect, useState } from 'react';
import { skillMarkdown, type SkillProposal } from '../chat-cards';
import { listPlugins, readPluginSkill, saveSkillProposal, type LocalPlugin } from '../desktop';
import type { SelectedSkill } from '../sessions';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { Switch } from './arc/switch/switch';
import { MarkdownReply } from './markdown-reply';

type Document = Awaited<ReturnType<typeof readPluginSkill>> & { id: string };
const blank = { name: '', description: '', instructions: '' };

export function SkillLibrary({ plugins, busy, onToggle, onUse, onRefresh, create, initial, template }: {
  plugins: LocalPlugin[];
  busy: boolean;
  onToggle: (plugin: LocalPlugin, enabled: boolean) => void;
  onUse: (skill: SelectedSkill) => void;
  onRefresh: (plugins: LocalPlugin[]) => void;
  create: number; initial?: string; template?: SkillProposal;
}) {
  const items = plugins.flatMap(plugin => plugin.skills.map(skill => ({ plugin, skill })));
  const [selected, select] = useState(initial ?? '');
  const current = items.find(item => item.skill.id === selected) ?? items[0];
  const id = current?.skill.id;
  const folder = current?.plugin.folder;
  const [doc, setDoc] = useState<Document>();
  const [draft, setDraft] = useState<SkillProposal>();
  const [mode, setMode] = useState<'preview' | 'source'>('preview');
  const [error, setError] = useState('');
  const [saving, setSaving] = useState(false);
  const editing = !!draft;
  function start() {
    setDraft(blank);
    setError('');
    setMode('preview');
  }
  useEffect(() => { if (create && !draft) setDraft(template ?? blank); }, [create]);
  useEffect(() => {
    if (!id || !folder || editing) return;
    let active = true;
    setDoc(undefined);
    setError('');
    readPluginSkill(folder, id).then(data => {
      if (active) setDoc({ ...data, id });
    }).catch(reason => { if (active) setError(String(reason)); });
    return () => { active = false; };
  }, [folder, id, editing]);

  async function save(value: SkillProposal) {
    setSaving(true);
    setError('');
    try {
      await saveSkillProposal(value);
      setDraft(undefined);
      select('personal:' + value.name);
      onRefresh(await listPlugins());
    } catch (reason) {
      setError(String(reason));
    } finally {
      setSaving(false);
    }
  }

  const loaded = doc?.id === id ? doc : undefined;
  const text = draft ?? loaded;
  return <div className="skill-library">
    <aside>
      <header><h2>Skills</h2><Button size="sm" variant="ghost" aria-label="Create skill" disabled={editing || saving || busy} onClick={start}><Plus size={16}/></Button></header>
      {['Personal skills', 'Imported skills'].map((group, index) => {
        const rows = items.filter(item => item.skill.id.startsWith('personal:') === (index === 0));
        return rows.length > 0 && <details open key={group}><summary><ChevronDown size={14} aria-hidden="true"/>{group}</summary>
          {rows.map(({ plugin, skill }) => <button key={skill.id} disabled={editing || saving} aria-current={skill.id === id && !editing} onClick={() => select(skill.id)}>
            <span className="skill-icon"><ScrollText size={14} aria-hidden="true"/></span>
            <span>{skill.name}</span>
            {id === skill.id && !editing && <><ChevronDown size={14} aria-hidden="true"/><small className="skill-file"><FileText size={13} aria-hidden="true"/>SKILL.md</small></>}
            {!plugin.enabled && <small>Disabled</small>}
          </button>)}
        </details>;
      })}
    </aside>
    <section>
      {error && <p role="alert" className="activity-error">{error}</p>}
      {draft ? <form onSubmit={event => { event.preventDefault(); void save(draft); }}>
        <header><h2>{draft.target ? 'Edit skill' : 'Create skill'}</h2>
          <Button type="button" size="sm" variant="ghost" disabled={saving} onClick={() => { setDraft(undefined); setError(''); }}>Cancel</Button>
          <Button type="submit" size="sm" disabled={saving || busy || !draft.instructions.trim() || !draft.description.trim() || !draft.name}>{saving ? 'Saving…' : 'Save skill'}</Button>
        </header>
        <label>Name<input autoFocus required title="Use lowercase letters, digits and single hyphens" readOnly={!!draft.target} maxLength={64} pattern="[a-z0-9]+(-[a-z0-9]+)*" placeholder="summarize-notes" value={draft.name} onChange={e => setDraft({...draft, name:e.target.value})}/></label>
        <label>Description<textarea rows={2} required maxLength={1024} placeholder="When should this skill be used?" value={draft.description} onChange={e => setDraft({...draft, description:e.target.value})}/></label>
        <label>Instructions<textarea className="skill-instructions" required rows={9} placeholder="Write the steps in Markdown" value={draft.instructions} onChange={e => setDraft({...draft, instructions:e.target.value})}/></label>
      </form> : current ? <>
        <header><h2>{current.skill.name}</h2>
          {loaded?.revision && <Button size="sm" variant="ghost" disabled={busy || saving} onClick={() => setDraft({name:current.skill.name, description:loaded.description, instructions:loaded.instructions, target:id, base_revision:loaded.revision!})}>Edit</Button>}
          <Button size="sm" disabled={busy || saving || !current.plugin.enabled} onClick={() => onUse({id:current.skill.id, name:current.skill.name, folder:current.plugin.folder})}>Use skill</Button>
          <Switch title="Enable or disable the entire plugin" aria-label="Enable plugin" checked={current.plugin.enabled} disabled={busy || saving} onCheckedChange={enabled => onToggle(current.plugin, enabled)}/>
        </header>
        <div className="skill-meta">
          <div><small>Added by</small>{loaded?.revision ? 'You' : current.plugin.name}</div>
          <div><small>File</small>SKILL.md</div>
        </div>
        <small>Description</small>
        <p>{loaded?.description ?? current.skill.description}</p>
        {!loaded && !error && <p role="status">Loading SKILL.md…</p>}
      </> : <p>No skills to display. Use + to create a personal skill.</p>}
      {text && (!draft || draft.instructions.trim()) && <article>
        <header><span>SKILL.md</span>
        <AnimatedChoices label="Skill view" value={mode} choices={[{value:'preview', label:'Preview', icon:<Eye size={16}/>}, {value:'source', label:'Code', icon:<CodeXml size={16}/>}]} onChange={setMode}/></header>
        {mode === 'preview' ? <div className="skill-preview"><MarkdownReply text={text.instructions}/></div> :
          <ol className="skill-source">{(draft ? skillMarkdown(draft) : loaded!.source).split('\n').map((line,i) => <li key={i}>{line || '\u200b'}</li>)}</ol>}
      </article>}
    </section>
  </div>;
}
