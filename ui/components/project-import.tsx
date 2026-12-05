import { useEffect, useState, type FormEvent } from 'react';
import { FileText } from 'lucide-react';
import { importProjectArtifact, importProjectSource, listArtifacts, type Artifact, type ProjectContext } from '../desktop';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Input } from './arc/input/input';

export type ProjectImportSource = 'artifact' | 'github' | 'drive';

export function ProjectImport({ source, project, onClose, onImported }: {
  source: ProjectImportSource;
  project: string;
  onClose: () => void;
  onImported: (context: ProjectContext) => void;
}) {
  const [url, setUrl] = useState('');
  const [name, setName] = useState('');
  const [query, setQuery] = useState('');
  const [artifacts, setArtifacts] = useState<Artifact[]>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  useEffect(() => {
    if (source !== 'artifact') return;
    let active = true;
    listArtifacts().then(result => {
      if (!active) return;
      setArtifacts(result.files);
      if (result.errors.length) setError(result.errors.join(' '));
    }).catch(error => { if (active) setError(String(error)); });
    return () => { active = false; };
  }, [source]);

  async function add(operation: () => Promise<ProjectContext>) {
    if (busy) return;
    setError('');
    setBusy(true);
    try {
      onImported(await operation());
    } catch (error) {
      setError(String(error));
      setBusy(false);
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    let filename = name.trim();
    if (!filename && source === 'github') {
      try { filename = decodeURIComponent(new URL(url).pathname.split('/').at(-1) || ''); }
      catch { setError('Enter a valid GitHub file link.'); return; }
    }
    void add(() => importProjectSource(project, url.trim(), filename));
  }

  const title = { artifact: 'Add an artifact', github: 'Import from GitHub', drive: 'Import from Google Drive' }[source];
  const description = {
    artifact: 'Select a saved artifact to copy its text into this project’s context.',
    github: 'Paste a link to a file in a public GitHub repository.',
    drive: 'Paste a downloadable public link to a Drive file or Google Doc. For Google Docs, use a .txt filename.',
  }[source];
  return <Dialog open onOpenChange={open => { if (!open && !busy) onClose(); }}>
    <DialogContent title={title} description={description}>
      {source === 'artifact' ? <>
        <Input label="Search artifacts" value={query} onChange={event => setQuery(event.target.value)} />
        {!artifacts && !error && <p role="status">Loading artifacts…</p>}
        {artifacts && <ul className="catalog project-artifact-picker">{artifacts.filter(item =>
          item.path.toLowerCase().includes(query.trim().toLowerCase())).map(item =>
          <li key={JSON.stringify([item.project, item.path])}><button className="catalog-row catalog-button" disabled={busy}
            onClick={() => void add(() => importProjectArtifact(project, item))}>
            <FileText size={16} aria-hidden="true" /><span className="catalog-copy"><strong>{item.path.split('/').at(-1)}</strong><small>{item.project}</small></span>
          </button></li>)}</ul>}
        {artifacts && !artifacts.some(item => item.path.toLowerCase().includes(query.trim().toLowerCase())) && <p>No matching artifacts.</p>}
      </> : <form className="project-create-form" onSubmit={submit}>
        <Input label="File link" type="url" required value={url} onChange={event => setUrl(event.target.value)} disabled={busy} />
        <Input label={source === 'github' ? 'Reference filename (optional)' : 'Reference filename'} required={source === 'drive'}
          value={name} onChange={event => setName(event.target.value)} disabled={busy} maxLength={150} />
        <Button type="submit" disabled={busy || !url.trim()}>Import file</Button>
      </form>}
      {busy && <p role="status">Importing reference…</p>}
      {error && <p role="alert" className="activity-error">{error}</p>}
    </DialogContent>
  </Dialog>;
}
