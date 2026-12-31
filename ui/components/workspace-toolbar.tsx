import { InlineName } from './inline-name';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { useState, type ReactNode } from 'react';
import type { ProjectPane } from './changes-panel';
import { Network, Activity, FileDown, FolderSearch, GitFork, Check, ChevronDown, ChevronLeft, ChevronRight, Code2, Download, FolderOpen, Ghost, GitCompareArrows, Globe, MoreHorizontal, ListTodo, PanelRight, PanelLeft, PanelsTopLeft, Play, Search, Terminal } from 'lucide-react';
import { ChatActionsMenu, type ChatAction, type ChatMenuData } from '../components';
import { folderName, type Chat, type Mode, type ModeAttention, type View } from '../sessions';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';

const pageTitles: Record<Exclude<View, 'session'>, string> = {
  recents: 'Recents', projects: 'Projects', artifacts: 'Artifacts', design: 'Design',
  plugins: 'Explore', scheduled: 'Scheduled', customize: 'Customize',
};

type CodeWorkspaceMenuProps = {
  label?: string;
  chat: Chat;
  panes: ProjectPane[];
  busy: boolean;
  canPreview: boolean;
  previewOpen: boolean;
  browserOpen: boolean;
  canExport: boolean;
  exporting: boolean;
  onSplit?: () => void;
  splitOpen?: boolean;
  onPane: (pane: ProjectPane) => void;
  onPreview: () => void;
  onBrowser?: () => void;
  agentsOpen?: boolean;
  agentCount?: number;
  onAgents?: () => void;
  onActivity?: () => void;
  onPlan?: () => void;
  onRevealProject: () => void;
  onWorktree: () => void;
  onExport: () => void;
  onIncognito?: () => void;
};

