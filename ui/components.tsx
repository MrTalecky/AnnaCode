import { besideRail, CreateMenu, railActionKey } from './components/sidebar-flyout';
import { SquarePen, GalleryVerticalEnd } from 'lucide-react';
import type { OutputChoice } from './desktop';
import { replyPrompt } from './message-replies';
import { useContext, useLayoutEffect } from 'react';
import { TraceRussian, type ChatCopy } from './chat-language';
import { SidebarFilterOptions } from './components/filter-options';
import { CodeAuditCard } from './components/code-audit-card';
import { InlineName } from './components/inline-name';
import type { ProjectActivity } from './components/project-catalog';
import { ProjectActions, type ProjectAction } from './components/project-actions';
import { AttachmentTile } from './components/attachment-tile';
import * as ContextMenu from '@radix-ui/react-context-menu';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { useEffect, useId, useMemo, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { Archive, ArchiveRestore, CalendarClock, Check, ChevronDown, ChevronRight, Download, FolderClosed, FolderOpen, FolderPlus, Folders, GitFork, Key, Keyboard, ListChecks, MessageCircle, Workflow, ListFilter, MoreHorizontal, PanelsTopLeft, Palette, Paperclip, Pencil, Pin, PinOff, Plug, Plug2, Plus, Search, Settings, Settings2, Shield, SquareTerminal, Trash2 } from 'lucide-react';
import { Badge } from './components/arc/badge/badge';
import { Button } from './components/arc/button/button';
import { Alert } from './components/arc/alert/alert';
import { Dialog, DialogContent } from './components/arc/dialog/dialog';
import { Input } from './components/arc/input/input';
import { MarkdownReply } from './components/markdown-reply';
import type { SourceRange } from './components/highlighted-code';
import { ChatContextChip } from './components/chat-context-chip';
import type { QuizProgress, SkillProposal } from './chat-cards';
import { ChatCardView } from './components/chat-card';
import { SideQuestionAction, CopyAction, ReplyActions } from './components/reply-actions';
import type { Artifact } from './desktop';
import { ThoughtLine, ThoughtTrace } from './components/thought-line';
import { isEmptyReplyError, toolLabel, toolStatus } from './activity-trace';
import { UserMenu, type ThemePreference } from './components/arc/user-menu/user-menu';
import { recentOrder, chatActivityAt, folderName, sessionWait, type Chat, type Entry, type LiveChat, type View } from './sessions';
import type { AgentDecision, Permission } from './desktop';
import { historyAuthor, type HistoryAnchor, type HistorySource } from './chat-history';
import { localWorkspacePortrait } from './workspace-portrait';

function LibraryIcon() {
  return <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeLinejoin="round" aria-hidden="true">
    <rect x="1.75" y="4" width="6" height="16" rx="1.2"/>
    <rect x="7.75" y="4" width="6" height="16" rx="1.2"/>
    <rect x="15" y="4" width="5.5" height="16" rx="1.2" transform="rotate(-11 17.75 12)"/>
  </svg>;
}

const codeDestinations = [
  { view: 'customize', label: 'Customize', icon: Settings2 },
  { view: 'scheduled', label: 'Scheduled', icon: CalendarClock },
] as const;

export type ChatDialogAction = 'rename' | 'delete';
export type ChatAction = ChatDialogAction | 'pin' | 'choose-project' | 'create-project' | 'new-group' | 'archive' | 'restore' | 'open-in-split' | 'branch'
  | { kind: 'project'; folder: string } | { kind: 'group'; name?: string };
export type ChatMenuData = { projects: string[]; groups: string[]; activity?: ProjectActivity; renameChat: (id: string, title: string) => void; renameProject: (folder: string, name: string) => void };

type MenuProps = { chat: Chat; busy: boolean; data: ChatMenuData; onAction: (action: ChatAction) => void };

function ChatMenuItems({ context, chat, busy, data, onAction, rail }: MenuProps & { context?: boolean; rail?: boolean }) {
  const Menu = context ? ContextMenu : DropdownMenu;
  if (chat.archived) return <Menu.Item className="chat-context-item" disabled={busy} onSelect={() => onAction('restore')}>
    <ArchiveRestore size={15} aria-hidden="true" />Restore session
  </Menu.Item>;
  return <>
    <Menu.Item className="chat-context-item" onSelect={() => onAction('pin')}>
      {chat.pinned ? <PinOff size={15} aria-hidden="true" /> : <Pin size={15} aria-hidden="true" />}{chat.pinned ? 'Unpin' : 'Pin'}{rail && <kbd aria-hidden>P</kbd>}
    </Menu.Item>
    <Menu.Item className="chat-context-item" onSelect={() => onAction('rename')}><Pencil size={15} aria-hidden="true" />Rename{rail && <kbd aria-hidden>R</kbd>}</Menu.Item>
    {chat.mode === 'code' && <Menu.Item className="chat-context-item" onSelect={() => onAction('open-in-split')}>
      <PanelsTopLeft size={15} aria-hidden="true" />Open in Split-screen
    </Menu.Item>}
    {chat.mode === 'code' && chat.folder && chat.entries.length > 0 && <Menu.Item
      className="chat-context-item" disabled={busy} onSelect={() => onAction('branch')}><GitFork size={15} aria-hidden="true" />Branch session</Menu.Item>}
    {rail && <Menu.Separator className="chat-context-divider" />}
    <Menu.Sub>
      <Menu.SubTrigger className="chat-context-item chat-sub-trigger" disabled={busy}><FolderOpen size={15} aria-hidden="true" />
        <span>{chat.folder ? 'Change project…' : 'Add to project…'}</span><ChevronRight size={14} aria-hidden="true" />
      </Menu.SubTrigger>
      <Menu.Portal><Menu.SubContent className={rail ? "chat-context chat-submenu sidebar-menu rail-flyout" : "chat-context chat-submenu sidebar-menu"} collisionPadding={8} sideOffset={4}>
        <Menu.Item className="chat-context-item" onSelect={() => onAction('choose-project')}><Search size={15} aria-hidden="true" />Find or open a project…</Menu.Item>
        <Menu.Item className="chat-context-item" onSelect={() => onAction('create-project')}><FolderPlus size={15} aria-hidden="true" />New project…</Menu.Item>
        {!!data.projects.length && <Menu.Separator className="chat-context-divider" />}
        {data.projects.map(folder => <Menu.Item className="chat-context-item" key={folder} disabled={folder === chat.folder}
          textValue={data.activity?.[folder]?.name || folderName(folder)} onSelect={() => onAction({ kind: 'project', folder })}>
          <span className="chat-menu-name" title={folder}>{data.activity?.[folder]?.name || folderName(folder)}</span>
        </Menu.Item>)}
      </Menu.SubContent></Menu.Portal>
    </Menu.Sub>
    <Menu.Sub>
      <Menu.SubTrigger className="chat-context-item chat-sub-trigger"><Folders size={15} aria-hidden="true" /><span>Move to group</span><ChevronRight size={14} aria-hidden="true" /></Menu.SubTrigger>
      <Menu.Portal><Menu.SubContent className={rail ? "chat-context chat-submenu sidebar-menu rail-flyout" : "chat-context chat-submenu sidebar-menu"} collisionPadding={8} sideOffset={4}>
        <Menu.Item className="chat-context-item" onSelect={() => onAction('new-group')}><Plus size={15} aria-hidden="true" />New group…</Menu.Item>
        {chat.group && <Menu.Item className="chat-context-item" onSelect={() => onAction({ kind: 'group' })}>Remove from group</Menu.Item>}
        {!!data.groups.length && <Menu.Separator className="chat-context-divider" />}
        {data.groups.map(name => <Menu.Item className="chat-context-item" key={name} disabled={name === chat.group}
          onSelect={() => onAction({ kind: 'group', name })}><span className="chat-menu-name">{name}</span></Menu.Item>)}
      </Menu.SubContent></Menu.Portal>
    </Menu.Sub>
    <Menu.Separator className="chat-context-divider" />
    {chat.mode === 'code' && <Menu.Item className="chat-context-item" disabled={busy} onSelect={() => onAction('archive')}>
      <Archive size={15} aria-hidden="true" />Archive session
    </Menu.Item>}
    <Menu.Item className="chat-context-item" data-danger disabled={busy} onSelect={() => onAction('delete')}><Trash2 size={15} aria-hidden="true" />Delete{rail && <kbd aria-hidden>⌫</kbd>}</Menu.Item>
  </>;
}

function ConversationRow({ chat, selected, status, question, data, onSelect, onAction }: {
  chat: Chat; selected: boolean; status?: LiveChat; question?: AgentDecision | null; data: ChatMenuData;
  onSelect: () => void; onAction: (action: ChatAction) => void;
}) {
  const [renaming, setRenaming] = useState(false);
  const selectAction = (action: ChatAction) => action === 'rename' ? setRenaming(true) : onAction(action);
  const label = `Actions for ${chat.title}`;
  const wait = chat.archived ? undefined : sessionWait(question, status);
  const previousTitle = useRef(chat.title);
  const titleElement = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const changed = previousTitle.current !== chat.title;
    previousTitle.current = chat.title;
    if (changed && chat.mode === 'code' && !chat.design && !chat.renamed)
      titleElement.current?.classList.add('code-title-reveal');
  }, [chat.title, chat.mode, chat.design, chat.renamed]);
  const ChatIcon = useMemo(() => {
    if (chat.mode === 'code') return SquareTerminal;
    if (chat.design) return Palette;
    if (chat.folder) return FolderClosed;
    if (chat.entries.some(e => e.kind === 'trace' && e.steps.some(s => s.kind === 'subagent'))) return Workflow;
    if (chat.plan || chat.entries.some(e => e.kind === 'task-start' || e.kind === 'tool'
      || (e.kind === 'trace' && e.steps.some(s => s.kind === 'tool')))) return ListChecks;
    return MessageCircle;
  }, [chat.mode, chat.design, chat.folder, chat.plan, chat.entries]);
  const dot = wait ? 'waiting' : status?.running ? 'working' : chat.unreadResult ? 'unread' : 'idle';
  const activity = wait ? (wait.kind === 'approval' ? 'Awaiting approval' : 'Waiting for your answer')
    : status?.running ? 'Working' : chat.unreadResult ? 'New result' : undefined;
  return <div className="chat-row" data-current={selected || undefined}>
    {renaming ? <InlineName value={chat.title} label="Rename conversation" onFinish={title => {
      if (title) data.renameChat(chat.id, title);
      setRenaming(false);
    }} /> : <ContextMenu.Root>
      <ContextMenu.Trigger asChild>
        <button data-code-drag={chat.mode === 'code' && !chat.archived ? chat.id : undefined}
          draggable={chat.mode === 'code' && !chat.archived && !selected}
          className="chat-item" type="button" aria-current={selected ? 'page' : undefined} title={chat.title} onClick={onSelect}>
          <span className="chat-pictogram">
            {ChatIcon && <ChatIcon size={16} aria-hidden="true"/>}
            <span className="session-dot" data-state={dot} title={activity} role={activity ? 'img' : undefined}
              aria-label={activity} aria-hidden={activity ? undefined : true} />
          </span>
          <span className="chat-item-text"><strong ref={titleElement} key={chat.title}>{chat.title}</strong></span>
          {chat.pinned && chat.mode === 'code' && !chat.archived ? <Pin size={12} role="img" aria-label="Pinned" className="pin-mark" /> : null}
        </button>
      </ContextMenu.Trigger>
      <ContextMenu.Portal>
        <ContextMenu.Content className="chat-context sidebar-menu rail-flyout rail-actions"
          onKeyDownCapture={railActionKey} aria-label={label} collisionPadding={8}>
          <ChatMenuItems context rail chat={chat} busy={!!status?.running} data={data} onAction={selectAction} />
        </ContextMenu.Content>
      </ContextMenu.Portal>
    </ContextMenu.Root>}
    <ChatActionsMenu rail chat={chat} busy={!!status?.running} data={data} onAction={selectAction} className="chat-more" label={label}>
      <MoreHorizontal size={15} aria-hidden="true" />
    </ChatActionsMenu>
  </div>;
}

