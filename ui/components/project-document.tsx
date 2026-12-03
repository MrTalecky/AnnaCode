import { invoke } from '@tauri-apps/api/core';
import { useMemo, useState } from 'react';
import { RichTextEditor, markdownToHtml, htmlToMarkdown } from './arc/rich-text-editor/rich-text-editor';
import { JsonViewer } from './arc/json-viewer/json-viewer';
import { HighlightedCode, type SourceDiscussion } from './highlighted-code';
import { MarkdownReply } from './markdown-reply';
import { openMessageLink } from '../desktop';

type Location = { project: string; path: string; sessionId: string };
const drafts = new Map<string, { original: string; text: string }>();

export function DocumentReader({ location, text, editable, discussion }: { location: Location; text: string; editable: boolean; discussion?: SourceDiscussion }) {
  const key = JSON.stringify([location.sessionId, location.project, location.path]);
  const prior = drafts.get(key);
  const [original, setOriginal] = useState(prior?.original ?? text);
  const [draft, setDraft] = useState(prior?.text ?? text);
  const [editing, setEditing] = useState(!!prior);
  const [source, setSource] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const ext = location.path.split('.').at(-1)?.toLowerCase() ?? '';
  const markdown = ['md','markdown','mdown'].includes(ext);
  const document = markdown || ext === 'txt';
  const json = useMemo(() => {
    if (!['json','jsonl','ndjson','geojson','ipynb'].includes(ext)) return;
    try { return { data: ['jsonl','ndjson'].includes(ext) ? original.split(/\r?\n/).filter(line => line.trim()).map(line => JSON.parse(line)) : JSON.parse(original) }; }
    catch { return; }
  }, [original, ext]);
  const front = markdown ? original.match(/^---\r?\n[\s\S]*?\r?\n(?:---|\.\.\.)(?:\r?\n|$)/)?.[0] ?? '' : '';
  const body = original.slice(front.length);
  // Switch to source editing when this Markdown cannot round-trip through Arc's supported blocks.
  const rich = useMemo(() => markdown && htmlToMarkdown(markdownToHtml(body)) === body.trimEnd()
    && !/^(?:\s*\|.*\||\s*[-:]+\s*\|)|!\[|^\s*- \[[ xX]\]/m.test(body), [body, markdown]);
  const change = (value: string) => {
    setDraft(value);
    if (value === original) drafts.delete(key);
    else drafts.set(key, { original, text: value });
  };
  async function save() {
    setSaving(true); setError('');
    try {
      await invoke('save_project_document', { ...location, original, text: draft });
      setOriginal(draft); drafts.delete(key); setEditing(false);
    } catch (e) { setError(String(e)); }
    finally { setSaving(false); }
  }
  return <><div className="document-actions">
    {editing ? <><button disabled={saving} onClick={() => { change(original); setEditing(false); setError(''); }}>Discard edits</button>
      <button disabled={saving || draft === original} onClick={() => void save()}>Save</button></> :
      <>{(document || json) && <button onClick={() => setSource(!source)}>{source ? 'Read document' : 'View source'}</button>}
      {editable && document && <button onClick={() => setEditing(true)}>Edit</button>}</>}
  </div>{error && <p role="alert">{error}</p>}
  <article className="document-page" onClick={event => {
    const anchor = event.target instanceof Element && event.target.closest('a');
    if (anchor && !event.defaultPrevented) { event.preventDefault(); if (/^https?:/i.test(anchor.getAttribute('href') ?? '')) void openMessageLink(anchor.href).catch(e => setError(String(e))); }
  }}>
    {editing ? rich && !source ? <RichTextEditor key="edit" aria-label="Edit document" defaultMarkdown={draft.slice(front.length)}
      readOnly={saving} onChange={value => change(front + value.markdown + (body.match(/\s*$/)?.[0] ?? ''))}/>
      : <textarea aria-label="Edit source" disabled={saving} value={draft} onChange={e => change(e.target.value)}/> :
      source || (!document && !json) ? <HighlightedCode title={location.path} language={ext} text={original} discussion={discussion}/> :
      json ? <JsonViewer data={json.data}/> : <>
        {front && <details><summary>Document properties</summary><pre>{front}</pre></details>}
        {rich ? <RichTextEditor key={original} aria-label="Document" defaultMarkdown={body} readOnly/> :
          markdown ? <MarkdownReply text={body}/> : <div style={{whiteSpace:'pre-wrap'}}>{body}</div>}
      </>}
  </article></>;
}