export function CodeWorkspaceMenu({ label = 'Workspace panels', chat, panes, busy, canPreview, previewOpen, browserOpen,
  canExport, exporting, onSplit, splitOpen, onPane, onPreview, onBrowser, agentsOpen, agentCount, onAgents, onActivity, onPlan, onRevealProject, onWorktree, onExport, onIncognito }: CodeWorkspaceMenuProps) {
  const modifier = /Mac/i.test(navigator.userAgent) ? '⇧⌘' : 'Ctrl+Shift+';
  const [open, setOpen] = useState(false);
  return <Menu.Root open={open} onOpenChange={setOpen}>
    <Menu.Trigger asChild><Button className="code-panel-menu" variant="ghost" size="sm" aria-label={label} title={label}
      onClick={event => { if (event.detail === 0) setOpen(value => !value); }}>
      <PanelRight size={17} aria-hidden="true" /><ChevronDown size={11} aria-hidden="true" />
    </Button></Menu.Trigger>
    <Menu.Portal><Menu.Content className="chat-context code-panel-options" align="end" sideOffset={6}>
      {canPreview && <Menu.CheckboxItem className="chat-context-item" checked={previewOpen} onCheckedChange={onPreview}>
        <Play size={15} aria-hidden="true" /><span>Live preview</span>
        <Menu.ItemIndicator className="code-panel-checked"><Check size={14} aria-hidden="true" /></Menu.ItemIndicator>
        <kbd aria-hidden="true">{modifier}P</kbd>
      </Menu.CheckboxItem>}
      {chat.folder && ([
        { pane: 'git', title: 'Git changes', Icon: GitCompareArrows, shortcut: modifier + 'D' },
        { pane: 'terminal', title: 'Terminal', Icon: Terminal, shortcut: /Mac/i.test(navigator.userAgent) ? '⌃`' : 'Ctrl+`' },
        { pane: 'files', title: 'Project files', Icon: FolderOpen },
      ] as const).filter(({ pane }) => pane !== 'terminal' || !chat.archived).map(({ pane, title, Icon, ...option }) =>
        <Menu.CheckboxItem key={pane} className="chat-context-item" checked={panes.includes(pane)} onCheckedChange={() => onPane(pane)}>
          <Icon size={15} aria-hidden="true" /><span>{title}</span>
          <Menu.ItemIndicator className="code-panel-checked"><Check size={14} aria-hidden="true" /></Menu.ItemIndicator>
          {'shortcut' in option && <kbd aria-hidden="true">{option.shortcut}</kbd>}
        </Menu.CheckboxItem>)}
      {onAgents && <Menu.CheckboxItem className="chat-context-item" checked={agentsOpen} onCheckedChange={onAgents}>
        <Network size={15} aria-hidden="true"/><span>Agents</span>
        <Menu.ItemIndicator className="code-panel-checked"><Check size={14} aria-hidden="true"/></Menu.ItemIndicator>
        {!!agentCount && <kbd aria-hidden="true">{agentCount}</kbd>}
      </Menu.CheckboxItem>}
      {onBrowser && <Menu.CheckboxItem className="chat-context-item" checked={browserOpen} onCheckedChange={onBrowser}>
        <Globe size={15} aria-hidden="true" /><span>Browser</span>
        <Menu.ItemIndicator className="code-panel-checked"><Check size={14} aria-hidden="true" /></Menu.ItemIndicator>
      </Menu.CheckboxItem>}
      {(onSplit || onActivity || onPlan) && <Menu.Separator className="chat-context-divider" />}
      {onSplit && <Menu.Item className="chat-context-item" onSelect={onSplit}>
        <PanelsTopLeft size={15} aria-hidden="true" /><span>{splitOpen ? 'Change split session…' : 'Split-screen…'}</span>
      </Menu.Item>}
      {onActivity && <Menu.Item className="chat-context-item" onSelect={onActivity}><Activity size={15} aria-hidden="true" /><span>Task activity</span></Menu.Item>}
      {onPlan && <Menu.CheckboxItem className="chat-context-item" disabled={busy} checked={!!chat.plan} onCheckedChange={onPlan}>
        <ListTodo size={15} aria-hidden="true" /><span>Plan mode</span>
        <Menu.ItemIndicator className="code-panel-checked"><Check size={14} aria-hidden="true" /></Menu.ItemIndicator>
      </Menu.CheckboxItem>}
      {(chat.folder || canExport || onIncognito) && <Menu.Separator className="chat-context-divider" />}
      {chat.folder && <Menu.Item className="chat-context-item" onSelect={onRevealProject}><FolderSearch size={15} aria-hidden="true" /><span>Show project in Finder</span></Menu.Item>}
      {chat.worktree && <Menu.Label className="code-panel-note" title={chat.worktree}>Git worktree</Menu.Label>}
      {chat.folder && !chat.worktree && !chat.archived && !chat.entries.length && <Menu.Item className="chat-context-item" disabled={busy} onSelect={onWorktree}><GitFork size={15} aria-hidden="true" /><span>Create Git worktree</span></Menu.Item>}
      {canExport && <Menu.Item className="chat-context-item" disabled={exporting} onSelect={onExport}><FileDown size={15} aria-hidden="true" /><span>Export conversation</span></Menu.Item>}
      {onIncognito && <Menu.Item className="chat-context-item" onSelect={onIncognito}><Ghost size={15} aria-hidden="true" /><span>Use incognito</span></Menu.Item>}
    </Menu.Content></Menu.Portal>
  </Menu.Root>;
}