export function ChatActionsMenu({ chat, busy, data, onAction, className, label, children, rail }: MenuProps & {
  rail?: boolean;
  className: string; label: string; children: ReactNode;
}) {
  const editing = useRef(false);
  return <DropdownMenu.Root>
    <DropdownMenu.Trigger className={className} type="button" aria-label={label} title={label}>{children}</DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content className={rail ? "chat-context sidebar-menu rail-flyout rail-actions" : "chat-context sidebar-menu"}
        aria-label={label} {...(rail ? { ...besideRail, sideOffset: 20 } : { sideOffset: 5, align: 'end', collisionPadding: 8 } as const)}
        onKeyDownCapture={rail ? railActionKey : undefined} onCloseAutoFocus={event => { if (editing.current) event.preventDefault(); editing.current = false; }}>
        <ChatMenuItems rail={rail} chat={chat} busy={busy} data={data} onAction={action => { editing.current = action === 'rename'; onAction(action); }} />
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>;
}

export function GroupDialog({ groups, onClose, onCreate }: { groups: string[]; onClose: () => void; onCreate: (name: string) => void }) {
  const [name, setName] = useState('');
  return <Dialog open onOpenChange={open => { if (!open) onClose(); }}>
    <DialogContent title="New chat group" description="Give the group a name to organize this conversation in the sidebar.">
      <form onSubmit={event => {
        event.preventDefault();
        if (name.trim()) onCreate(groups.find(item => item.toLocaleLowerCase() === name.trim().toLocaleLowerCase()) ?? name.trim());
      }}>
        <Input label="Group name" autoFocus value={name} maxLength={60} onChange={event => setName(event.currentTarget.value)} />
        <div className="dialog-actions"><Button type="submit" disabled={!name.trim()}>Move to group</Button></div>
      </form>
    </DialogContent>
  </Dialog>;
}

