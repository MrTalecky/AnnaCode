import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { AppWindow, BadgeCheck, Braces, ChevronRight, Code2, Copy, Download, Ellipsis, ExternalLink, Eye, File, FileArchive, FileText, FolderOpen, Image as ImageIcon, Maximize2, MessageSquare, RefreshCw, SlidersHorizontal, Table2, X } from 'lucide-react';
import { useEffect, useMemo, useRef, useState } from 'react';
import { copyText, exportArtifact, installArtifactApp, liveBrowserAvailable, openArtifact, openArtifactInEditor, previewArtifact, revealArtifact, type Artifact, type ArtifactPreview } from '../desktop';
import { folderName } from '../sessions';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';
import { MarkdownReply } from './markdown-reply';
import { EditableDocumentView } from './editable-document';
import { highlightDiffLine } from './highlighted-code';
import { InteractiveArtifact } from './interactive-artifact';
import { ArtifactPdfPreview } from './project-preview';

function artifactExtension(path: string) {
  return /\.([^.]+)$/.exec(folderName(path))?.[1].toLowerCase() ?? '';
}

function artifactLabel(file: Artifact) {
  const name = folderName(file.path);
  const extension = artifactExtension(name);
  if (name.endsWith('.webapp.html')) return { name: name.replace(/\.webapp\.html$/, ''), extension: '', detail: 'Interactive app', Icon: Braces };
  if (extension === 'docs') return { name: name.replace(/\.docs$/i, ''), extension: '', detail: 'Editable document', Icon: FileText };
  if (['png', 'jpg', 'jpeg', 'webp', 'gif'].includes(extension)) return { name, extension, detail: 'Image', Icon: ImageIcon };
  if (['htm', 'html'].includes(extension)) return { name, extension, detail: 'Web prototype', Icon: Braces };
  if (['zip', 'gz', 'tgz', 'tar', '7z', 'rar', 'xz'].includes(extension)) return { name, extension, detail: 'Archive', Icon: FileArchive };
  if (['md', 'doc', 'docx', 'pdf', 'txt'].includes(extension)) return { name, extension, detail: 'Document', Icon: FileText };
  if (['csv', 'xlsx', 'xls', 'ods'].includes(extension)) return { name, extension, detail: 'Spreadsheet', Icon: Table2 };
  return { name, extension, detail: 'File', Icon: File };
}

export function opensInArtifactPreview(file: Artifact) {
  return ['html', 'htm', 'md', 'txt', 'json', 'docx', 'pdf', 'csv', 'xlsx', 'pptx', 'docs'].includes(artifactExtension(file.path));
}

export function artifactSource(file: Artifact) {
  const { catalog } = file;
  if (file.project.startsWith('chat:')) return 'Chat output';
  const base = folderName(catalog?.base_project ?? file.project);
  return catalog?.origin === 'worktree' ? `${base} · Git worktree` : base;
}

type Thumbnail = { image: string } | { text: string } | { cells: string[][] };

function artifactThumbnail(preview: ArtifactPreview): Thumbnail | undefined {
  switch (preview.kind) {
    case 'media':
      return /^image\/(png|jpeg|webp)$/.test(preview.media_type)
        ? { image: 'data:' + preview.media_type + ';base64,' + preview.data } : undefined;
    case 'text':
      return { text: preview.content.trim().slice(0, 420) };
    case 'editable_document': {
      const first = preview.document.sections[0];
      return { text: first ? (first.heading + '\n' + first.body).trim().slice(0, 420) : '' };
    }
    case 'table':
      return { cells: preview.sheets[0]?.rows.slice(0, 4).map(row => row.slice(0, 4)) ?? [] };
    default:
      return undefined;
  }
}

