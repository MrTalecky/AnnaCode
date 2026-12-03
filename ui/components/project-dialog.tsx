import type { ProjectActivity } from './project-catalog';
import { FolderOpen, FolderPlus } from 'lucide-react';
import { useRef, useState, type FormEvent } from 'react';
import { folderName } from '../sessions';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Input } from './arc/input/input';

export type ProjectRequest =
  | { kind: 'existing'; folder: string }
  | { kind: 'folder' }
  | { kind: 'new'; name: string; chooseLocation: boolean };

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
  const projectName = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState('');
  const matches = projects.filter(folder => [folder,activity[folder]?.name].some(text=>text?.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase())));

  async function pick(request: ProjectRequest) {
    if (busy) return;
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
    if (name.trim()) void pick({ kind: 'new', name: name.trim(), chooseLocation: false });
  }

  return <Dialog open onOpenChange={open => { if (!open && !busy) onClose(); }}>
    <DialogContent onOpenAutoFocus={event => {
      if (create && projectName.current) {
        event.preventDefault();
        projectName.current.focus();
      }
    }} title={create ? 'New project' : current ? 'Change project' : 'Add to a project'}
      description={create ? 'Projects get their own folder in AnnieCode. You can also choose another location.' : 'Give this conversation access to a project folder.'}>
      {create ? <form onSubmit={submit}>
        <Input ref={projectName} label="Project name" placeholder="My project" value={name} onChange={event => setName(event.currentTarget.value)} maxLength={100} disabled={busy} />
        {error && <p className="activity-error" role="alert">{error}</p>}
        <div className="dialog-actions">
          <Button type="button" variant="secondary" disabled={busy || !name.trim()}
            onClick={() => pick({ kind: 'new', name: name.trim(), chooseLocation: true })}>Create in…</Button>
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
