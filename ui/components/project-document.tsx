import { Code2, FileText, Pencil } from 'lucide-react';
import { createPortal } from 'react-dom';
import { invoke } from '@tauri-apps/api/core';
import { useEffect, useMemo, useRef, useState } from 'react';
import { RichTextEditor, markdownToHtml, htmlToMarkdown } from './arc/rich-text-editor/rich-text-editor';
import { JsonViewer } from './arc/json-viewer/json-viewer';
import { HighlightedCode, type SourceDiscussion, type SourceRange } from './highlighted-code';
import { MarkdownReply } from './markdown-reply';
import { openMessageLink } from '../desktop';
import { documentDraftKey, readDocumentDraft, storeDocumentDraft } from '../document-drafts';

type Location = { project: string; workingPath: string; path: string; sessionId: string };
type SaveResult = { status: 'saved' } | { status: 'conflict'; current: string | null };

export function DocumentReader({ location, text, editable, discussion, onSave, actionsTarget, range }: { location: Location; text: string; editable: boolean; discussion?: SourceDiscussion; range?: SourceRange; onSave: () => void; actionsTarget?: HTMLDivElement | null }) {
  const key = documentDraftKey(location.sessionId, location.workingPath, location.path);
  const prior = readDocumentDraft(key);
  const [original, setOriginal] = useState(prior?.original ?? text);
  const [draft, setDraft] = useState(prior?.text ?? text);
  const [editing, setEditing] = useState(!!prior);
  const [source, setSource] = useState(prior?.source ?? !!range);
  useEffect(() => { if (range && !editing) setSource(true); }, [range, editing]);
  const inFlight = useRef(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [conflict, setConflict] = useState<{ current: string | null }>();
  const [showDisk, setShowDisk] = useState(false);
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
    if (value === original) storeDocumentDraft(key);
    else storeDocumentDraft(key, { original, text: value, source });
  };
  async function save() {
    if (!editable || inFlight.current || draft === original || conflict) return;
    inFlight.current = true;
    setSaving(true); setError('');
    try {
      const result = await invoke<SaveResult>('save_project_document', { ...location, original, text: draft });
      if (result.status === 'conflict') {
        setConflict(result);
        return;
      }
      setOriginal(draft);
      storeDocumentDraft(key);
      setEditing(false);
      onSave();
    } catch (e) { setError(String(e)); }
    finally { inFlight.current = false; setSaving(false); }
  }
  async function checkCurrent() {
    if (inFlight.current) return;
    inFlight.current = true;
    setSaving(true);
    setError('');
    try {
      const { sessionId, project, path } = location;
      const current = await invoke<{kind: string; working_path: string; text: string}>('browse_project', {sessionId, project, path});
      if (current.kind !== 'file' || current.working_path !== location.workingPath) throw new Error('Reopen the file in the correct worktree.');
      setConflict(current.text === original ? undefined : {current: current.text});
      setShowDisk(current.text !== original);
    } catch (e) { setError(String(e)); }
    finally { inFlight.current = false; setSaving(false); }
  }
  function discard() {
    const next = conflict?.current ?? original;
    setOriginal(next);
    setDraft(next);
    storeDocumentDraft(key);
    setEditing(false);
    setConflict(undefined);
    setShowDisk(false);
    setError('');
  }
  const crlf = original.includes('\r\n') && !original.replaceAll('\r\n', '').includes('\n');

  const actions = <div className="document-actions">
    {editing ? <><button disabled={saving} onClick={discard}>{conflict?.current != null ? 'Discard draft and open disk version' : 'Discard edits'}</button>
      <button disabled={saving || draft === original || !!conflict} onClick={() => void save()}>Save</button></> :
      <>{(document || json) && <button className="file-format-action" aria-label={source ? 'Read document' : 'View source'}
        title={source ? 'Read document' : 'View source'} onClick={() => setSource(!source)}>
        {source ? <FileText size={14} aria-hidden="true"/> : <Code2 size={14} aria-hidden="true"/>}
        <span>{source ? 'Read document' : 'View source'}</span>
      </button>}
      {editable && <button className="file-format-action" aria-label="Edit" title="Edit" onClick={() => setEditing(true)}>
        <Pencil size={14} aria-hidden="true"/><span>Edit</span>
      </button>}</>}
  </div>;
  return <div className="project-document" onKeyDown={event => {
    if (editing && (event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
      event.preventDefault();
      void save();
    }
  }}>
    {actionsTarget ? createPortal(actions, actionsTarget) : actions}
    {error && <p className="activity-error" role="alert">{error}</p>}
  {conflict && <div className="editor-conflict">
    <p role="alert">File changed on disk. Your draft is still open.</p>
    <button type="button" disabled={saving} onClick={() => void checkCurrent()}>Check again</button>
    {conflict.current != null && <>
      <button type="button" aria-expanded={showDisk} onClick={() => setShowDisk(value => !value)}>
        {showDisk ? 'Hide disk version' : 'Show disk version'}
      </button>
      {showDisk && <HighlightedCode title="Last checked disk version" language={ext} text={conflict.current}/>}
    </>}
  </div>}
  <article className={editing && !(rich && !source) ? "document-page source-editing" : "document-page"} onClick={event => {
    const anchor = event.target instanceof Element && event.target.closest('a');
    if (anchor && !event.defaultPrevented) { event.preventDefault(); if (/^https?:/i.test(anchor.getAttribute('href') ?? '')) void openMessageLink(anchor.href).catch(e => setError(String(e))); }
  }}>
    {editing ? rich && !source ? <RichTextEditor key="edit" aria-label="Edit document" defaultMarkdown={draft.slice(front.length)}
      readOnly={saving} onChange={value => change(front + value.markdown + (body.match(/\s*$/)?.[0] ?? ''))}/>
      : <textarea aria-label="Edit source" autoFocus spellCheck={false} autoCapitalize="off" autoCorrect="off"
          disabled={saving} value={draft.replaceAll('\r\n', '\n')}
          onChange={event => change(crlf ? event.target.value.replaceAll('\n', '\r\n') : event.target.value)}/> :
      source || (!document && !json) ? <HighlightedCode title={location.path} language={ext} text={original} discussion={discussion} range={range}/> :
      json ? <JsonViewer className="project-json-viewer" data={json.data} maxHeight="max(215px, calc(100dvh - 180px))"/> : <>
        {front && <details><summary>Document properties</summary><pre>{front}</pre></details>}
        {rich ? <RichTextEditor key={original} aria-label="Document" defaultMarkdown={body} readOnly/> :
          markdown ? <MarkdownReply text={body}/> : <div style={{whiteSpace:'pre-wrap'}}>{body}</div>}
      </>}
  </article></div>;
}