function ArtifactThumbnail({ file, extension, Icon }: { file: Artifact; extension: string; Icon: typeof File }) {
  const box = useRef<HTMLSpanElement>(null);
  const [preview, setPreview] = useState<Thumbnail>();
  const { project, path } = file;
  const modified = file.catalog?.modified_at;

  useEffect(() => {
    const node = box.current;
    if (!node || !['png', 'jpg', 'jpeg', 'webp', 'docs', 'md', 'txt', 'json', 'csv', 'html', 'htm'].includes(extension)) return;
    let active = true;
    const observer = new IntersectionObserver(entries => {
      if (!entries.some(entry => entry.isIntersecting)) return;
      observer.disconnect();
      void previewArtifact({ project, path }).then(result => {
        if (active) setPreview(artifactThumbnail(result));
      }).catch(() => { if (active) setPreview(undefined); });
    });
    observer.observe(node);
    return () => { active = false; observer.disconnect(); };
  }, [extension, project, path, modified]);

  return <span ref={box} className="artifact-thumbnail" data-format={extension} aria-hidden="true">
    {preview && 'image' in preview ? <img src={preview.image} alt="" /> :
      preview && 'text' in preview && preview.text ? <span className="artifact-thumbnail-paper" data-code={['html', 'htm', 'json'].includes(extension) || undefined}>{preview.text}</span> :
      preview && 'cells' in preview && preview.cells.length ? <span className="artifact-thumbnail-paper artifact-thumbnail-table">
        {preview.cells.map((row, i) => <span key={i}>{row.map((cell, j) => <span key={j}>{cell.slice(0, 22)}</span>)}</span>)}
      </span> : <span className="artifact-thumbnail-glyph"><Icon size={28} /></span>}
  </span>;
}

export function ArtifactCard({ file, onPreview, compact = false, gallery = false, selected = false, libraryRow, showSource = !compact }: {
  file: Artifact; onPreview: (file: Artifact) => void; compact?: boolean; gallery?: boolean; selected?: boolean; libraryRow?: boolean; showSource?: boolean;
}) {
  const [error, setError] = useState('');
  const { name, extension, detail, Icon } = artifactLabel(file);
  return <div className="artifact-card" data-compact={compact || undefined} data-gallery={gallery || undefined} data-selected={selected || undefined}>
    <button className="catalog-row catalog-button" type="button" onClick={() => onPreview(file)}
      aria-label={`Preview ${name}`} aria-current={selected || undefined} title={file.path}>
      {gallery ? <ArtifactThumbnail key={file.catalog?.modified_at} file={file} extension={artifactExtension(file.path)} Icon={Icon} /> :
        <span className="catalog-emblem artifact-emblem" data-format={extension}><Icon size={20} aria-hidden="true" /></span>}
      <span className="catalog-copy"><strong>{name}</strong><small>{showSource ? [artifactSource(file), file.catalog?.modified_at == null ? '' : new Date(file.catalog.modified_at).toLocaleDateString()].filter(Boolean).join(' · ')
        : [detail, extension.toUpperCase()].filter(Boolean).join(' · ')}</small></span>
      {compact && !gallery && <ChevronRight className="artifact-card-arrow" size={16} aria-hidden="true" />}
    </button>
    {libraryRow ? <DropdownMenu.Root modal={false}>
      <DropdownMenu.Trigger asChild><Button size="sm" variant="ghost" className="catalog-icon" aria-label={'Actions for ' + name}><Ellipsis size={16}/></Button></DropdownMenu.Trigger>
      <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end" collisionPadding={8}>
        <DropdownMenu.Item className="chat-context-item" onSelect={() => {
          setError('');
          void revealArtifact(file).catch(error => setError(String(error)));
        }}><FolderOpen size={15}/>Show in Folder</DropdownMenu.Item>
      </DropdownMenu.Content></DropdownMenu.Portal>
    </DropdownMenu.Root> :
    <Button size="sm" variant="ghost" title="Show in Folder" aria-label={'Show in Folder: ' + name} onClick={() => {
      setError('');
      void revealArtifact(file).catch(error => setError(String(error)));
    }}><FolderOpen size={16} aria-hidden="true" />{!compact && <span>Show in Folder</span>}</Button>}
    {error && <p className="activity-error" role="alert">{error}</p>}
  </div>;
}

// The builder embeds the authored UTF-8 module before the standalone HTML.
function unpackSource(bundle: string) {
  const match = /^<!-- annacode-web-source:([A-Za-z0-9+/=]+) -->\r?\n/.exec(bundle);
  if (!match) return;
  try {
    const bytes = Uint8Array.from(atob(match[1]), char => char.charCodeAt(0));
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes) || undefined;
  } catch {
    return undefined;
  }
}

