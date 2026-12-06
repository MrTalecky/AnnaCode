import { InlineName } from './inline-name';
import { ProjectActions, type ProjectAction } from './project-actions';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { ArrowDownUp, Check, FolderOpen, FolderPlus, Pin, Search, MessagesSquare, Files, GitBranch } from 'lucide-react';
import { useState } from 'react';
import { revealProject } from '../desktop';
import { folderName, type ModelSelection } from '../sessions';
import { Button } from './arc/button/button';
import { EmptyState } from './arc/empty-state/empty-state';
import { Input } from './arc/input/input';

export type ProjectActivity = Record<string, { rootChatId?: string; threadModel?: ModelSelection; openedAt?: number; pinned?: boolean; name?: string; archived?: boolean; removed?: boolean }>;
const dateLabel = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short' });
const sortChoices = { recent: 'Recently opened', name: 'Name (A–Z)' } as const;
type Sort = keyof typeof sortChoices;

export function ProjectCatalog({ mode, projects, activity, busy, onOpen, onNew, onPick, onPin, onAction, onRename }: {
  mode: 'chat' | 'code';
  projects: string[];
  activity: ProjectActivity;
  busy: boolean;
  onOpen: (project: string) => void;
  onNew: () => void;
  onPick: () => void;
  onAction: (folder: string, action: ProjectAction) => void;
  onRename: (folder: string, name: string) => void;
  onPin: (project: string) => void;
}) {
  const [renameFolder, setRenameFolder] = useState<string>();
  const [archived,setArchived] = useState(false);
  const [sort, setSort] = useState<Sort>('recent');
  const [searchOpen, setSearchOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [error, setError] = useState('');
  const term = query.trim().toLocaleLowerCase();
  const matches = projects.filter(path => !!activity[path]?.archived === archived && [path,activity[path]?.name].some(v=>v?.toLocaleLowerCase().includes(term))).sort((first, second) => {
    const pinned = Number(!!activity[second]?.pinned) - Number(!!activity[first]?.pinned);
    const recent = sort === 'recent' ? (activity[second]?.openedAt ?? 0) - (activity[first]?.openedAt ?? 0) : 0;
    return pinned || recent || (activity[first]?.name || folderName(first)).localeCompare(activity[second]?.name || folderName(second), undefined, { numeric: true });
  });

  return <>
    <div className="catalog-heading">
      <h1>Projects</h1>
      <div className="catalog-controls">
        <Button type="button" size="sm" variant="ghost" className="catalog-icon" aria-label="Search projects" title="Search projects"
          aria-expanded={searchOpen} onClick={() => { setSearchOpen(!searchOpen); setQuery(''); }}><Search size={16} aria-hidden="true" /></Button>
        {(archived || projects.some(folder=>activity[folder]?.archived)) && <Button size="sm" variant={archived?'secondary':'ghost'} aria-pressed={archived} onClick={()=>setArchived(!archived)}>{archived?'Show active':'Show archived'}</Button>}
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild><Button type="button" size="sm" variant="ghost" className="catalog-icon"
            aria-label="Sort projects" title={`Sort projects · ${sortChoices[sort]}`}><ArrowDownUp size={16} aria-hidden="true" /></Button></DropdownMenu.Trigger>
          <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={5} align="end">
            <DropdownMenu.RadioGroup value={sort} onValueChange={value => setSort(value as Sort)}>
              {(Object.keys(sortChoices) as Sort[]).map(value => <DropdownMenu.RadioItem key={value} value={value} className="chat-context-item catalog-choice">
                {sortChoices[value]}<DropdownMenu.ItemIndicator><Check size={14} aria-hidden="true" /></DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>)}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content></DropdownMenu.Portal>
        </DropdownMenu.Root>
        <Button type="button" size="sm" variant="secondary" onClick={onPick} disabled={busy}>Open folder…</Button>
        <Button type="button" size="sm" onClick={onNew} disabled={busy}><FolderPlus size={15} aria-hidden="true" />New project</Button>
      </div>
    </div>
    {error && <p className="activity-error" role="alert">{error}</p>}
    {searchOpen && <div className="catalog-search project-search">
      <Search size={16} aria-hidden="true" />
      <Input type="search" autoFocus label="Filter projects by name or path" placeholder="Filter by project name or path…" value={query}
        onChange={event => setQuery(event.currentTarget.value)} />
    </div>}
    {matches.length ? <ul className="catalog project-list">
      {matches.map(folder => {
        const name = activity[folder]?.name || folderName(folder);
        const { openedAt, pinned } = activity[folder] ?? {};
        return <li key={folder} className="project-tile" data-pinned={pinned || undefined}>
          {renameFolder === folder ? <div className="project-link"><InlineName value={name} label="Rename project" onFinish={value => {
            if (value) onRename(folder, value);
            setRenameFolder(undefined);
          }} /></div> : <button type="button" className="project-link" title={folder} onClick={() => onOpen(folder)}>
            <span className="catalog-emblem"><FolderOpen size={18} aria-hidden="true" /></span>
            <span className="catalog-copy"><strong>{name}</strong><small>{openedAt ? dateLabel.format(openedAt) : folder}</small></span>
            {pinned && <Pin size={14} className="project-pin" role="img" aria-label="Pinned" />}
          </button>}
          <ProjectActions name={name} archived={archived} pinned={pinned} select={action => action === 'pin' ? onPin(folder) : action === 'rename' ? setRenameFolder(folder) : onAction(folder,action)}>
              <DropdownMenu.Item className="chat-context-item" onSelect={() => {
                setError('');
                void revealProject(folder).catch(error => setError(String(error)));
              }}><FolderOpen size={15} aria-hidden="true" />Show in Folder</DropdownMenu.Item>

          </ProjectActions>
        </li>;
      })}
    </ul> : !projects.length && !term && !archived && mode === 'code' ? <section className="code-project-intro">
      <div>
        <span className="catalog-emblem"><FolderOpen size={22} aria-hidden="true" /></span>
        <h2>One conversation for your project</h2>
        <p>Keep the big picture in the project chat and give separate tasks their own threads.</p>
        <ul>
          <li><MessagesSquare size={17} aria-hidden="true" />Open a thread beside the project conversation.</li>
          <li><Files size={17} aria-hidden="true" />Share instructions and reference files across threads.</li>
          <li><GitBranch size={17} aria-hidden="true" />Work with a local folder when a task needs code.</li>
        </ul>
        <Button type="button" onClick={onNew} disabled={busy}><FolderPlus size={16} aria-hidden="true" />Create your first project</Button>
      </div>
      <aside className="project-intro-example" aria-label="Example project workflow">
        <p>“Prepare a release checklist and review the docs.”</p>
        <small>Example threads</small>
        <span><MessagesSquare size={16} /> Draft the release checklist</span>
        <span><MessagesSquare size={16} /> Review the documentation</span>
      </aside>
    </section> : <EmptyState className="page-empty" icon={<FolderOpen size={23} />} title={projects.length ? 'No matching projects' : 'Start a project'}
      action={!projects.length && !term ? <Button type="button" variant="secondary" disabled={busy} onClick={onNew}>Create your first project</Button> : undefined}
      description={projects.length ? 'Try another project name or path.' : 'Give related chats a shared place for instructions and reference materials.'} />}
  </>;
}