const chatDateGroupingKey = 'annacode/sidebar-group-chats-by-date';

function localDay(date: Date, offset = 0) {
  return new Date(date.getFullYear(), date.getMonth(), date.getDate() + offset).getTime();
}

function useToday() {
  const [today, setToday] = useState(() => localDay(new Date()));
  useEffect(() => {
    let timer: number;
    function sync() {
      window.clearTimeout(timer);
      const now = new Date();
      setToday(localDay(now));
      timer = window.setTimeout(sync, localDay(now, 1) - now.getTime() + 10);
    }
    sync();
    window.addEventListener('focus', sync);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('focus', sync);
    };
  }, []);
  return today;
}

function recentByDate(chats: Chat[], today: number) {
  const year = new Date(today).getFullYear();
  const yesterday = localDay(new Date(today), -1);
  const days = new Map<number, { label: string; chats: Chat[] }>();
  for (const chat of chats) {
    const at = chatActivityAt(chat);
    const date = new Date(at);
    const day = at ? localDay(date) : 0;
    const bucket = days.get(day);
    if (bucket) {
      bucket.chats.push(chat);
      continue;
    }
    const label = day === today ? 'Today' : day === yesterday ? 'Yesterday' : day === 0 ? 'Undated'
      : date.toLocaleDateString(undefined, { month: 'short', day: 'numeric', year: date.getFullYear() === year ? undefined : 'numeric' });
    days.set(day, { label, chats: [chat] });
  }
  return days;
}

