import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, Code2, CornerDownLeft, FolderOpen, MessageSquare, Package, Palette, Plug, Plus, type LucideIcon } from 'lucide-react';
import { useEffect, useId, useMemo, useRef, useState, type KeyboardEvent } from 'react';
import { listArtifacts, type Artifact } from '../desktop';
import { chatActivityAt, type LiveChat, folderName, type Chat, type View } from '../sessions';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import type { ProjectActivity } from './project-catalog';
import { historyAuthor, pickHistory, type HistoryAnchor } from '../chat-history';

const filters = ['All', 'Artifacts', 'Chats', 'Messages', 'Projects', 'Sessions'] as const;
type Filter = typeof filters[number];
type Result = {
  id: string;
  title: string;
  description?: string;
  kind: Exclude<Filter, 'All'> | 'Action';
  icon: LucideIcon;
  open: () => void;
  keywords?: string;
  running?: boolean;
  time?: number;
};

export function WorkspaceSearch({ open, live, chats, projects, activity, onClose, onChat, onMessage, onProject, onArtifact, onPage, onNew, returnFocus }: {
  open: boolean;
  live: Record<string, LiveChat>;
  chats: Chat[];
  projects: string[];
  activity: ProjectActivity;
  onClose: () => void;
  onChat: (chat: Chat) => void;
  onMessage: (anchor: HistoryAnchor) => boolean;
  onProject: (folder: string) => void;
  onArtifact: (file: Artifact) => void;
  onPage: (view: Exclude<View, 'session' | 'customize' | 'scheduled'>) => void;
  onNew: () => void;
  returnFocus: (navigate: boolean) => void;
}) {
  const [filter, setFilter] = useState<Filter>('All');
  const [query, setQuery] = useState('');
  const [cursor, setCursor] = useState<string>();
  const [library, setLibrary] = useState<{ files: Artifact[]; errors: string[] }>();
  const [artifactError, setArtifactError] = useState('');
  const navigating = useRef(false);
  const input = useRef<HTMLInputElement>(null);
  const listId = useId();
  const term = query.trim().toLocaleLowerCase();
  const includeArtifacts = filter === 'Artifacts' || (filter === 'All' && !!term);
  const historyMatches = useMemo(() => open && term && (filter === 'All' || filter === 'Messages')
    ? pickHistory(chats, { kind: 'search', query: term }).messages : [], [chats, filter, open, term]);

  useEffect(() => {
    if (!open || !includeArtifacts || library || artifactError) return;
    let current = true;
    listArtifacts().then(value => { if (current) setLibrary(value); })
      .catch(error => { if (current) setArtifactError(String(error)); });
    return () => { current = false; };
  }, [open, includeArtifacts, library, artifactError]);

  const results: Result[] = open ? [
    ...historyMatches.map((message): Result => ({
      id: 'message:' + message.message_id,
      title: message.chat_title,
      description: [historyAuthor(message.author), message.date && message.date + (message.date_kind === 'turn' ? ' (turn)' : ''), message.text].filter(Boolean).join(' · '),
      kind: 'Messages',
      icon: MessageSquare,
      open: () => { onMessage({ chatId: message.chat_id, messageId: message.message_id }); },
    })),
    ...chats.map((chat): Result => ({
      id: `chat:${chat.id}`, title: chat.title,
      description: [chat.archived && 'Archived', chat.folder ? activity[chat.folder]?.name || folderName(chat.folder) : chat.group].filter(Boolean).join(' · '),
      keywords: chat.folder ?? undefined, kind: chat.mode === 'code' ? 'Sessions' : 'Chats',
      icon: chat.mode === 'code' ? Code2 : MessageSquare, open: () => onChat(chat), running: live[chat.id]?.running, time: chatActivityAt(chat),
    })),
    ...projects.map((folder): Result => ({
      id: `project:${folder}`, title: activity[folder]?.name || folderName(folder), description: folder, kind: 'Projects',
      icon: FolderOpen, open: () => onProject(folder), time: activity[folder]?.openedAt,
    })),
    ...(includeArtifacts ? library?.files ?? [] : []).map((file): Result => ({
      id: `artifact:${JSON.stringify([file.project, file.path])}`, title: folderName(file.path),
      description: file.project.startsWith('chat:')
        ? chats.find(chat => chat.id === file.project.slice(5))?.title ?? 'Chat output'
        : `${folderName(file.project)} / ${file.path}`,
      kind: 'Artifacts', icon: Package, open: () => onArtifact(file),
    })),
  ] : [];
  const actions: Result[] = [
    { id: 'new', title: 'New conversation', kind: 'Action', icon: Plus, open: onNew },
    { id: 'projects', title: 'Open Projects', kind: 'Action', icon: FolderOpen, open: () => onPage('projects') },
    { id: 'artifacts', title: 'Open Artifacts', kind: 'Action', icon: Package, open: () => onPage('artifacts') },
    { id: 'design', title: 'Open Design', kind: 'Action', icon: Palette, open: () => onPage('design') },
    { id: 'plugins', title: 'Open Plugins', kind: 'Action', icon: Plug, open: () => onPage('plugins') },
  ];
  const matches = (result: Result) => `${result.title} ${result.description ?? ''} ${result.keywords ?? ''}`.toLocaleLowerCase().includes(term);
  const found = results.filter(result => (filter === 'All' || result.kind === filter) && (result.kind === 'Messages' || matches(result))).sort((first, second) => {
    if (!term && !!first.running !== !!second.running) return first.running ? -1 : 1;
    const titleMatch = (result: Result) => result.title.toLocaleLowerCase().includes(term);
    return Number(titleMatch(second)) - Number(titleMatch(first)) || (second.time ?? 0) - (first.time ?? 0);
  });
  const visible = term || filter !== 'All' ? found : found.slice(0, 7);
  const shortcuts = open && filter === 'All' ? actions.filter(matches) : [];
  const options = [...visible, ...shortcuts];
  const currentIndex = options.findIndex(item => item.id === cursor);
  const selectedIndex = currentIndex < 0 ? 0 : currentIndex;
  const optionId = (index: number) => `${listId}-${index}`;
  const activeOption = options.length ? optionId(selectedIndex) : undefined;

  useEffect(() => {
    if (open && activeOption) document.getElementById(activeOption)?.scrollIntoView({ block: 'nearest' });
  }, [open, activeOption, filter]);

  function chooseFilter(next: Filter) {
    setFilter(next);
    setCursor(undefined);
    input.current?.focus();
  }

  function activate(result: Result) {
    navigating.current = true;
    onClose();
    result.open();
  }

  function handleKeys(event: KeyboardEvent<HTMLInputElement>) {
    if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
    if ((event.altKey || (!query && !event.metaKey && !event.ctrlKey && !event.shiftKey)) && (event.key === 'ArrowLeft' || event.key === 'ArrowRight')) {
      event.preventDefault();
      const shift = event.key === 'ArrowRight' ? 1 : -1;
      chooseFilter(filters[(filters.indexOf(filter) + shift + filters.length) % filters.length]);
    } else if (options.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
      event.preventDefault();
      const shift = event.key === 'ArrowDown' ? 1 : -1;
      setCursor(options[(selectedIndex + shift + options.length) % options.length].id);
    } else if (event.key === 'Enter' && options[selectedIndex]) {
      event.preventDefault();
      activate(options[selectedIndex]);
    }
  }

  function row(result: Result, index: number) {
    const Icon = result.icon;
    return <div key={result.id} id={optionId(index)} role="option" aria-selected={index === selectedIndex}
      className="search-option" onMouseMove={() => { if (selectedIndex !== index) setCursor(result.id); }} onMouseDown={event => event.preventDefault()} onClick={() => activate(result)}>
      <Icon size={15} strokeWidth={1.7} aria-hidden="true" />
      <span className="search-option-copy"><strong>{result.title}</strong>{result.description && <small title={result.description}>· {result.description}</small>}</span>
      {index === selectedIndex && <span className="search-return" aria-hidden="true"><CornerDownLeft size={13} /></span>}
    </div>;
  }

  return <Dialog open={open} onOpenChange={next => { if (!next) onClose(); }}>
    <DialogContent title="Search workspace" hideTitle aria-describedby={undefined} className="workspace-search-dialog"
      onOpenAutoFocus={event => { event.preventDefault(); input.current?.focus(); }}
      onCloseAutoFocus={event => { event.preventDefault(); returnFocus(navigating.current); }}>
      <div className="palette-input">
        <input ref={input} role="combobox" type="text" spellCheck={false} autoComplete="off" placeholder="Search" aria-label="Search your workspace"
          aria-autocomplete="list" aria-expanded="true" aria-controls={listId} aria-activedescendant={activeOption} value={query}
          onChange={event => { setQuery(event.currentTarget.value); setCursor(undefined); }} onKeyDown={handleKeys} />
      </div>
      <div className="animated-choices palette-filters" role="group" aria-label="Search type">
        {filters.map(item => <button key={item} type="button" aria-pressed={filter === item}
          onClick={() => chooseFilter(item)}>{item}</button>)}
      </div>
      <div className="palette-results">
        <div id={listId} key={filter} className="tab-reveal" role="listbox" aria-label="Workspace results">
          {!!visible.length && <div role="group" aria-label={term ? 'Results' : 'Recent'}>
            <div className="palette-label" aria-hidden="true">{term ? 'Results' : filter === 'All' ? 'Recents' : filter}</div>
            {visible.map(row)}
          </div>}
          {!!shortcuts.length && <div role="group" aria-label="Actions">
            <div className="palette-label" aria-hidden="true">Actions</div>
            {shortcuts.map((result, index) => row(result, visible.length + index))}
          </div>}
        </div>
        {includeArtifacts && !library && !artifactError && <p className="palette-message" role="status">Searching artifacts…</p>}
        {includeArtifacts && (artifactError || library?.errors.length) ? <p className="palette-message" role="status">Some artifacts could not be loaded.</p> : null}
        {!options.length && (!includeArtifacts || library || artifactError) && <p className="palette-message" role="status">{term ? 'No matching results' : `No ${filter.toLocaleLowerCase()} yet`}</p>}
      </div>
      <div className="palette-hints" aria-hidden="true">
        <span>Close <kbd>Esc</kbd></span>
        <span>Change type {query && <kbd>Alt</kbd>}<kbd><ArrowLeft size={11}/></kbd><kbd><ArrowRight size={11}/></kbd></span>
        <span>Navigate <kbd><ArrowUp size={11}/></kbd><kbd><ArrowDown size={11}/></kbd></span>
        <span>Open <kbd>↵</kbd></span>
      </div>
    </DialogContent>
  </Dialog>;
}
