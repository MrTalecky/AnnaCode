import { artifactStarters } from './components/artifact-starters';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { SidebarFilterOptions } from './components/filter-options';
import { ProjectFileList } from './components/project-file-list';
import { Braces, CalendarClock, ChevronDown, Grid2X2, List, ListFilter, Package, Palette, Plug, RefreshCw } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { Alert } from './components/arc/alert/alert';
import { Button } from './components/arc/button/button';
import { EmptyState } from './components/arc/empty-state/empty-state';
import { listArtifacts, type Artifact, type OutputChoice } from './desktop';
import { ArtifactCard, artifactSource } from './components/artifact-panel';
import { PluginCatalog } from './components/plugin-catalog';
import type { ProjectAction } from './components/project-actions';
import { ProjectCatalog, type ProjectActivity } from './components/project-catalog';
import { recentOrder, type LiveChat, chatActivityAt, folderName, type Chat, type SelectedSkill, type View } from './sessions';

const titles = {
  recents: 'Recents', projects: 'Projects', artifacts: 'Artifacts', design: 'Design',
  plugins: 'Plugins', scheduled: 'Scheduled', customize: 'Customize',
};

export function SidebarPage({ live, chats, onNavigate, onSelect, view, projects, activity, projectError, chat, picking, artifactRevision, onOpenProject, onPickProject, onNewProject, onPinProject, onProjectAction, onRenameProject, onSettings, onExtensions, onUseSkill, onDeactivate, project, connector, onPreview, onStartArtifact }: {
  live: Record<string, LiveChat>;
  chats: Chat[];
  onNavigate: (view: View) => void;
  onSelect: (id: string, mode: Chat['mode']) => void;
  view: Exclude<View, 'session' | 'design'>;
  projects: string[];
  activity: ProjectActivity;
  projectError: string;
  chat: Chat;
  picking: boolean;
  artifactRevision: number;
  project?: string;
  connector?: string;
  onPreview: (file: Artifact) => void;

  onStartArtifact: (output: OutputChoice, draft?: string) => void;
  onOpenProject: (project: string) => void;
  onPickProject: () => void;
  onNewProject: () => void;
  onProjectAction: (folder:string,action:ProjectAction)=>void;
  onRenameProject: (folder: string, name: string) => void;
  onPinProject: (project: string) => void;
  onSettings: () => void;
  onExtensions: () => void;
  onUseSkill: (skill: SelectedSkill) => void;
  onDeactivate: (folder: string) => void;
}) {
  const [search, setSearch] = useState('');
  const library = view === 'recents' || view === 'projects' || view === 'artifacts';
  let content: ReactNode;
  switch (view) {
    case 'recents': {
      const { runningFirst, visibleProject } = recentOrder(live, activity);
      const recent = chats.filter(item => visibleProject(item) && !item.archived && item.mode === chat.mode &&
        item.title.toLocaleLowerCase().includes(search.trim().toLocaleLowerCase()))
        .sort((a,b) => runningFirst(a,b) || chatActivityAt(b) - chatActivityAt(a));
      content = <div className="library-recent">
        <input type="search" placeholder="Search" aria-label="Search recents" value={search} onChange={e => setSearch(e.target.value)}/>
        {recent.map(item => <button key={item.id} onClick={() => onSelect(item.id, item.mode)}>
          <span>{item.title}</span><small>{chatActivityAt(item) ? new Date(chatActivityAt(item)).toLocaleDateString() : ''}</small>
        </button>)}
        {!recent.length && <p>No recent conversations</p>}
      </div>;
      break;
    }
    case 'projects':
      content = <>
        {projectError && <p className="activity-error" role="alert">{projectError}</p>}
        <ProjectCatalog mode={chat.mode} onAction={onProjectAction} onRename={onRenameProject} projects={projects} activity={activity} busy={picking} onOpen={onOpenProject}
          onNew={onNewProject} onPick={onPickProject} onPin={onPinProject} />
      </>;
      break;
    case 'artifacts':
      content = <Artifacts key={project} revision={artifactRevision} project={project} projects={projects} onPreview={onPreview} onStart={onStartArtifact} busy={picking} />;
      break;
    case 'plugins':
      content = <PluginCatalog project={chat.folder ?? undefined} key={connector} connector={connector} disableSelection={picking} onUseSkill={onUseSkill} onDeactivate={onDeactivate} />;
      break;
    case 'scheduled':
      content = <EmptyState className="page-empty" icon={<CalendarClock size={23} />} title="No scheduled sessions"
        description="Automatic runs are coming to Code." />;
      break;
    case 'customize':
      content = <><PluginCatalog customize project={chat.folder ?? undefined} disableSelection={picking} onUseSkill={onUseSkill} onDeactivate={onDeactivate}/>
      <div className="catalog-row settings-row">
        <Braces size={19} aria-hidden="true" />
        <span className="catalog-copy"><strong>Model connection</strong><small>{chat.connection.model || 'Choose a model'}</small></span>
        <Button size="sm" variant="secondary" onClick={onSettings}>Model settings</Button>
      </div><div className="catalog-row settings-row">
        <Plug size={19} aria-hidden="true" />
        <span className="catalog-copy"><strong>Plugins and skills</strong><small>Manage local packages and MCP servers.</small></span>
        <Button size="sm" variant="secondary" onClick={onExtensions}>Open plugins</Button>
      </div></>;
      break;
  }
  return <main className="section">
    <div className="section-content tab-reveal" data-catalog={view}>
      {library && <>
        <h1>Your library</h1>
        <nav className="collection-tabs" aria-label="Library">
          {(['recents','projects','artifacts'] as const).map(tab =>
            <button key={tab} aria-current={tab === view ? 'page' : undefined} onClick={() => onNavigate(tab)}>{titles[tab]}</button>)}
        </nav>
      </>}
      {view === 'scheduled' && <h1>{titles[view]}</h1>}
      {content}
    </div>
  </main>;
}