function ArtifactSource({ content, tsx }: { content: string; tsx: boolean }) {
  const markup = useMemo(() => highlightDiffLine(content, tsx ? 'app.tsx' : 'artifact.html'), [content, tsx]);
  return <div className="artifact-preview-body artifact-source" tabIndex={0} role="region" aria-label={tsx ? 'TSX source' : 'HTML source'}>
    <pre>{markup ? <code dangerouslySetInnerHTML={{ __html: markup }} /> : <code>{content}</code>}</pre>
  </div>;
}

export function ArtifactPanel({ file, updates, focusOnOpen, visible = true, onClose, onRefine, onHandoff }: {
  file: Artifact;
  updates?: number;
  focusOnOpen: boolean;
  visible?: boolean;
  onClose: () => void;
  onRefine: (file: Artifact) => void;
  onHandoff?: (file: Artifact, defaults: Record<string, string>) => void;
}) {
  const panel = useRef<HTMLElement>(null);
  useEffect(() => { if (visible && focusOnOpen) panel.current?.focus({ preventScroll: true }); }, [visible, focusOnOpen]);
  const [preview, setPreview] = useState<ArtifactPreview>();
  const [revision, setRevision] = useState(0);
  const [loadedRevision, setLoadedRevision] = useState(0);
  const [loadState, setLoadState] = useState<'loading' | 'ready' | 'error'>('loading');
  const [saveState, setSaveState] = useState<'idle' | 'saving' | 'saved' | 'error'>('idle');
  const [saveError, setSaveError] = useState('');
  const saving = useRef(false);
  const [loadError, setLoadError] = useState('');
  const [error, setError] = useState('');
  const [expanded, setExpanded] = useState(false);
  const [mode, setMode] = useState<'preview' | 'source'>('preview');
  const [copied, setCopied] = useState(false);
  const { name, extension, detail } = artifactLabel(file);
  const [delivery, setDelivery] = useState<{ file: string; editor: string; revision: string }>();
  const fileIdentity = JSON.stringify([file.project, file.path]);
  const officeEditors = extension === 'xlsx' ? [['numbers', 'Numbers'], ['excel', 'Excel']]
    : extension === 'pptx' ? [['keynote', 'Keynote'], ['powerpoint', 'PowerPoint']]
    : extension === 'docx' ? [['pages', 'Pages'], ['word', 'Word']] : [];

  const html = preview?.kind === 'interactive_app' || (preview?.kind === 'text' && (preview.format === 'html' || preview.format === 'htm'));
  const moduleSource = useMemo(() => preview?.kind === 'interactive_app' ? unpackSource(preview.content) : undefined, [preview]);
  const showingModule = mode === 'source' && !!moduleSource;
  const copyLabel = showingModule ? 'Copy TSX' : html ? 'Copy HTML' : 'Copy document';
  const editable = preview?.kind === 'editable_document' ? preview.document : undefined;
  const copyable = editable ? [`# ${editable.title}`, ...editable.sections.map(section => `## ${section.heading}\n\n${section.body}`)].join('\n\n')
    : preview?.kind === 'text' || preview?.kind === 'interactive_app' ? preview.content
    : preview?.kind === 'pdf' ? preview.text || undefined
    : preview?.kind === 'document' ? preview.paragraphs.map(paragraph => paragraph.text).join('\n\n') : undefined;

  useEffect(() => {
    if (!copied) return;
    const timeout = window.setTimeout(() => setCopied(false), 1800);
    return () => window.clearTimeout(timeout);
  }, [copied]);
  const { project, path } = file;
  useEffect(() => {
    let current = true;
    setLoadState('loading');
    setLoadError('');
    previewArtifact({ project, path }).then(result => {
      if (!current) return;
      if (result.kind === 'unavailable') throw new Error(result.message);
      setLoadState('ready');
      setLoadedRevision(revision);
      setPreview(previous => previous?.kind === 'editable_document' && result.kind === 'editable_document'
        && previous.document.revision > result.document.revision ? previous : result);
    })
      .catch(error => {
        if (!current) return;
        setLoadError(error instanceof Error ? error.message : String(error));
        setLoadState('error');
      });
    return () => { current = false; };
  }, [project, path, revision, updates]);

  useEffect(() => {
    if (!visible) return;
    const escape = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented || document.querySelector('[role="dialog"][data-state="open"], [role="menu"][data-state="open"]')) return;
      if (expanded) { event.preventDefault(); setExpanded(false); }
      else onClose();
    };
    window.addEventListener('keydown', escape);
    return () => window.removeEventListener('keydown', escape);
  }, [expanded, onClose, visible]);

  function action(operation: () => Promise<void>) {
    setError('');
    void operation().catch(error => setError(String(error)));
  }

  async function saveCopy() {
    if (saving.current) return;
    saving.current = true;
    setSaveError('');
    setSaveState('saving');
    try {
      setSaveState(await exportArtifact(file) ? 'saved' : 'idle');
    } catch (problem) {
      setSaveError(String(problem));
      setSaveState('error');
    } finally {
      saving.current = false;
    }
  }

  const reload = () => setRevision(value => value + 1);
  const [installOpen, setInstallOpen] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [installError, setInstallError] = useState('');
  const [installed, setInstalled] = useState<{ file: string; path: string; launch_error: string | null }>();
  const actionsTrigger = useRef<HTMLButtonElement>(null);
  const cancelInstall = useRef<HTMLButtonElement>(null);
  const installAvailable = preview?.kind === 'interactive_app' && liveBrowserAvailable();
  const installedApp = installed?.file === fileIdentity ? installed : undefined;
  async function installApp() {
    if (installing) return;
    setInstalling(true);
    setInstallError('');
    try {
      const result = await installArtifactApp(file);
      setInstalled({ ...result, file: fileIdentity });
      setInstallOpen(false);
    } catch (problem) {
      setInstallError(String(problem));
    } finally {
      setInstalling(false);
    }
  }

  const saveLabel = editable ? 'Download Markdown' : 'Save a copy';

  return <aside ref={panel} hidden={!visible} tabIndex={-1} aria-label="Artifact preview" className="changes-panel artifact-panel tab-reveal" data-expanded={expanded || undefined}>
    <header className="changes-heading artifact-heading" data-web={html || undefined}>
      <div className="artifact-heading-title"><h2 title={path}>{editable?.title ?? name}</h2><small>{detail}{extension && ` · ${extension.toUpperCase()}`}</small></div>
      {html && <AnimatedChoices label="HTML view" value={mode} onChange={setMode}
        choices={[{ value: 'preview', label: 'Preview', icon: <Eye size={16} /> },
          { value: 'source', label: 'Source', icon: <Code2 size={16} /> }]} />}
      {html && mode === 'preview' && <Button size="sm" variant="ghost" title="Reload preview" aria-label="Reload preview"
        onClick={reload}><RefreshCw size={15} /></Button>}
      {copyable !== undefined && <Button size="sm" variant="secondary" title={copyLabel}
        aria-label={copyLabel} onClick={() => action(async () => {
          await copyText(showingModule ? moduleSource : copyable);
          setCopied(true);
        })}>{copied ? <BadgeCheck size={16} /> : <Copy size={16} />}<span>{copied ? 'Copied' : 'Copy'}</span></Button>}
      {html && <Button size="sm" className="artifact-export" title="Save a copy as HTML" aria-label="Export HTML"
        disabled={saveState === 'saving'} onClick={() => void saveCopy()}><Download size={15} /><span>Export</span></Button>}
      {copied && <span className="artifact-announcement" role="status">Copied to clipboard</span>}
      {preview?.kind === 'interactive_app' && <Button size="sm" variant="ghost" title="Refine in chat"
        aria-label="Refine in chat" onClick={() => onRefine(file)}><MessageSquare size={16} /></Button>}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild><Button ref={actionsTrigger} size="sm" variant="ghost" title="Artifact actions" aria-label="Artifact actions"><Ellipsis size={18} /></Button></DropdownMenu.Trigger>
        <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="end" sideOffset={6}>
          {installAvailable && <DropdownMenu.Item className="chat-context-item" onSelect={() => {
            setInstallError('');
            setInstallOpen(true);
          }}><AppWindow size={15} />Install as app…</DropdownMenu.Item>}
          <DropdownMenu.Item className="chat-context-item" disabled={saveState === 'saving'} onSelect={() => void saveCopy()}><Download size={15} />{saveLabel}</DropdownMenu.Item>
          {!editable && preview?.kind !== 'interactive_app' && <DropdownMenu.Item className="chat-context-item" onSelect={() => action(() => openArtifact(file))}><ExternalLink size={15} />{html ? 'Open in system browser' : 'Open original'}</DropdownMenu.Item>}
          {officeEditors.map(([id, label]) => <DropdownMenu.Item key={id} disabled={!preview?.revision} className="chat-context-item" onSelect={() => action(async () => {
            if (!preview?.revision) return;
            setDelivery(undefined);
            const revision = await openArtifactInEditor(file, id, preview.revision);
            setDelivery({ file: fileIdentity, editor: label, revision });
            reload();
          })}><ExternalLink size={15} />Open in {label}</DropdownMenu.Item>)}
          <DropdownMenu.Item className="chat-context-item" onSelect={() => action(() => revealArtifact(file))}><FolderOpen size={15} />Show in Folder</DropdownMenu.Item>
          <DropdownMenu.Item className="chat-context-item" onSelect={reload}><RefreshCw size={15} />Refresh preview</DropdownMenu.Item>
        </DropdownMenu.Content></DropdownMenu.Portal>
      </DropdownMenu.Root>
      <Button size="sm" variant="ghost" title={expanded ? 'Exit full screen' : 'Full screen'} aria-label={expanded ? 'Exit full screen' : 'Full screen'} onClick={() => setExpanded(!expanded)}>
        {expanded ? <X key="exit" size={17} /> : <Maximize2 key="expand" size={16} />}
      </Button>
      {!expanded && <Button size="sm" variant="ghost" title="Close preview" aria-label="Close preview" onClick={onClose}><X size={17} /></Button>}
    </header>
    <Dialog open={installOpen} onOpenChange={open => { if (!installing) setInstallOpen(open); }}>
      <DialogContent title="Install as a Mac app?" description={`“${name}” gets its own window and icon in your Applications folder.`}
        onOpenAutoFocus={event => { event.preventDefault(); cancelInstall.current?.focus(); }}
        onCloseAutoFocus={event => { event.preventDefault(); actionsTrigger.current?.focus(); }}
        onEscapeKeyDown={event => { if (installing) event.preventDefault(); }}>
        <p className="subtle">The app runs offline. It has no access to your files, network, or AnnaCode tools. This installs a copy of the current version.</p>
        {installError && <p className="activity-error" role="alert">{installError}</p>}
        <div className="dialog-actions">
          <Button ref={cancelInstall} variant="secondary" disabled={installing} onClick={() => setInstallOpen(false)}>Cancel</Button>
          <Button disabled={installing} onClick={() => void installApp()}>{installing ? 'Installing…' : 'Install and open'}</Button>
        </div>
      </DialogContent>
    </Dialog>
    {installedApp && <div className="artifact-feedback" role="status">
      <BadgeCheck size={16} aria-hidden="true" />
      <div><strong>App installed</strong><small>{installedApp.path}</small>
        {installedApp.launch_error && <small>{installedApp.launch_error}</small>}</div>
    </div>}
    {delivery?.file === fileIdentity && <p className="artifact-feedback" role="status">
      Opened in {delivery.editor} · <code title={delivery.revision}>SHA-256 {delivery.revision.slice(0, 12)}</code>
      <Button size="sm" variant="ghost" disabled={loadState === 'loading'} onClick={reload}>Check original</Button>
      {loadState === 'ready' && preview?.revision && (preview.revision !== delivery.revision
        ? <span>Original changed · SHA-256 {preview.revision.slice(0,12)}</span>
        : <span>Original unchanged at last check</span>)}
      {loadState === 'error' && <span>Original could not be verified</span>}
    </p>}
    {error && <p className="activity-error" role="alert">{error}</p>}
    {saveState === 'saving' && <p className="artifact-feedback" role="status">Saving a copy…</p>}
    {saveState === 'saved' && <p className="artifact-feedback" role="status"><BadgeCheck size={16} aria-hidden="true" />Copy saved</p>}
    {saveState === 'error' && <div className="artifact-feedback" data-tone="error">
      <div role="alert"><strong>Couldn’t save a copy</strong><small>{saveError}</small></div>
      <Button size="sm" variant="secondary" onClick={() => void saveCopy()}>Try saving again</Button>
    </div>}
    {loadState === 'loading' && <p className="artifact-feedback" role="status"><RefreshCw size={15} aria-hidden="true" />
      {preview ? 'Updating preview…' : 'Loading preview…'}
    </p>}
    {loadState === 'error' && <div className="artifact-feedback" data-tone="error">
      <div role="alert"><strong>{preview ? 'Couldn’t update preview' : 'Couldn’t load preview'}</strong>
        <small>{preview && 'Showing the last loaded version. '}{loadError}</small></div>
      <Button size="sm" variant="secondary" onClick={reload}>Retry preview</Button>
    </div>}
    {!preview ? null
      : preview.kind === 'unavailable' ? <p className="subtle preview-message">{preview.message}</p>
      : preview.kind === 'table' ? <TablePreview key={loadedRevision} {...preview} />
      : preview.kind === 'pdf' ? <ArtifactPdfPreview data={preview.data} />
      : preview.kind === 'media' ? <MediaPreview mediaType={preview.media_type} data={preview.data} name={name} />
      : preview.kind === 'editable_document' ? <EditableDocumentView file={file} document={preview.document} readOnly={preview.read_only}
          onSave={document => setPreview({ ...preview, document })} />
      : preview.kind === 'document' ? <div className="artifact-preview-body document-preview">
        <article className="document-page" aria-label={name}>
          {preview.paragraphs.map((paragraph, index) => {
            const Heading = `h${Math.max(1, Math.min(6, paragraph.heading))}` as 'h1' | 'h2' | 'h3' | 'h4' | 'h5' | 'h6';
            return paragraph.heading ? <Heading key={index}>{paragraph.text}</Heading> : <p key={index}>{paragraph.text}</p>;
          })}
        </article>
      </div>
      : html ? <>
        <div className="artifact-canvas" hidden={mode === 'source'}>
          {preview.kind === 'interactive_app'
            ? <InteractiveArtifact key={loadedRevision} html={preview.content} visible={visible} expanded={expanded} source={mode === 'source'} />
            : <DesignPreview key={loadedRevision} file={file} html={preview.content} onRefine={onRefine} onHandoff={onHandoff} />}
        </div>
        {mode === 'source' && <ArtifactSource content={moduleSource ?? preview.content} tsx={!!moduleSource} />}
      </> : preview.format === 'md' || preview.format === 'txt' ? <div className="artifact-preview-body document-preview">
        <article className="document-page" aria-label={name}>
          {preview.format === 'md' ? <MarkdownReply text={preview.content} /> : <p>{preview.content}</p>}
        </article>
      </div> : <div className="artifact-preview-body"><pre>{preview.content}</pre></div>}

  </aside>;
}

