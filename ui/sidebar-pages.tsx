import { ProjectFileList } from './components/project-file-list';
import { Braces, CalendarClock, FileText, Grid2X2, List, ListFilter, Package, Palette, Plug, RefreshCw, Search } from 'lucide-react';
import { useEffect, useState, type ReactNode } from 'react';
import { Alert } from './components/arc/alert/alert';
import { Button } from './components/arc/button/button';
import { EmptyState } from './components/arc/empty-state/empty-state';
import { listArtifacts, type Artifact, type OutputChoice } from './desktop';
import { ArtifactCard, artifactSource } from './components/artifact-panel';
import { PluginCatalog } from './components/plugin-catalog';
import type { ProjectAction } from './components/project-actions';
import { ProjectCatalog, type ProjectActivity } from './components/project-catalog';
import { folderName, type Chat, type SelectedSkill, type View } from './sessions';

const titles = {
  projects: 'Projects', artifacts: 'Artifacts', design: 'Design',
  plugins: 'Plugins', scheduled: 'Scheduled', customize: 'Customize',
};

export function SidebarPage({ view, projects, activity, projectError, chat, picking, artifactRevision, onOpenProject, onPickProject, onNewProject, onPinProject, onProjectAction, onRenameProject, onSettings, onExtensions, onUseSkill, onDeactivate, project, connector, onPreview, onStartDesign, onStartArtifact }: {
  view: Exclude<View, 'session'>;
  projects: string[];
  activity: ProjectActivity;
  projectError: string;
  chat: Chat;
  picking: boolean;
  artifactRevision: number;
  project?: string;
  connector?: string;
  onPreview: (file: Artifact) => void;
  onStartDesign: (project: string) => void;
  onStartArtifact: (output: OutputChoice) => void;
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
  let content: ReactNode;
  switch (view) {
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
    case 'design':
      content = <><DesignStart projects={projects} busy={picking} onStart={onStartDesign} onNew={onNewProject} />
        <Artifacts revision={artifactRevision} design onPreview={onPreview} /></>;
      break;
    case 'plugins':
      content = <PluginCatalog project={chat.folder ?? undefined} key={connector} connector={connector} disableSelection={picking} onUseSkill={onUseSkill} onDeactivate={onDeactivate} />;
      break;
    case 'scheduled':
      content = <EmptyState className="page-empty" icon={<CalendarClock size={23} />} title="No scheduled sessions"
        description="Automatic runs are coming to Code." />;
      break;
    case 'customize':
      content = <><div className="catalog-row settings-row">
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
    <div className="section-content tab-reveal" data-catalog={['projects', 'artifacts', 'plugins'].includes(view) ? view : undefined}>
      {view !== 'projects' && <h1>{titles[view]}</h1>}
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

function DesignStart({ projects, busy, onStart, onNew }: {
  projects: string[]; busy: boolean; onStart: (project: string) => void; onNew: () => void;
}) {
  const [picked, setPicked] = useState('');
  const selected = projects.includes(picked) ? picked : projects[0];
  return <form className="design-start" onSubmit={event => {
    event.preventDefault();
    if (selected && !busy) onStart(selected);
  }}>
    <div><h2>Start a prototype</h2><p className="subtle">Describe a page or interface and iterate on the result beside the chat.</p></div>
    {selected ? <div className="project-hub-actions">
      <select aria-label="Design project" value={selected} onChange={event => setPicked(event.currentTarget.value)}>
        {projects.map(project => <option key={project} value={project}>{folderName(project)}</option>)}
      </select>
      <Button size="sm" type="submit" disabled={busy}><Palette size={16} />New design</Button>
    </div> : <Button size="sm" type="button" disabled={busy} onClick={onNew}>New project</Button>}
  </form>;
}

const artifactStarters = [
  { output: 'docs', title: 'Document', detail: 'Start a draft', Icon: FileText },
  { output: 'artifact', title: 'Artifact', detail: 'Build a file or visualization', Icon: Package },
  { output: 'design', title: 'Prototype', detail: 'Design an interactive page', Icon: Palette },
] as const;

function Artifacts({ revision, project, projects = [], design, onPreview, onStart, busy }: {
  revision: number;
  project?: string;
  projects?: string[];
  design?: boolean;
  busy?: boolean;
  onStart?: (output: OutputChoice) => void;
  onPreview: (file: Artifact) => void;
}) {
  const [picked, setPicked] = useState(project ?? '');
  const [query, setQuery] = useState('');
  const [kind, setKind] = useState('');
  const [sort, setSort] = useState('recent');
  const [grid, setGrid] = useState(!design);
  const [filtersOpen, setFiltersOpen] = useState(false);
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
        <label className="project-search">
          <Search size={16} aria-hidden="true" />
          <input type="search" aria-label="Search artifacts" placeholder="Search artifacts" value={query} onChange={event => setQuery(event.currentTarget.value)} />
        </label>
        <Button size="sm" variant="ghost" className="catalog-icon" aria-label="Filter artifacts" title="Filter artifacts"
          aria-expanded={filtersOpen} data-filtered={scope || kind || sort !== 'recent' ? true : undefined}
          onClick={() => setFiltersOpen(open => !open)}><ListFilter size={16} aria-hidden="true" /></Button>
        <Button size="sm" variant="ghost" className="catalog-icon" aria-label={grid ? 'Show as list' : 'Show as grid'} title={grid ? 'Show as list' : 'Show as grid'} onClick={() => setGrid(value => !value)}>
          {grid ? <List size={16} /> : <Grid2X2 size={16} />}
        </Button>
        {refreshButton}
        {filtersOpen && <div className="artifact-library-filters">
          <select aria-label="Artifact project" value={scope ?? ''} onChange={event => setPicked(event.currentTarget.value)}>
            <option value="">All projects and chats</option>
            {projects.map(path => <option key={path} value={path} title={path}>{folderName(path)}</option>)}
          </select>
          <select aria-label="Artifact type" value={kind} onChange={event => setKind(event.currentTarget.value)}>
            <option value="">All types</option>
            {artifactKinds.map(({ title }) => <option key={title}>{title}</option>)}
          </select>
          <select aria-label="Sort artifacts" value={sort} onChange={event => setSort(event.currentTarget.value)}>
            <option value="recent">Recently modified</option>
            <option value="name">Name</option>
          </select>
        </div>}
      </div>}
    {onStart && !term && !kind && <section className="artifact-start">
      <h2>Create from chat</h2>
      <div className="artifact-start-options">
        {artifactStarters.map(({ output, title, detail, Icon }) =>
          <button key={output} type="button" className="artifact-starter catalog-button" data-output={output} disabled={busy} onClick={() => onStart(output)}>
            <span className="catalog-emblem"><Icon size={18} aria-hidden="true" /></span>
            <span className="catalog-copy"><strong>{title}</strong><small>{detail}</small></span>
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
        id: JSON.stringify([file.project, file.path]), content: <ArtifactCard file={file} onPreview={onPreview} showSource />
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