const artifactKinds = [
  { title: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif', 'svg', 'avif', 'heic', 'tif', 'tiff', 'bmp', 'ico'] },
  { title: 'Audio', extensions: ['mp3', 'wav', 'm4a', 'aac', 'flac', 'ogg', 'opus', 'aiff', 'wma'] },
  { title: 'Video', extensions: ['mp4', 'mov', 'webm', 'mkv', 'avi', 'm4v', 'mpeg', 'mpg', 'wmv'] },
  { title: 'Presentations', extensions: ['ppt', 'pptx', 'odp', 'key'] },
  { title: 'Spreadsheets', extensions: ['csv', 'xlsx', 'xls', 'ods', 'numbers'] },
  { title: 'Prototypes', extensions: ['html', 'htm'] },
  { title: 'Documents', extensions: ['pdf', 'doc', 'docs', 'docx', 'odt', 'rtf', 'md', 'txt', 'pages', 'json'] },
  { title: 'Other files', extensions: [] },
];

function Artifacts({ revision, project, projects = [], design, onPreview, onStart, busy }: {
  revision: number;
  project?: string;
  projects?: string[];
  design?: boolean;
  busy?: boolean;
  onStart?: (output: OutputChoice, draft?: string) => void;
  onPreview: (file: Artifact) => void;
}) {
  const [picked, setPicked] = useState(project ?? '');
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('');
  const [sort, setSort] = useState('recent');
  const [grid, setGrid] = useState(true);

  const [origin, setOrigin] = useState('All');
  const [refresh, setRefresh] = useState(0);
  const scope = projects.includes(picked) ? picked : undefined;
  const [response, setResponse] = useState<{
    scope?: string;
    library?: Awaited<ReturnType<typeof listArtifacts>>;
    error?: string;
  }>();
  const result = response?.scope === scope ? response : undefined;
  const errors = result?.error ? [result.error] : result?.library?.errors ?? [];
  const term = query.trim().toLocaleLowerCase();
  const files = (result?.library?.files ?? []).filter(file => {
    const extension = folderName(file.path).split('.').at(-1)?.toLowerCase() ?? '';
    const category = artifactKinds.find(item => item.extensions.includes(extension))?.title ?? 'Other files';
    if (design && category !== 'Prototypes') return false;
    if (origin !== 'All' && file.project.startsWith('chat:') !== (origin === 'Chats')) return false;
    return (!kind || category === kind) &&
      (!term || `${file.path} ${artifactSource(file)}`.toLocaleLowerCase().includes(term));
  }).sort((a, b) => {
    const byName = folderName(a.path).localeCompare(folderName(b.path));
    if (sort === 'name') return byName;
    return (b.catalog?.modified_at ?? 0) - (a.catalog?.modified_at ?? 0) || byName;
  });

  useEffect(() => {
    let current = true;
    listArtifacts(scope).then(library => {
      if (current) setResponse({ scope, library });
    }).catch(error => {
      if (current) setResponse({ scope, error: String(error) });
    });
    return () => { current = false; };
  }, [revision, refresh, scope]);

  const refreshButton = <Button size="sm" variant="ghost" className="catalog-icon" aria-label="Refresh artifacts" title="Refresh artifacts"
    onClick={() => setRefresh(count => count + 1)}><RefreshCw size={16} aria-hidden="true" /></Button>;

  return <>
    {design ? <div className="section-actions">{refreshButton}</div> :
      <div className="artifact-library-toolbar" aria-label="Artifact library controls">
        <Menu.Root>
          <Menu.Trigger asChild><Button size="sm" variant="ghost" aria-label={'Source: ' + origin}>
            {origin === 'All' ? 'All sources' : origin} <ChevronDown size={14}/>
          </Button></Menu.Trigger>
          <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={5}>
            <SidebarFilterOptions inline label="Source" value={origin} onChange={value => { setOrigin(value); setPicked(''); }}
              options={[['All','All sources'],['Chats','Chats'],['Projects','Projects']]}/>
          </Menu.Content></Menu.Portal>
        </Menu.Root>

        <Menu.Root modal={false}>
          <Menu.Trigger asChild><Button size="sm" variant="ghost" className="catalog-icon" aria-label="Filter artifacts"
            data-filtered={scope || kind || sort !== 'recent' ? true : undefined}><ListFilter size={16} /></Button></Menu.Trigger>
          <Menu.Portal><Menu.Content className="chat-context sidebar-menu sidebar-filter-menu" align="end" sideOffset={6} collisionPadding={8}>
            <SidebarFilterOptions label="Sort by" value={sort} onChange={setSort} options={[['recent','Recently modified'],['name','Name']]} />
            <SidebarFilterOptions label="Project" value={scope ?? ''} onChange={value => { setPicked(value); setOrigin('All'); }}
              options={[['','All'],...projects.map(path => [path,folderName(path)] as const)]} />
            <SidebarFilterOptions label="Type" value={kind} onChange={setKind}
              options={[['','Any'],...artifactKinds.map(({title}) => [title,title] as const)]} />
            <Menu.Separator className="chat-context-divider" />
            <Menu.Item className="chat-context-item" onSelect={() => setRefresh(count => count + 1)}><RefreshCw size={14} />Refresh artifacts</Menu.Item>
          </Menu.Content></Menu.Portal>
        </Menu.Root>
        <Button size="sm" variant="ghost" className="catalog-icon" aria-label={grid ? 'Show as list' : 'Show as grid'} onClick={() => setGrid(value => !value)}>
          {grid ? <List size={16} /> : <Grid2X2 size={16} />}
        </Button>
        {onStart && <Menu.Root>
          <Menu.Trigger asChild><Button size="sm" aria-label="New artifact" disabled={busy}>New <ChevronDown size={14}/></Button></Menu.Trigger>
          <Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={5}>
            {artifactStarters.map(({output, title, draft, Icon}) =>
              <Menu.Item className="chat-context-item" key={output} onSelect={() => onStart(output,draft)}><Icon size={16}/>{title}</Menu.Item>)}
            <Menu.Item className="chat-context-item" onSelect={() => onStart('artifact')}>Other artifact</Menu.Item>
          </Menu.Content></Menu.Portal>
        </Menu.Root>}
        <input type="search" aria-label="Search artifacts" placeholder="Search" value={query}
          onChange={event => setQuery(event.currentTarget.value)} />
      </div>}
    {onStart && !grid && !term && !kind && <section className="artifact-start">
      <h2>Make something new</h2>
      <div className="artifact-start-options">
        {artifactStarters.map(({ output, title, draft, Icon }) =>
          <button key={output} type="button" className="library-tile" data-output={output} disabled={busy} onClick={() => onStart(output, draft)}>
            <span><Icon size={34} strokeWidth={1.7} aria-hidden="true" /></span>
            {title}
          </button>)}
      </div>
    </section>}
    {!!errors.length && <div className="artifact-library-alert">
      <Alert tone={result?.error ? 'danger' : 'warning'}
        title={result?.error ? 'Artifact library unavailable' : 'Some artifact locations are unavailable'} />
      <details>
        <summary>Show details</summary>
        <ul>{[...new Set(errors)].map(message => <li key={message}>{message}</li>)}</ul>
      </details>
    </div>}
    {result?.library ? (
      files.length ? !grid ? <ProjectFileList rows={files.map(file => ({
        id: JSON.stringify([file.project, file.path]), content: <ArtifactCard file={file} onPreview={onPreview} libraryRow showSource />
      }))} /> : <ul className={design ? "catalog" : "catalog artifact-library"} data-grid={grid || undefined}>
        {files.map(file => <li key={JSON.stringify([file.project, file.path])}>
          <ArtifactCard file={file} onPreview={onPreview} compact={grid} gallery={grid} showSource />
        </li>)}
      </ul> : <EmptyState className="page-empty" icon={<Package size={23} />}
        title={design ? 'No prototypes yet' : term || kind ? 'No matching artifacts' : 'No artifacts yet'}
        description={design ? 'HTML prototypes created in your projects appear here.' :
          term || kind ? 'Try another search or change the file type.' : 'Saved outputs from your chats and projects appear here.'} />
    ) : !result?.error && <p className="subtle" role="status">Loading artifacts…</p>}
  </>;
}