function TablePreview({ sheets, truncated }: Extract<ArtifactPreview, { kind: 'table' }>) {
  const [index, setIndex] = useState(0);
  const rows = sheets[index]?.rows ?? [];
  const columns = Math.max(0, ...rows.map(row => row.length));
  return <>
    <div className="preview-controls">
      {sheets.length > 1 && <label>Sheet <select value={index} onChange={event => setIndex(Number(event.currentTarget.value))}>
        {sheets.map((sheet, index) => <option value={index} key={sheet.name}>{sheet.name}</option>)}
      </select></label>}
      {truncated && <small className="subtle">Showing the first part of the workbook</small>}
    </div>
    <div className="artifact-preview-body" tabIndex={0} role="region" aria-label="Spreadsheet">
      {columns ? <table className="artifact-table">
        <thead><tr><th aria-label="Row" />{Array.from({ length: columns }, (_, column) => <th key={column} scope="col">
          {column < 26 ? String.fromCharCode(65 + column) : 'A' + String.fromCharCode(65 + column - 26)}
        </th>)}</tr></thead>
        <tbody>{rows.map((row, i) => <tr key={i}><th scope="row">{i + 1}</th>
          {Array.from({ length: columns }, (_, column) => <td key={column}>{row[column]}</td>)}
        </tr>)}</tbody>
      </table> : <p className="subtle">This sheet is empty.</p>}
    </div>
  </>;
}