export function Sidebar({ chats, current, view, live, questions, hidden, onSelect, onNew, onNewProjectChat, onNewProject, onStartArtifact, onOpenProject, selectedProject, onProjectAction, activity, onSearch, onNavigate, onChatAction, data, profileName, theme, onThemeChange, onSettings, updateNotice, onUpdates, onKeyboardShortcuts, onModelSettings }: {
  chats: Chat[];
  current: Chat;
  view: View;
  live: Record<string, LiveChat>;
  questions: Record<string, AgentDecision | null>;
  hidden: boolean;
  onSelect: (id: string) => void;
  onNew: () => void;
  activity: ProjectActivity;
  onNewProject: () => void;
  onStartArtifact: (output: OutputChoice, draft: string) => void;
  onOpenProject: (folder: string) => void;
  selectedProject?: string;
  onProjectAction: (folder:string, action:ProjectAction)=>void;
  onNewProjectChat: (folder: string) => void;
  onSearch: (trigger: HTMLElement) => void;
  onNavigate: (view: View) => void;
  onChatAction: (id: string, action: ChatAction) => void;
  data: ChatMenuData;
  profileName: string;
  theme: ThemePreference;
  onThemeChange: (theme: ThemePreference, trigger: HTMLButtonElement) => void;
  onModelSettings: () => void;
  onSettings: () => void;
  updateNotice?: string;
  onUpdates: () => void;
  onKeyboardShortcuts: () => void;
}) {
  const [renameFolder, setRenameFolder] = useState<string>();
  const [pinnedOpen, setPinnedOpen] = useState(true);
  const [avatarSrc] = useState(localWorkspacePortrait);
  const [projectsOpen, setProjectsOpen] = useState(true);
  const [recentExpanded, setRecentOpen] = useState<boolean>();
  const [archiveOpen, setArchiveOpen] = useState(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const searchInput = useRef<HTMLInputElement>(null);
  const [recency, setRecency] = useState('all');
  const [sort, setSort] = useState('activity');
  const [sessionStatus, setSessionStatus] = useState('active');
  const [filter, setFilter] = useState('');
  const [expandedLists, setExpandedLists] = useState({ chat: false, code: false });
  const showAll = expandedLists[current.mode];
  const [codeGroupedByDate, setCodeGroupedByDate] = useState(() => {
    try { return localStorage.getItem('annacode/group-code-sessions-by-date') === 'true'; } catch { return false; }
  });
  const [chatGroupedByDate, setChatGroupedByDate] = useState(() => {
    try { return localStorage.getItem(chatDateGroupingKey) === 'true'; } catch { return false; }
  });
  const today = useToday();
  const groupId = useId();
  const [closedGroups, setClosedGroups] = useState<string[]>([]);
  const [closedProjects, setClosedProjects] = useState<string[]>(() => {
    try {
      const value = JSON.parse(localStorage.getItem('annacode/collapsed-code-projects') ?? '[]');
      return Array.isArray(value) ? value.filter(item => typeof item === 'string') : [];
    } catch { return []; }
  });
  function toggleProject(folder: string) {
    const next = closedProjects.includes(folder) ? closedProjects.filter(item => item !== folder) : [...closedProjects, folder];
    setClosedProjects(next);
    localStorage.setItem('annacode/collapsed-code-projects', JSON.stringify(next));
  }
  const code = current.mode === 'code';
  const groupedByDate = code ? codeGroupedByDate : chatGroupedByDate;
  const conversationLabel = code ? 'Recent sessions' : 'Recents';
  const recentLimit = code ? 12 : 3;
  const shortcut = /Mac/i.test(navigator.userAgent) ? '⌘' : 'Ctrl+';
  const term = filter.trim().toLocaleLowerCase();
  const { running, runningFirst, visibleProject } = recentOrder(live, activity);
  const compare = (a: Chat, b: Chat) => sort === 'title' ? a.title.localeCompare(b.title) : chatActivityAt(b) - chatActivityAt(a);
  const cutoff = recency === 'all' ? 0 : Date.now() - Number(recency) * 86_400_000;
  const conversations = chats.filter(chat => chat.mode === current.mode && (running(chat) || chatActivityAt(chat) >= cutoff)
    && (!term || [chat.title, chat.folder, chat.folder && activity[chat.folder]?.name, chat.group].some(text => text?.toLocaleLowerCase().includes(term))));
  const matches = conversations.filter(chat => !chat.archived && (!code || sessionStatus !== 'archived'));
  const archived = conversations.filter(chat => chat.archived).sort(compare);
  const byProject = new Map<string, Chat[]>();
  if (code) {
    const projectChats = [...matches].sort((a, b) => runningFirst(a,b) || Number(!!b.pinned) - Number(!!a.pinned) || compare(a, b));
    for (const folder of data.projects) {
      if (!term || [folder,activity[folder]?.name].some(v=>v?.toLocaleLowerCase().includes(term))) byProject.set(folder, []);
    }
    for (const chat of projectChats) {
      if (!chat.folder || activity[chat.folder]?.archived || activity[chat.folder]?.removed) continue;
      const bucket = byProject.get(chat.folder) ?? [];
      bucket.push(chat);
      byProject.set(chat.folder, bucket);
    }
  }
  const pinned = matches.filter(chat => chat.pinned && (!code || !chat.folder || activity[chat.folder]?.removed));
  const freshChat = !code && view === 'session' && !current.entries.length && !current.renamed &&
    !current.prompt && !current.queued?.length && !current.pinned && !current.group && !current.folder && !current.attachments?.length &&
    !current.skill && !current.design && !current.output && !running(current) && !questions[current.id];
  // Code recents span projects even after a turn finishes. Chat keeps separate pinned and grouped lists.
  const recent = matches.filter(chat => code
    ? visibleProject(chat)
    : !chat.pinned && !chat.group && !(freshChat && chat.id === current.id))
    .sort((a, b) => runningFirst(a, b) || compare(a, b));
  // In Chat, reserve a slot for a selected conversation below the fold. Keep every live turn.
  const limit = !code && recent.findIndex(item => item.id === current.id) >= recentLimit ? recentLimit - 1 : recentLimit;
  const visible = showAll || term ? recent : recent.filter((chat, index) => running(chat) || index < limit || chat.id === current.id);
  // Keep the cross-project list accessible, but avoid echoing the only open project.
  const onlyFolder = recent[0]?.folder;
  const repeatedProject = code && !!onlyFolder && byProject.size === 1 && projectsOpen &&
    !closedProjects.includes(onlyFolder) && byProject.get(onlyFolder)?.length === recent.length &&
    recent.every(chat => chat.folder === onlyFolder);
  const recentOpen = recentExpanded ?? (!repeatedProject || !!term || groupedByDate);
  const row = (chat: Chat) => <ConversationRow key={chat.id} chat={chat} selected={view === 'session' && chat.id === current.id}
    status={live[chat.id]} question={questions[chat.id]} data={data} onSelect={() => onSelect(chat.id)}
    onAction={action => onChatAction(chat.id, action)} />;

  const pinnedProjects = code ? [] : data.projects.filter(folder => activity[folder]?.pinned &&
    (!term || [folder, activity[folder]?.name].some(text => text?.toLocaleLowerCase().includes(term))));
  const list = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    const node = list.current;
    const content = node?.firstElementChild;
    if (code || hidden || !node || !content) return;
    const measure = () => {
      const remaining = node.scrollHeight - node.clientHeight;
      node.toggleAttribute('data-overflow', remaining > 1);
      node.toggleAttribute('data-fade', remaining - node.scrollTop > 1);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(node);
    observer.observe(content);
    node.addEventListener('scroll', measure);
    measure();
    return () => { observer.disconnect(); node.removeEventListener('scroll', measure); };
  }, [code, hidden]);
  const search = <button className="nav-item sidebar-search" type="button" aria-haspopup="dialog" aria-keyshortcuts="Meta+K Control+K"
          title="Open workspace search (⌘/Ctrl+K)" onClick={event => onSearch(event.currentTarget)}>
          <Search size={16} aria-hidden="true" /><span>Search</span><kbd aria-hidden="true">{shortcut}K</kbd>
        </button>;
  const more = recentOpen && !term && recent.length > recentLimit && (showAll || visible.length < recent.length) &&
    <button type="button" className="chat-view-all" onClick={() => setExpandedLists(lists => ({ ...lists, [current.mode]: !showAll }))}>
      {code ? (showAll ? 'Show recent' : `View all ${recent.length}`) : (showAll ? 'Show less' : 'Show more')}
    </button>;

  return <aside id="workspace-sidebar" className="sidebar chat-rail" data-mode={code ? "code" : undefined} aria-label="Workspace sidebar" hidden={hidden}>
    <div className="sidebar-actions">
      <nav className="sidebar-nav" aria-label={code ? 'Code navigation' : 'Chat navigation'}>
        <button className="nav-item new-session" type="button" aria-label={code ? 'New' : 'New chat'}
          aria-current={freshChat ? 'page' : undefined}
          aria-keyshortcuts="Meta+N Control+N" onClick={onNew}>
          {code ? <><Plus size={16} aria-hidden="true" /><span>New</span><kbd aria-hidden="true">{shortcut}N</kbd></>
            : <><SquarePen size={16} aria-hidden="true"/><span>New chat</span></>}
        </button>
        {code ? <>
          {search}
          <button type="button" className="nav-item" aria-current={view === 'projects' ? 'page' : undefined} onClick={() => onNavigate('projects')}>
            <GalleryVerticalEnd size={16} aria-hidden="true"/><span>Projects</span>
          </button>
          <button type="button" className="nav-item" aria-current={view === 'recents' || view === 'artifacts' ? 'page' : undefined} onClick={() => onNavigate('recents')}>
            <LibraryIcon/><span>Your library</span>
          </button>
          <button type="button" className="nav-item" aria-current={view === 'plugins' ? 'page' : undefined} onClick={() => onNavigate('plugins')}>
            <Plug2 size={16} aria-hidden="true"/><span>Plugins</span>
          </button>
          <DropdownMenu.Root>
            <DropdownMenu.Trigger asChild>
              <button className="nav-item code-more" type="button" aria-current={codeDestinations.some(item => item.view === view) ? 'page' : undefined}>
                <MoreHorizontal size={16} aria-hidden="true" /><span>More</span>
              </button>
            </DropdownMenu.Trigger>
            <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" align="start" sideOffset={4}>
              {codeDestinations.map(({ view: destination, label, icon: Icon }) =>
                <DropdownMenu.Item key={destination} className="chat-context-item" aria-current={view === destination ? 'page' : undefined} onSelect={() => onNavigate(destination)}>
                  <Icon size={15} aria-hidden="true" />{label}
                </DropdownMenu.Item>)}
            </DropdownMenu.Content></DropdownMenu.Portal>
          </DropdownMenu.Root>
        </> : <CreateMenu chatOnly={!!current.connection.chatOnly} onStartArtifact={onStartArtifact} onNewProject={onNewProject}/>}
      </nav>
    </div>
    <nav ref={list} className="chat-list" aria-label={code ? "Sessions" : conversationLabel}>
      <div className="conversation-groups">
      {(pinned.length > 0 || pinnedProjects.length > 0) && <div className="conversation-group">
        <h2><button className="conversation-toggle" type="button" aria-expanded={pinnedOpen} aria-controls={`${groupId}-pinned`}
          onClick={() => setPinnedOpen(value => !value)}>Pinned <ChevronDown className="conversation-chevron" size={13} aria-hidden="true" /></button></h2>
        <div id={`${groupId}-pinned`} hidden={!pinnedOpen}>
          {pinnedProjects.map(folder => {
            const name = activity[folder]?.name || folderName(folder);
            const selected = view === 'projects' && selectedProject === folder;
            return <div key={folder} className="chat-row" data-current={selected || undefined}>
              {renameFolder === folder ? <InlineName value={name} label="Rename project" onFinish={value => {
                if (value) data.renameProject(folder, value);
                setRenameFolder(undefined);
              }}/> : <button className="chat-item" type="button" title={folder} aria-current={selected ? 'page' : undefined}
                onClick={() => onOpenProject(folder)}>
                <span className="chat-pictogram"><GalleryVerticalEnd size={16} aria-hidden="true"/></span>
                <span className="chat-item-text"><strong>{name}</strong></span>
              </button>}
              <ProjectActions rail name={name} pinned select={action => action === 'rename' ? setRenameFolder(folder) : onProjectAction(folder, action)}/>
            </div>;
          })}
          {pinned.map(row)}
        </div>
      </div>}
      {code && <section className="conversation-group code-project-list" aria-label="Code projects">
        <div className="conversation-heading">
          <h2><button className="conversation-toggle" type="button" aria-expanded={projectsOpen || !!term} aria-controls={`${groupId}-projects`}
            onClick={() => setProjectsOpen(open => !open)}>Projects <ChevronDown className="conversation-chevron" size={13} aria-hidden="true" /></button></h2>
          <Button className="list-filter" variant="ghost" size="sm" aria-label="New project" title="New project" onClick={() => {
            setProjectsOpen(true);
            onNewProject();
          }}>
            <Plus size={16} aria-hidden="true" />
          </Button>
        </div>
        <div id={`${groupId}-projects`} hidden={!projectsOpen && !term}>
          {[...byProject].sort(([a], [b]) => Number(!!activity[b]?.pinned) - Number(!!activity[a]?.pinned)).map(([folder, members], index) => {
            const name = activity[folder]?.name || folderName(folder);
            const section = `${groupId}-project-${index}`;
            const expanded = !!term || !closedProjects.includes(folder);
            return <section className="code-project-group" key={folder} aria-label={'Code project ' + name}>
              <div className="conversation-heading">
                <h2>{renameFolder === folder ? <InlineName value={name} label="Rename project" onFinish={value => {
                  if (value) data.renameProject(folder, value);
                  setRenameFolder(undefined);
                }} /> : <button className="conversation-toggle" type="button" aria-expanded={expanded} aria-controls={section}
                  title={folder} onClick={() => toggleProject(folder)}>
                  <span>{name}</span><ChevronRight className="project-chevron" size={13} aria-hidden="true"/>
                </button>}</h2>
                <ProjectActions pinned={activity[folder]?.pinned} name={name} select={action => action === 'rename' ? setRenameFolder(folder) : onProjectAction(folder,action)}/>
                <Button className="code-project-add" variant="ghost" size="sm" aria-label={'New session in ' + name}
                  title={'New session in ' + name} onClick={() => {
                    if (!expanded) toggleProject(folder);
                    onNewProjectChat(folder);
                  }}><Plus size={14} aria-hidden="true"/></Button>
              </div>
              <div id={section} className="code-project-sessions" hidden={!expanded}>{members.map(row)}</div>
            </section>;
          })}
        </div>
      </section>}
      {data.groups.map((name, index) => {
        const members = matches.filter(chat => chat.group === name && !chat.pinned && (!code || !chat.folder || activity[chat.folder]?.removed));
        if (!members.length) return null;
        const expanded = !!term || !closedGroups.includes(name);
        const section = `${groupId}-group-${index}`;
        return <div className="conversation-group" key={name}>
          <h2><button className="conversation-toggle" type="button" aria-expanded={expanded} aria-controls={section}
            onClick={() => setClosedGroups(items => items.includes(name) ? items.filter(item => item !== name) : [...items, name])}>
            <Folders size={14} aria-hidden="true" /><span>{name}</span><ChevronDown className="conversation-chevron" size={13} aria-hidden="true" />
          </button></h2>
          <div id={section} hidden={!expanded}>{members.map(row)}</div>
        </div>;
      })}
      <div className="conversation-group">
        <div className="conversation-heading">
          <h2><button className="conversation-toggle" type="button" aria-expanded={recentOpen} aria-controls={`${groupId}-recent`}
            onClick={() => setRecentOpen(!recentOpen)}>
            <span title={conversationLabel}>{conversationLabel}</span><ChevronDown className="conversation-chevron" size={13} aria-hidden="true" />
          </button></h2>
          <DropdownMenu.Root>
            <DropdownMenu.Trigger asChild><Button variant="ghost" size="sm" className="list-filter"
              aria-label={`Filter ${code ? 'sessions' : 'chats'}`} title={`Filter ${code ? 'sessions' : 'chats'}`}>
              <ListFilter size={15} aria-hidden="true"/>
            </Button></DropdownMenu.Trigger>
            <DropdownMenu.Portal>
              <DropdownMenu.Content className={code ? "chat-context sidebar-menu sidebar-filter-menu" : "chat-context sidebar-menu rail-flyout rail-filter"}
                {...(code ? { align: 'end', sideOffset: 5, collisionPadding: 8 } as const : { ...besideRail, sideOffset: 20 })}
                onCloseAutoFocus={event => {
                  if (searchOpen) { event.preventDefault(); searchInput.current?.focus(); }
                }}>
                <DropdownMenu.Item className="chat-context-item" onSelect={() => setSearchOpen(true)}>Search titles or projects</DropdownMenu.Item>
                <DropdownMenu.Separator className="chat-context-divider"/>
                {code && <SidebarFilterOptions label="Status" value={sessionStatus} options={ [['active','Active'], ['all','All'], ['archived','Archived']] }
                  onChange={value => { setSessionStatus(value); setArchiveOpen(value !== 'active'); }}/>}
                <SidebarFilterOptions inline={!code} label={code ? "Last activity" : "From"} value={recency} options={ [['all','Any time'], ['7','Last 7 days'], ['30','Last 30 days']] } onChange={setRecency}/>
                <DropdownMenu.Separator className="chat-context-divider"/>
                <SidebarFilterOptions inline={!code} label="Group by" value={groupedByDate ? 'date' : 'none'} options={ [['none','None'], ['date','Date']] } onChange={value => {
                  const next = value === 'date';
                  if (code) setCodeGroupedByDate(next);
                  else setChatGroupedByDate(next);
                  try { localStorage.setItem(code ? 'annacode/group-code-sessions-by-date' : chatDateGroupingKey, String(next)); } catch { /* Optional preference. */ }
                }}/>
                {!code && <DropdownMenu.Separator className="chat-context-divider"/>}
                <SidebarFilterOptions inline={!code} label="Sort by" value={sort} options={ [['activity','Last activity'], ['title','Title']] } onChange={setSort}/>
              </DropdownMenu.Content>
            </DropdownMenu.Portal>
          </DropdownMenu.Root>
        </div>
        {searchOpen && <div className="chat-filter">
          <Input ref={searchInput} type="search" autoFocus label={code ? 'Search sessions' : 'Search chats'}
            placeholder="Title or project" value={filter} onChange={event => {
              setFilter(event.currentTarget.value);
              setPinnedOpen(true);
              setRecentOpen(true);
            }}
            onKeyDown={event => { if (event.key === 'Escape') { setFilter(''); setSearchOpen(false); } }} />
        </div>}
        {term && !conversations.length && !pinnedProjects.length && <p className="sidebar-empty">No matches</p>}
        <div id={`${groupId}-recent`} role="group" aria-label={conversationLabel} hidden={!recentOpen}>
          {visible.filter(running).map(row)}
          {groupedByDate ? [...recentByDate(visible.filter(chat => !running(chat)), today)].map(([day, bucket]) => <section key={day} className="conversation-date" aria-labelledby={`${groupId}-${day}`}>
            <h3 id={`${groupId}-${day}`}>{bucket.label}</h3>
            {bucket.chats.map(row)}
          </section>) : visible.filter(chat => !running(chat)).map(row)}
        </div>
      </div>
      {code && archived.length > 0 && <div className="conversation-group">
        <h2><button className="conversation-toggle" type="button" aria-expanded={archiveOpen || !!term}
          aria-controls={`${groupId}-archive`} onClick={() => setArchiveOpen(value => !value)}>
          <Archive size={14} aria-hidden="true" /><span>Archived sessions</span><ChevronDown className="conversation-chevron" size={13} aria-hidden="true" />
        </button></h2>
        <div id={`${groupId}-archive`} hidden={!archiveOpen && !term}>{archived.map(row)}</div>
      </div>}
      {more}
      </div>
    </nav>

      {!code && <nav className="sidebar-nav chat-shortcuts" aria-label="Chat shortcuts">
        <button className="nav-item" type="button" onClick={() => onNavigate('recents')}
          aria-current={view === 'recents' || view === 'projects' || view === 'artifacts' ? 'page' : undefined}>
          <LibraryIcon/><span>Your library</span>
        </button>
        <button className="nav-item" type="button" aria-current={view === 'plugins' ? 'page' : undefined} onClick={() => onNavigate('plugins')}>
          <Plug2 size={16} aria-hidden="true"/><span>Explore</span>
        </button>
        {search}
      </nav>}
    <footer className="sidebar-account">
      <UserMenu className="sidebar-account-trigger" user={{ name: profileName.trim() || 'Local workspace', avatarSrc }} showName align="start"
        theme={theme} onThemeChange={onThemeChange}
        items={[
          ...(updateNotice ? [{ label: updateNotice, icon: <Download size={15} aria-hidden="true"/>, onSelect: onUpdates }] : []),
          { label: 'Settings', icon: <Settings size={16} aria-hidden="true" />, keys: ['⌘', ','], onSelect: onSettings },
          { label: 'Keyboard shortcuts', icon: <Keyboard size={16} aria-hidden="true" />, keys: ['⌘', '/'], onSelect: onKeyboardShortcuts },
          { label: 'Models & API keys', icon: <Key size={16} aria-hidden="true" />, onSelect: onModelSettings },
        ]} />
    </footer>
  </aside>;
}

