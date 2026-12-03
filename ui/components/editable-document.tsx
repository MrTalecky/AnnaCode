import { Pencil } from 'lucide-react';
import { useState } from 'react';
import { saveDocument, type Artifact, type EditableDocument } from '../desktop';
import { Button } from './arc/button/button';
import { MarkdownReply } from './markdown-reply';

export function EditableDocumentView({ file, document, readOnly, onSave }: {
  file: Artifact;
  document: EditableDocument;
  readOnly: boolean;
  onSave: (document: EditableDocument) => void;
}) {
  const [draft, setDraft] = useState<EditableDocument>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [saved, setSaved] = useState(false);
  const filled = document.sections.filter(section => section.body.trim()).length;
  const stale = draft !== undefined && draft.revision !== document.revision;

  async function save() {
    if (!draft || saving || readOnly) return;
    setSaving(true);
    setError('');
    try {
      onSave(await saveDocument(file, draft));
      setDraft(undefined);
      setSaved(true);
    } catch (issue) {
      setError(String(issue));
    } finally {
      setSaving(false);
    }
  }

  return <>
    <div className="preview-controls">
      <small role="status">{saved ? 'Changes saved · ' : ''}{filled} of {document.sections.length} sections filled</small>
      {!readOnly && !draft && <Button size="sm" variant="ghost" onClick={() => {
        setDraft(document); setError(''); setSaved(false);
      }}><Pencil size={15} />Edit document</Button>}
    </div>
    <div className="artifact-preview-body document-preview">
      {draft && !readOnly ? <form className="document-page document-editor" onSubmit={event => {
        event.preventDefault();
        void save();
      }}>
        <fieldset disabled={saving}>
          <label>Document title<input required maxLength={160} value={draft.title} onChange={event => {
            const title = event.currentTarget.value;
            setDraft({ ...draft, title });
          }} /></label>
          {draft.sections.map((section, index) => <div key={index} className="document-editor-section">
            <label>Section {index + 1} heading<input required maxLength={160} value={section.heading} onChange={event => {
              const heading = event.currentTarget.value;
              setDraft({ ...draft, sections: draft.sections.map((item, at) => at === index ? { ...item, heading } : item) });
            }} /></label>
            <label>Section {index + 1} text (Markdown)<textarea rows={5} value={section.body} onChange={event => {
              const body = event.currentTarget.value;
              setDraft({ ...draft, sections: draft.sections.map((item, at) => at === index ? { ...item, body } : item) });
            }} /></label>
          </div>)}
          {(stale || error) && <p className="activity-error" role="alert">
            {error || 'A newer revision is available. Copy your edits before cancelling and reopening the document.'}
          </p>}
          <div className="document-editor-actions">
            <Button type="button" size="sm" variant="ghost" onClick={() => { setDraft(undefined); setError(''); }}>Cancel</Button>
            <Button type="submit" size="sm" variant="secondary" disabled={saving || stale}>{saving ? 'Saving…' : 'Save changes'}</Button>
          </div>
        </fieldset>
      </form> : <article className="document-page" aria-label={document.title}>
        <h1>{document.title}</h1>
        {document.sections.map((section, index) => <section key={index}>
          <h2>{section.heading}</h2>
          {section.body.trim() && <MarkdownReply text={section.body} />}
        </section>)}
      </article>}
    </div>
  </>;
}
