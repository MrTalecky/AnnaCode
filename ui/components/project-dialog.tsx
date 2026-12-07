import type { ProjectActivity } from './project-catalog';
import { FolderOpen, FolderPlus } from 'lucide-react';
import { useRef, useState, type FormEvent } from 'react';
import { folderName } from '../sessions';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Textarea } from './arc/textarea/textarea';
import { Input } from './arc/input/input';

export type ProjectRequest =
  | { kind: 'existing'; folder: string; addIfMissing?: boolean }
  | { kind: 'folder' }
  | { kind: 'new'; name: string; chooseLocation: boolean; brief?: string; openContext?: boolean; files?: File[] };

export function ProjectDialog({ projects, activity, current, create, onClose, onCreate, onProject }: {
  projects: string[];
  activity: ProjectActivity;
  current: string | null;
  create: boolean;
  onClose: () => void;
  onCreate: () => void;
  onProject: (request: ProjectRequest) => Promise<boolean>;
}) {
  const [query, setQuery] = useState('');
  const [name, setName] = useState('');
  const [brief, setBrief] = useState('');
  const fileInput = useRef<HTMLInputElement>(null);
  const [files, setFiles] = useState<File[]>([]);
  const projectName = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const matches = projects.filter(folder => [folder,activity[folder]?.name].some(text=>text?.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())));

  async function pick(request: ProjectRequest) {
    if (busy) return;
    if (request.kind === 'new' && (files.length > 12 || files.some(file => file.size > 4 * 1024 * 1024))) {
      setError('Choose up to twelve reference files, up to 4 MiB each.');
      return;
    }
    setBusy(true);
    setError('');
    try {
      if (await onProject(request)) onClose();
    } catch (error) {
      setError(String(error));
    } finally {
      setBusy(false);
    }
  }

  function submit(event: FormEvent) {
    event.preventDefault();
    if (name.trim()) void pick({ kind: 'new', name: name.trim(), chooseLocation: false, brief: brief.trim(), files });
  }

  return <Dialog open onOpenChange={open => { if (!open && !busy) onClose(); }}>
    <DialogContent onOpenAutoFocus={event => {
      if (create && projectName.current) {
        event.preventDefault();
        projectName.current.focus();
      }
    }} title={create ? 'New project' : current ? 'Change project' : 'Add to a project'}
      className={create ? 'project-new-dialog' : undefined}
      description={create ? undefined : 'Give this conversation access to a project folder.'}>
      {create ? <form className="project-create-form" onSubmit={submit}>
        <Input ref={projectName} label="Name" placeholder="My project" value={name} onChange={event => setName(event.currentTarget.value)} maxLength={100} disabled={busy} />
        <div className="project-create-context">
          <Button type="button" variant="secondary" disabled={busy}
            onClick={() => void pick({ kind: 'new', name: name.trim(), chooseLocation: true, brief: brief.trim(), files })}>
            <FolderOpen size={16} aria-hidden="true" />Choose folder…
          </Button>
          <span className="subtle">Use an existing folder as this project.</span>
        </div>
        <Textarea rows={3} label="What do you want to work on? (optional)" placeholder="Describe the goal or add project instructions"
          value={brief} onChange={event => setBrief(event.currentTarget.value)} maxLength={1000} disabled={busy} />
        <div className="project-create-context-header">
          <span>Context <small className="subtle">(optional)</small></span>
          <Button size="sm" type="button" variant="ghost" aria-label="Add reference files" disabled={busy} onClick={() => fileInput.current?.click()}><FolderPlus size={16} /></Button>
        </div>
        <div className="project-context-drop" onDragOver={event => {
          if (!busy && event.dataTransfer.types.includes('Files')) { event.preventDefault(); event.stopPropagation(); event.dataTransfer.dropEffect = 'copy'; }
        }} onDrop={event => {
          event.preventDefault();
          event.stopPropagation();
          if (!busy && event.dataTransfer.files.length <= 12) setFiles(Array.from(event.dataTransfer.files));
        }}>
          <label className="project-create-upload">Drop files or browse<input ref={fileInput} aria-label="Reference files (optional)" type="file" multiple disabled={busy} accept=".txt,.md,.csv,.pdf,.docx,.json"
            onChange={event => setFiles(Array.from(event.currentTarget.files ?? []))} /></label>
          {files.length > 0 && <p className="subtle">{files.map(file => file.name).join(', ')}</p>}
        </div>
        {error && <p className="activity-error" role="alert">{error}</p>}
        <div className="dialog-actions">
          <Button type="button" variant="ghost" disabled={busy} onClick={onClose}>Cancel</Button>
          <Button type="submit" disabled={busy || !name.trim()}><FolderPlus size={15} aria-hidden="true" />Create project</Button>
        </div>
      </form> : <>
        {projects.length > 0 && <Input label="Find a project" type="search" value={query} onChange={event => setQuery(event.currentTarget.value)} disabled={busy} />}
        {matches.length > 0 ? <ul className="catalog project-options">
          {matches.map(folder => <li key={folder}><button type="button" className="catalog-row catalog-button" disabled={busy}
            onClick={() => pick({ kind: 'existing', folder })}>
            <FolderOpen size={17} aria-hidden="true" />
            <span className="catalog-copy"><strong>{activity[folder]?.name || folderName(folder)}</strong><small>{folder}</small></span>
            {folder === current && <span className="subtle">Current</span>}
          </button></li>)}
        </ul> : <p className="subtle">{projects.length > 0 ? 'No matching projects.' : 'Open an existing folder or create a new project.'}</p>}
        {error && <p className="activity-error" role="alert">{error}</p>}
        <div className="dialog-actions">
          <Button variant="ghost" disabled={busy} onClick={onCreate}>New project…</Button>
          <Button variant="secondary" disabled={busy} onClick={() => pick({ kind: 'folder' })}>Open folder…</Button>
        </div>
      </>}
    </DialogContent>
  </Dialog>;
}