function MediaPreview({ mediaType, data, name }: { mediaType: string; data: string; name: string }) {
  const src = 'data:' + mediaType + ';base64,' + data;
  return <div className="artifact-preview-body preview-media">
    {mediaType.startsWith('image/') ? <img src={src} alt={name} />
      : mediaType.startsWith('audio/') ? <audio controls src={src} aria-label={name} />
      : <video controls src={src} aria-label={name} />}
  </div>;
}

type Tweak = { name: string; label: string; values: string[]; initial: string };
const cssToken = /^(?:#[\da-fA-F]{3,8}|[a-zA-Z][\w-]{0,30}|-?\d{1,5}(?:\.\d{1,3})?(?:px|rem|em|%|vw|vh)?)$/;

export function designSource(html: string, snapshot = false) {
  const inert = document.createElement('template');
  inert.innerHTML = html;
  const meta = inert.content.querySelector('meta[name="agent-harness-tweaks"]');
  let tweaks: Tweak[] = [];
  if (meta) {
    try {
      const entries: unknown = JSON.parse(meta.getAttribute('content') ?? '');
      if (Array.isArray(entries)) tweaks = entries.slice(0, 10).flatMap(entry => {
        if (!entry || typeof entry.name !== 'string' || !/^--[a-z][a-z0-9-]{0,39}$/.test(entry.name)
          || typeof entry.label !== 'string' || !Array.isArray(entry.values)) return [];
        const values = entry.values.slice(0, 10).filter((value: unknown) => typeof value === 'string' && cssToken.test(value));
        return values.length ? [{ name: entry.name, label: entry.label.slice(0, 60), values,
          initial: values.includes(entry.default) ? entry.default : values[0] }] : [];
      });
    } catch { /* The design remains viewable when tweak metadata is invalid. */ }
  }

  const generatedImages = new Set<HTMLImageElement>();
  if (snapshot || inert.content.querySelector('meta[name="agent-harness-inline-visual"]')) {
    const shapes = new Set(['path','ellipse','svg', 'title', 'g', 'rect', 'text', 'circle', 'polyline', 'polygon', 'line']);
    const geometry = new Set(['d','color','transform','xmlns', 'width', 'height', 'viewBox', 'fill', 'stroke', 'stroke-width', 'stroke-dasharray', 'stroke-linecap', 'stroke-linejoin',
      'points', 'r', 'rx', 'cx', 'cy', 'x', 'y', 'x1', 'x2', 'y1', 'y2', 'opacity', 'font-size', 'font-family', 'font-weight', 'text-anchor']);
    for (const graphic of inert.content.querySelectorAll('svg')) {
      for (const element of [graphic, ...graphic.querySelectorAll('*')]) {
        if (!shapes.has(element.localName)) { element.remove(); continue; }
        for (const attribute of [...element.attributes]) {
          if (!geometry.has(attribute.name) || /url\s*\(/i.test(attribute.value)) element.removeAttribute(attribute.name);
        }
      }
      const img = document.createElement('img');
      img.alt = graphic.querySelector('title')?.textContent ?? '';
      if(snapshot){
        img.style.width = graphic.getAttribute('width') || '1em';
        img.style.height = graphic.getAttribute('height') || '1em';
      } else img.style.cssText = 'display:block;width:100%;height:auto';
      img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(new XMLSerializer().serializeToString(graphic));
      generatedImages.add(img);
      graphic.replaceWith(img);
    }
  }

  inert.content.querySelectorAll('script, iframe, object, embed, link, base, meta, svg, math, template').forEach(element => element.remove());
  inert.content.querySelectorAll('style').forEach(element => {
    const stylesheet = new CSSStyleSheet();
    try {
      // Constructed stylesheets discard @import without fetching it.
      stylesheet.replaceSync(element.textContent ?? '');
      element.textContent = Array.from(stylesheet.cssRules, rule => rule.cssText)
        .join('\n').replace(/<\/style/gi, '\\3c /style');
    } catch { element.remove(); }
  });
  inert.content.querySelectorAll('*').forEach(element => {
    for (const { name, value } of [...element.attributes]) {
      if (['target', 'ping', 'action', 'formaction', 'srcset', 'poster', 'background', 'download', 'srcdoc'].includes(name)
        || name.startsWith('on')
        || (name === 'src' && !generatedImages.has(element as HTMLImageElement) && !/^data:image\/(?:jpeg|png|gif|webp);base64,/i.test(value))
        || (name === 'href' && !value.startsWith('#'))) element.removeAttribute(name);
    }
  });
  return { body: inert.innerHTML, tweaks };
}

function DesignPreview({ file, html, onRefine, onHandoff }: {
  file: Artifact;
  html: string;
  onRefine: (file: Artifact) => void;
  onHandoff?: (file: Artifact, defaults: Record<string, string>) => void;
}) {
  const [width, setWidth] = useState('100%');
  const [tweaksOpen, setTweaksOpen] = useState(false);
  const [saved, setSaved] = useState(false);
  const key = 'agent-harness/design/' + JSON.stringify([file.project, file.path]);
  const [{ body, tweaks }] = useState(() => designSource(html));
  const baseline = Object.fromEntries(tweaks.map(tweak => [tweak.name, tweak.initial]));
  const [values, setValues] = useState<Record<string, string>>(() => {
    try {
      const defaults = JSON.parse(localStorage.getItem(key) ?? '{}');
      return Object.fromEntries(tweaks.map(tweak => [tweak.name, tweak.values.includes(defaults?.[tweak.name]) ? defaults[tweak.name] : tweak.initial]));
    } catch { return baseline; }
  });
  const css = Object.entries(values).map(([name, value]) => name + ':' + value).join(';');
  const srcDoc = '<!doctype html><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">'
    + '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; img-src data:; style-src \'unsafe-inline\'; form-action \'none\'">'
    + body + '<style>:root{' + css + '}</style>';

  return <>
    <div className="preview-controls">
      <label>Viewport <select value={width} onChange={event => setWidth(event.currentTarget.value)}>
        <option value="100%">Fit</option><option value="768px">Tablet</option><option value="390px">Mobile</option>
      </select></label>
      {!!tweaks.length && <Button size="sm" variant="ghost" aria-expanded={tweaksOpen} onClick={() => setTweaksOpen(!tweaksOpen)}><SlidersHorizontal size={15} />Tweaks</Button>}
      <Button size="sm" variant="ghost" onClick={() => onRefine(file)}><MessageSquare size={15} />Refine in chat</Button>
      {onHandoff && <Button size="sm" variant="secondary" onClick={() => onHandoff(file, values)}><Code2 size={15} />Implement in Code</Button>}
    </div>
    {tweaksOpen && <div className="design-tweaks">
      {tweaks.map(tweak => <label key={tweak.name}>{tweak.label}<select value={values[tweak.name]} onChange={event => {
        setSaved(false); setValues({ ...values, [tweak.name]: event.currentTarget.value });
      }}>{tweak.values.map(value => <option key={value}>{value}</option>)}</select></label>)}
      <div className="project-hub-actions"><Button size="sm" variant="ghost" onClick={() => { setSaved(false); setValues(baseline); }}>Reset</Button>
        <Button size="sm" variant="secondary" onClick={() => {
          try { localStorage.setItem(key, JSON.stringify(values)); setSaved(true); }
          catch { setSaved(false); }
        }}>{saved ? 'Defaults saved' : 'Save as defaults'}</Button></div>
    </div>}
    <div className="design-stage">
      <iframe title="Design canvas" sandbox="" srcDoc={srcDoc} style={{ width }} />
    </div>
  </>;
}