export function ChatActionDialog({ chat, onClose, onConfirm }: {
  chat: Chat; onClose: () => void; onConfirm: () => Promise<void>;
}) {
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const conversation = chat.mode === 'code' ? 'session' : 'chat';

  async function submit(event: FormEvent) {
    event.preventDefault();
    if (saving) return;
    setSaving(true);
    setError('');
    try {
      await onConfirm();
      onClose();
    } catch (error) {
      setError(String(error));
      setSaving(false);
    }
  }

  return <Dialog open onOpenChange={open => { if (!open && !saving) onClose(); }}>
    <DialogContent title={`Delete ${conversation}?`}
      description="The conversation and its draft will be permanently deleted. Files in the project stay on disk.">
      <form onSubmit={submit}>
        <p className="delete-chat-title">{chat.title}</p>
        {error && <p className="activity-error" role="alert">{error}</p>}
        <div className="dialog-actions">
          <Button type="button" variant="secondary" disabled={saving} onClick={onClose}>Cancel</Button>
          <Button type="submit" variant="danger" disabled={saving}>
            Delete
          </Button>
        </div>
      </form>
    </DialogContent>
  </Dialog>;
}

function HistorySourceDetails({ source }: { source?: HistorySource }) {
  if (!source) return null;
  return <div className="message-source" role="group" aria-label="Source message details">
    <span>{historyAuthor(source.author)}</span>
    <span aria-hidden="true"> · </span>
    {source.date ? <time dateTime={source.date}>{source.date}</time> : <span>Date unavailable</span>}
    {source.date_kind === 'turn' && <span> (turn date)</span>}
  </div>;
}

