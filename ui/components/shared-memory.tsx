import { invoke } from '@tauri-apps/api/core';
import { useEffect, useRef, useState } from 'react';
import { Button } from './arc/button/button';
import type { ProjectMemoryEntry } from '../desktop';

type Fact = Record<'id'|'topic'|'text'|'reference'|'folder'|'kind'|'scope'|'source'|'repo'|'service'|'environment'|'sha'|'lines'|'author'|'date', string> & {
  muted: boolean; revision: number; history: {author:string; date:string; revision:number}[];
};
type View = { user:string; product:string; version:string; repo:string; sources:string[]; publish:string[]; facts:Fact[] };
type Draft = { fact?:Fact; local?:ProjectMemoryEntry };
const fields = ['topic','folder','reference','service','environment','sha','lines'] as const;

export function SharedMemory({ project, entries }: { project:string; entries:ProjectMemoryEntry[] }) {
  const [view,setView] = useState<View|null>(null);
  const [draft,setDraft] = useState<Draft>();
  const [error,setError] = useState(false);
  const [busy,setBusy] = useState(false);
  const [remove,setRemove] = useState<string>();
  const [folder,setFolder] = useState('');
  const serial = useRef(0);
  async function refresh(action?:object) {
    const current = ++serial.current;
    setBusy(true);
    setError(false);
    try {
      if (action) await invoke('shared_memory',{project,action});
      const next = await invoke<View|null>('shared_memory',{project,action:{op:'list'}});
      if (current === serial.current) { setView(next); setDraft(undefined); setRemove(undefined); }
    } catch {
      if (current === serial.current) {setView(null); setDraft(undefined); setError(true);}
    } finally { if (current === serial.current) setBusy(false); }
  }
  useEffect(() => {
    void refresh();
    const hide = () => {
      if (document.hidden) { serial.current++; setView(null); setDraft(undefined); }
      else void refresh();
    };
    document.addEventListener('visibilitychange',hide);
    return () => { serial.current++; document.removeEventListener('visibilitychange',hide); };
  },[project]);
  if (error) return <p role="alert">Shared memory unavailable. Check access and revision. <Button size="sm" onClick={()=>void refresh()}>Refresh</Button></p>;
  if (!view) return null;
  const fact = draft?.fact;
  const initial = fact ?? draft?.local;
  return <section className="knowledge">
    <div className="project-context-heading"><h3>Shared memory</h3>
      <Button size="sm" variant="ghost" disabled={busy} onClick={()=>void refresh()}>Refresh</Button></div>
    <p className="subtle">{view.product} · {view.version} · {view.user} · Use /recall with a topic or folder in chat.</p>
    {!draft && <div className="project-hub-actions">
      <Button size="sm" variant="secondary" disabled={busy || !view.sources.length} onClick={()=>setDraft({})}>New fact</Button>
      {!!entries.length && !!view.sources.length && <select aria-label="Prepare a copy for publication" value="" onChange={e=>setDraft({local:entries.find(x=>x.id===e.target.value)})}>
        <option value="" disabled>Copy a local note…</option>{entries.map(e=><option key={e.id} value={e.id}>{e.topic}</option>)}
      </select>}
    </div>}
    {!view.sources.length && <p className="subtle">No authorized sources for this version.</p>}
    {draft && <form onSubmit={event=>{
      event.preventDefault();
      const data = Object.fromEntries(new FormData(event.currentTarget));
      if (!busy) void refresh({...data,op:fact?'update':'create',id:fact?.id,revision:fact?.revision,
        scope:fact?.scope ?? data.scope,source:fact?.source ?? data.source,confirm:data.confirm==='on'});
    }}>
      <label>Audience<select name="scope" disabled={!!fact} defaultValue={fact?.scope}>{view.publish.map(s=><option key={s}>{s}</option>)}</select></label>
      <label>Source access<select name="source" disabled={!!fact} defaultValue={fact?.source}>{view.sources.map(s=><option key={s}>{s}</option>)}</select></label>
      <label>Evidence type<select name="kind" defaultValue={fact?.kind ?? (initial?.kind==='decision'?'decision':'observation')}>
        {['observation','decision','hypothesis','defect','limitation'].map(k=><option key={k}>{k}</option>)}
      </select></label>
      {fields.map(k=><label key={k}>{k==='reference'?'Source document, issue or run':k==='sha'?'Commit SHA':k[0].toUpperCase()+k.slice(1)}
        <input name={k} required={['topic','folder','reference'].includes(k)} defaultValue={k==='topic'?initial?.topic:fact?.[k]} maxLength={256}/></label>)}
      <label>Fact<textarea name="text" defaultValue={initial?.text} required maxLength={768}/></label>
      <label className="confirm"><input type="checkbox" required name="confirm"/>Share these fields with the selected audience. Exclude secrets and private details.</label>
      <div className="project-hub-actions"><Button size="sm" type="submit" disabled={busy}>{fact?'Update fact':'Publish fact'}</Button>
        <Button size="sm" type="button" variant="ghost" onClick={()=>setDraft(undefined)}>Cancel</Button></div>
    </form>}
    {!!view.facts.length && <select aria-label="Filter by folder" value={folder} onChange={e=>setFolder(e.target.value)}>
      <option value="">All folders</option>{Array.from(new Set(view.facts.map(f=>f.folder))).map(f=><option key={f}>{f}</option>)}
    </select>}
    <ul className="project-memory-entries">{view.facts.filter(f=>!folder || folder===f.folder).map(f=><li key={f.id}>
      <h4>{f.topic}</h4>
      <p className="subtle">{f.scope} · {f.folder} · {f.kind} · {f.author}</p>
      <p className="project-context-note">{f.text}</p>
      <p className="subtle">{[f.repo,f.service,f.environment,f.source,f.reference,f.sha,f.lines].filter(Boolean).join(' · ')}</p>
      <details><summary>History · {f.revision}</summary>{f.history.map(h=><p key={h.revision}>v{h.revision} · {h.author} · {new Date(h.date).toLocaleString()}</p>)}</details>
      <div className="project-hub-actions">
        <Button size="sm" disabled={busy} variant="ghost" onClick={()=>void refresh({op:'mute',id:f.id,muted:!f.muted})}>{f.muted?'Use in chat':'Hide from chat'}</Button>
        {f.author===view.user && f.repo===view.repo && !draft && <>
          <Button size="sm" disabled={busy} variant="ghost" onClick={()=>setDraft({fact:f})}>Edit</Button>
          <Button size="sm" disabled={busy} variant="ghost" onClick={()=>remove===f.id?void refresh({op:'revoke',id:f.id,revision:f.revision}):setRemove(f.id)}>{remove===f.id?'Confirm revocation':'Revoke'}</Button>
          {remove===f.id && <Button size="sm" variant="ghost" onClick={()=>setRemove(undefined)}>Cancel</Button>}
        </>}
      </div>
    </li>)}</ul>
  </section>;
}