export function WorkspaceToolbar({ chat, data, view, codeActions, onOpenProject, sidebarHidden, canBack, canForward, busy, canExport, exporting, changesOpen, browserOpen, onBrowser, attention, onSidebar, onHistory, onSearch, onMode, onChatAction, onChanges, onRevealProject, onExport, onIncognito }: {
  codeActions?: ReactNode; onOpenProject: (folder: string) => void; chat: Chat; data: ChatMenuData; view: View; sidebarHidden: boolean; canBack: boolean; canForward: boolean;
  busy: boolean; canExport: boolean; exporting: boolean;
  changesOpen: boolean;
  browserOpen?: boolean; onBrowser?: () => void;
  attention: Partial<Record<Mode, ModeAttention>>;
  onSidebar: () => void; onHistory: (direction: -1 | 1) => void; onSearch: (trigger: HTMLElement) => void; onMode: (mode: Mode) => void;
  onChatAction: (action: ChatAction) => void; onChanges: () => void; onRevealProject: () => void; onExport: () => void; onIncognito?: () => void;
}) {
  const [renameId, setRenameId] = useState<string>();
  const sidebarLabel = sidebarHidden ? 'Show sidebar' : 'Hide sidebar';
  const chatVisible = view === 'session';
  const modes = ([
    { value: 'chat', name: 'Chat', Icon: ConversationIcon },
    { value: 'code', name: 'Code', Icon: Code2 },
  ] as const).map(({ value, name, Icon }) => {
    const indicator = chat.mode === value ? undefined : attention[value];
    const suffix = indicator === 'waiting' ? ', needs attention' : indicator === 'unread' ? ', new results' : '';
    return { value, label: `${name} mode${suffix}`, hint: `${name}${suffix}`, icon: <span className="workspace-mode-icon">
      <Icon size={16} aria-hidden="true" />
      {indicator && <span className="workspace-mode-indicator" data-state={indicator} aria-hidden="true" />}
    </span> };
  });
  const chatRail = !sidebarHidden;
  const historyButtons = <>
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Go back" title="Go back"
        disabled={!canBack} onClick={() => onHistory(-1)}><ChevronLeft size={17} aria-hidden="true" /></Button>
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Go forward" title="Go forward"
        disabled={!canForward} onClick={() => onHistory(1)}><ChevronRight size={17} aria-hidden="true" /></Button>
  </>;
  return <header className="workspace-toolbar" data-chat-rail={chatRail || undefined}>
    <div className="toolbar-navigation">
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label={sidebarLabel} title={sidebarLabel}
        aria-controls="workspace-sidebar" aria-expanded={!sidebarHidden} onClick={onSidebar}>
        <PanelLeft size={16} aria-hidden="true" />
      </Button>
      {historyButtons}
      {sidebarHidden && <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Search" title="Open workspace search (⌘/Ctrl+K)"
        onClick={event => onSearch(event.currentTarget)}><Search size={16} aria-hidden="true" /></Button>}
      <AnimatedChoices className="workspace-modes" label="Workspace mode" value={chat.mode} onChange={onMode} choices={modes} />
    </div>
    <div className="toolbar-page">
      {chatVisible ? <>
        <div className="toolbar-session-label" data-code-title={chat.mode === 'code' && !chat.design || undefined}>
          {chat.mode === 'code' && chat.folder && <div className="toolbar-project-crumb">
            <button type="button" className="toolbar-project-button" title={chat.folder} onClick={() => onOpenProject(chat.folder!)}>
              <FolderOpen size={15} aria-hidden="true" /><span>{data.activity?.[chat.folder]?.name || folderName(chat.folder)}</span>
            </button>
            <span className="toolbar-crumb-divider" aria-hidden="true">/</span>
          </div>}
          <h1 className="toolbar-title" aria-label={chat.title}>
          {renameId === chat.id ? <InlineName value={chat.title} label="Rename conversation" onFinish={title => {
            if (title) data.renameChat(chat.id, title);
            setRenameId(undefined);
          }} /> : <ChatActionsMenu chat={chat} busy={busy} data={data} onAction={action => action === 'rename' ? setRenameId(chat.id) : onChatAction(action)} className="toolbar-title-menu" label={`Conversation menu for ${chat.title}`}>
            <span>{chat.title}</span><MoreHorizontal size={16} aria-hidden="true" />
          </ChatActionsMenu>}
          </h1>
          {chat.mode === 'code' && !chat.design && !chat.folder && <span className="code-local">Local</span>}
        </div>
        <div className="header-actions">
          {chat.mode === 'code' ? codeActions : <>
          {onIncognito && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Use incognito"
            title="Use incognito (⌘/Ctrl+Shift+I)" onClick={onIncognito}><Ghost size={17} aria-hidden="true" /></Button>}
          {chat.folder && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Show project in Folder" title="Show project in Folder" onClick={onRevealProject}>
            <FolderOpen size={16} aria-hidden="true" />
          </Button>}
          {onBrowser && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Browser" title="Browser"
            aria-expanded={browserOpen} onClick={onBrowser}><Globe size={17} aria-hidden="true" /></Button>}
          {chat.folder && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Changes" title="Changes" aria-expanded={changesOpen} aria-controls={changesOpen ? "workspace-changes" : undefined} onClick={onChanges}>
            <GitCompareArrows size={16} aria-hidden="true" />
          </Button>}
          {canExport && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Export conversation" title="Export conversation"
            disabled={exporting} onClick={onExport}><Download size={16} aria-hidden="true" /></Button>} </>}
        </div>
      </> : sidebarHidden && <span className="toolbar-page-label">{pageTitles[view]}</span>}
    </div>
  </header>;
}

function ConversationIcon({size}: {size: number}) {
  return <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor"
    strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
    <path d="M18 8A8 8 0 1 0 4 15l-2 4h6"/>
    <path d="M20.5 18.5a5 5 0 1 0-4 2h5.7z"/>
  </svg>;
}