export function ActivityEntry({ design, code, sessionId, entry, pending = false, status, streaming = false, onReview, onPreview, onScenarioSaved, replyActions, onSideQuestion, onRepeat, onHistoryLink, onProjectLink, historySource, artifactCards, onReviewConnector, onDismissConnector, onVisualFollowUp, onSaveVisual, onQuizProgress, onSaveSkill }: {
  design?: boolean;
  code?: boolean;
  sessionId?: string;
  entry: Entry; pending?: boolean; status?: string; streaming?: boolean; onReview?: (id: string) => void;
  replyActions?: boolean; onSideQuestion?: () => void; onRepeat?: () => void; onPreview?: (file: Artifact) => void;
  onScenarioSaved?: (source: string) => void;
  onHistoryLink?: (anchor: HistoryAnchor) => boolean;
  onProjectLink?: (path: string, range?: SourceRange) => void;
  historySource?: HistorySource;
  artifactCards?: Artifact[];
  onReviewConnector?: (id: string) => void;
  onDismissConnector?: (id: string) => void;
  onVisualFollowUp?: (text: string) => void;
  onSaveSkill?: (draft: SkillProposal) => Promise<void>;
  onQuizProgress?: (value: QuizProgress) => void;
  onSaveVisual?: (title: string, html: string) => Promise<Artifact>;
}) {
  const ru = useContext(TraceRussian);
  const [expanded,expand]=useState(false);
  if (entry.kind === 'code-audit') return <CodeAuditCard entry={entry} />;
  if (entry.kind === 'trace') return <ThoughtTrace code={code} trace={entry} status={status} onReview={onReview} onPreview={onPreview} onScenarioSaved={onScenarioSaved} />;
  if (entry.kind === 'thought') return <ThoughtLine duration={entry.duration} />;
  if (entry.kind === 'chat-card') return <><ChatCardView savedSkills={entry.savedSkills} onSaveSkill={onSaveSkill} progress={entry.quizProgress} onQuizProgress={onQuizProgress} card={entry.card} caption={entry.caption} onFollowUp={onVisualFollowUp} onSave={onSaveVisual} />
    {onSideQuestion && <div className="reply-actions" aria-label="Card actions"><SideQuestionAction onClick={onSideQuestion}/></div>}</>;
  if (entry.kind === 'connector-suggestion') {
    if (entry.dismissed) return null;
    const { id, label, operation, purpose } = entry.suggestion;
    const verb = { search: 'Search', read: 'Read', write: 'Update' }[operation];
    return <article className="connector-suggestion" aria-label={`Connector suggestion for ${label}`}>
      <span className="connector-icon"><Plug size={17} aria-hidden="true" /></span>
      <div className="connector-suggestion-copy">
        <div className="connector-heading"><strong>{label}</strong> <span className="connector-status" data-state="off">{ru ? 'Отключено' : 'Disabled'}</span></div>
        <p>{purpose || `${verb} data in ${label} after enabling the connector.`}</p>
        <div className="connector-suggestion-actions">
          {onReviewConnector && <Button size="sm" onClick={() => onReviewConnector(id)}>{ru ? 'Проверить подключение' : 'Review connector'} <ChevronRight size={13} aria-hidden="true"/></Button>}
          {onDismissConnector && <Button size="sm" variant="ghost" onClick={() => onDismissConnector(entry.id)}>{ru ? 'Скрыть' : 'Dismiss'}</Button>}
        </div>
      </div>
    </article>;
  }
  if (entry.kind === 'decision') {
    if (pending) return null;
    return <details data-message-id={entry.id} tabIndex={-1} className="message decision-card" aria-label="Previous agent question">
        <summary className="decision-question">{entry.prompt}</summary>
        <ol className="decision-options">
          {entry.options.map((option, index) => <li key={index}>
            <strong>{option.label}</strong>
            {index === entry.recommendation && <Badge size="sm" tone="info">{ru ? 'Рекомендуется' : 'Recommended'}</Badge>}
            <p>{option.detail}</p>
          </li>)}
        </ol>
    </details>;
  }
  if (entry.kind === 'task-start') {
    return <p className="task-start" role="status" aria-label={entry.mode === 'prepare_only' ? 'Preparation started' : 'Task started'}>{entry.text}{entry.assumption && <><br /><strong>Assumption</strong> · {entry.assumption}</>}</p>;
  }
  if (entry.kind === 'agent-message') {
    return <article data-message-id={entry.id} tabIndex={-1} className="message agent" aria-label="Agent update">
      <HistorySourceDetails source={historySource} />
      <MarkdownReply message={entry} text={entry.text} onHistoryLink={onHistoryLink} onProjectLink={onProjectLink} />
    </article>;
  }
  if (entry.kind === 'artifact' || entry.kind === 'browser-page' || entry.kind === 'external-action' || entry.kind === 'workspace-switch') return null;
  if (entry.kind === 'error') {
    const text = entry.text.trim();
    const limit = text.includes('model request limit');
    const empty = isEmptyReplyError(text);
    const oldStreamError = text === 'error decoding response body';
    const streamError = /^The (model response|model provider|request to the model provider) |^Could not connect to the model provider\./.test(text);
    const title = limit ? 'Turn request limit reached' : empty ? 'No reply was produced' : oldStreamError ? 'The model response was interrupted.' : text.split('\n')[0].slice(0, 160) || 'Turn failed';
    if (ru) return <Alert className="turn-error" tone="danger" title={limit ? 'Достигнут лимит запросов' : empty ? 'Нет ответа от модели' : oldStreamError ? 'Ответ прерван' : 'Ошибка выполнения'}>
      {limit ? 'Перед продолжением проверьте последний шаг.' : empty ? 'Попросите подвести промежуточный итог.' : oldStreamError ? 'Соединение прервано. Повторите запрос.' : null}
      <details><summary>Подробности</summary><pre>{text}</pre></details>
    </Alert>;
    return <Alert className="turn-error" tone="danger" title={title}>{limit
      ? 'Open activity to review the last operation before continuing.'
      : empty ? 'Ask for a summary of the work so far.'
      : oldStreamError ? 'The connection closed before the response finished. Try again to continue.'
      : streamError && text.startsWith(title + '\n') ? text.slice(title.length + 1)
      : text !== title ? <details><summary>Details</summary><pre>{text}</pre></details> : undefined}</Alert>;
  }
  if (entry.kind === 'tool') {
    const status = toolStatus(entry.result, 'Interrupted');
    return (
      <details className="tool-row">
        <summary><ChevronRight size={14} className="disclosure" aria-hidden="true" />
          <span>{toolLabel(entry.name)}</span>
          <Badge size="sm" tone={status === 'Error' ? 'danger' : 'neutral'}>{status}</Badge>
        </summary>
        <pre className="tool-output">{entry.result === undefined ? entry.input : entry.input + '\n\n' + entry.result}</pre>
      </details>
    );
  }
  const messageTime = entry.kind === 'user' && entry.at ? new Date(entry.at) : undefined;
  const hasTime = messageTime && Number.isFinite(messageTime.getTime());
  return <article data-message-id={entry.id} tabIndex={-1} className={'message ' + entry.kind} aria-label={entry.kind === 'user' ? 'You' : 'Agent'}>
    {entry.kind === 'agent' ? <>
      <HistorySourceDetails source={historySource} />
      <MarkdownReply message={entry} text={entry.text} streaming={streaming} onHistoryLink={onHistoryLink} onProjectLink={onProjectLink} artifactDelivery={entry.artifactDelivery} artifactCards={artifactCards} />
      {replyActions && <ReplyActions onSideQuestion={onSideQuestion} text={entry.text} onRepeat={onRepeat} />}
    </> : <>
      <div className="user-message-body">
        <HistorySourceDetails source={historySource} />
        {!!entry.files?.length && <ul className="message-files" aria-label="Attached files">
          {entry.files.map(file => <li key={file.id}><AttachmentTile file={file} sessionId={sessionId}/></li>)}
        </ul>}
        {(entry.extension || (entry.output && entry.output !== 'chat')) && <div className="chat-message-context" role="group" aria-label="Message context">
          {entry.extension && <ChatContextChip kind={entry.extension.kind ?? 'skill'} name={entry.extension.name} />}
          {entry.output && entry.output !== 'chat' && <ChatContextChip kind={entry.output} />}
        </div>}
        {entry.replies?.map((r, i) => <div key={i} className="sent-reply"><blockquote>{r.quote}</blockquote>{r.note}</div>)}
        {entry.text && (design && (entry.text.length>480 || entry.text.split('\n').length>8) ?
          <><div className="ds-brief" data-expanded={expanded}><MarkdownReply message={entry} text={entry.text} user onProjectLink={onProjectLink}/></div>
          <button className="ds-expand" aria-expanded={expanded} onClick={()=>expand(!expanded)}>{expanded?'Show less':'Show more'}</button></>
          : <MarkdownReply message={entry} text={entry.text} user onProjectLink={onProjectLink} />)}
      </div>
      {(hasTime || entry.text.trim()) && <div className="reply-actions message-actions" role="group" aria-label="Message actions">
        {hasTime && <time dateTime={messageTime.toISOString()} title={messageTime.toLocaleString()}>
          {messageTime.toLocaleTimeString(undefined, { hour: 'numeric', minute: '2-digit' })}
        </time>}
        {(entry.text.trim() || !!entry.replies?.length) && <>
          <CopyAction label="Copy message" getText={() => replyPrompt(entry.text, entry.replies)} richMessage={!entry.replies?.length} />
          {onSideQuestion && <SideQuestionAction onClick={onSideQuestion}/>}
        </>}
      </div>}
    </>}
  </article>;
}

export function ApprovalDialog({ copy, permission, onDecide }: {
  copy: ChatCopy; permission: Permission | null; onDecide: (allow: boolean, forSession?: boolean) => void;
}) {
  if (!permission) return null;
  const connector = permission.title.startsWith('Call MCP tool ')
    && /^([^\r\n]+)\n([^\r\n]+)\n\n(\{[^\r\n]*\})$/.exec(permission.details);
  const command = /^Directory: ([^\r\n]+)\nExecutable: ([^\r\n]+)\nArguments: (\[[^\r\n]*\])(?:\nPreview: ([^\r\n]+))?$/.exec(permission.details);
  return <section key={permission.id} className="inline-approval" role="group" aria-label="Action approval" tabIndex={-1}
    ref={element => {
      if (!element || element.dataset.focused) return;
      element.dataset.focused = 'true';
      const focusedSession = document.activeElement?.closest('[data-session-pane]');
      if (!focusedSession || focusedSession.contains(element)) element.focus({ preventScroll: true });
    }}
    onKeyDown={event => {
      if (event.key === 'Escape') { event.preventDefault(); onDecide(false); }
      else if (event.key === 'Enter' && (event.metaKey || event.ctrlKey || event.target === event.currentTarget)) {
        event.preventDefault(); onDecide(true, event.metaKey || event.ctrlKey);
      }
    }}>
    <header className="inline-approval-heading">
      <span className="inline-approval-icon" aria-hidden="true">{command ? <SquareTerminal size={18} /> : <Shield size={18} />}</span>
      <strong>{permission.title}</strong>
    </header>
    {connector ? <dl className="inline-approval-command">
      <dt>{copy.lang === 'ru' ? 'Коннектор' : 'Connector'}</dt><dd><code>{connector[1]}</code></dd>
      <dt>{copy.lang === 'ru' ? 'Назначение' : 'Destination'}</dt><dd><code>{connector[2]}</code></dd>
      <dt>{copy.lang === 'ru' ? 'Аргументы' : 'Arguments'}</dt><dd><code>{connector[3]}</code></dd>
    </dl> : command ? <dl className="inline-approval-command">
      <dt>{copy.lang === 'ru' ? 'Каталог' : 'Directory'}</dt><dd><code>{command[1]}</code></dd>
      <dt>{copy.lang === 'ru' ? 'Программа' : 'Executable'}</dt><dd><code>{command[2]}</code></dd>
      <dt>{copy.lang === 'ru' ? 'Аргументы' : 'Arguments'}</dt><dd><code>{command[3]}</code></dd>
      {command[4] && <><dt>{copy.lang === 'ru' ? 'Предпросмотр' : 'Preview'}</dt><dd><code>{command[4]}</code></dd></>}
    </dl> : <pre className="permission-details">{permission.details}</pre>}
    <footer className="inline-approval-actions">
      <Button type="button" size="sm" variant="ghost" onClick={() => onDecide(false)}>{copy.deny} <kbd aria-hidden="true">Esc</kbd></Button>
      <div>
        <Button type="button" size="sm" variant="secondary" title="Allow repeats of this exact action in this session" onClick={() => onDecide(true, true)}>{copy.session} <kbd aria-hidden="true">⌘ ↵</kbd></Button>
        <Button type="button" size="sm" onClick={() => onDecide(true)}>{copy.once} <kbd aria-hidden="true">↵</kbd></Button>
      </div>
    </footer>
  </section>;
}
