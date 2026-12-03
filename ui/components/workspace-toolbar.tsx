import * as Menu from '@radix-ui/react-dropdown-menu';
import type { ProjectPane } from './changes-panel';
import { ChevronDown, ChevronLeft, ChevronRight, Code2, Download, FolderOpen, Ghost, GitBranch, GitCompareArrows, Globe, Layers3, MessageSquare, Monitor, PanelRight, PanelLeft, Search } from 'lucide-react';
import { ChatActionsMenu, type ChatAction, type ChatMenuData } from '../components';
import type { Chat, Mode, ModeAttention, View } from '../sessions';
import { AnimatedChoices } from './animated-choices';
import { Button } from './arc/button/button';

const pageTitles: Record<Exclude<View, 'session'>, string> = {
  projects: 'Projects', artifacts: 'Artifacts', design: 'Design',
  plugins: 'Plugins', scheduled: 'Scheduled', customize: 'Customize',
};

export function WorkspaceToolbar({ panes = [], onPane, chat, data, view, sidebarHidden, canBack, canForward, busy, canExport, exporting, changesOpen, devPreviewOpen, browserOpen, onBrowser, sideChatOpen, onSideChat, attention, onDevPreview, onWorktree, onSidebar, onHistory, onSearch, onMode, onChatAction, onChanges, onRevealProject, onExport, onIncognito }: {
  panes?: ProjectPane[]; onPane: (pane: ProjectPane) => void; chat: Chat; data: ChatMenuData; view: View; sidebarHidden: boolean; canBack: boolean; canForward: boolean;
  busy: boolean; canExport: boolean; exporting: boolean;
  changesOpen: boolean; devPreviewOpen: boolean; onDevPreview: () => void; onWorktree: () => void;
  browserOpen?: boolean; onBrowser?: () => void; sideChatOpen?: boolean; onSideChat?: () => void;
  attention: Partial<Record<Mode, ModeAttention>>;
  onSidebar: () => void; onHistory: (direction: -1 | 1) => void; onSearch: (trigger: HTMLElement) => void; onMode: (mode: Mode) => void;
  onChatAction: (action: ChatAction) => void; onChanges: () => void; onRevealProject: () => void; onExport: () => void; onIncognito?: () => void;
}) {
  const sidebarLabel = sidebarHidden ? 'Show sidebar' : 'Hide sidebar';
  const chatVisible = view === 'session';
  const modes = ([
    { value: 'chat', name: 'Chat', Icon: MessageSquare },
    { value: 'code', name: 'Code', Icon: Code2 },
  ] as const).map(({ value, name, Icon }) => {
    const indicator = chat.mode === value ? undefined : attention[value];
    const suffix = indicator === 'waiting' ? ', needs attention' : indicator === 'unread' ? ', new results' : '';
    return { value, label: `${name} mode${suffix}`, hint: `${name}${suffix}`, icon: <span className="workspace-mode-icon">
      <Icon size={16} aria-hidden="true" />
      {indicator && <span className="workspace-mode-indicator" data-state={indicator} aria-hidden="true" />}
    </span> };
  });
  return <header className="workspace-toolbar">
    <div className="toolbar-navigation">
      <span className="brand-mark" role="img" aria-label="AnnaCode" title="AnnaCode"><Layers3 size={15} aria-hidden="true" /></span>
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label={sidebarLabel} title={sidebarLabel}
        aria-controls="workspace-sidebar" aria-expanded={!sidebarHidden} onClick={onSidebar}>
        <PanelLeft size={16} aria-hidden="true" />
      </Button>
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Go back" title="Go back"
        disabled={!canBack} onClick={() => onHistory(-1)}><ChevronLeft size={17} aria-hidden="true" /></Button>
      <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Go forward" title="Go forward"
        disabled={!canForward} onClick={() => onHistory(1)}><ChevronRight size={17} aria-hidden="true" /></Button>
      {sidebarHidden && <Button className="toolbar-icon" size="sm" variant="ghost" type="button" aria-label="Search" title="Open workspace search (⌘/Ctrl+K)"
        onClick={event => onSearch(event.currentTarget)}><Search size={16} aria-hidden="true" /></Button>}
      <AnimatedChoices className="workspace-modes" label="Workspace mode" value={chat.mode} onChange={onMode} choices={modes} />
    </div>
    <div className="toolbar-page">
      {chatVisible ? <>
        <h1 className="toolbar-title" aria-label={chat.title}>
          <ChatActionsMenu chat={chat} busy={busy} data={data} onAction={onChatAction} className="toolbar-title-menu" label={`Conversation menu for ${chat.title}`}>
            <span>{chat.title}</span><ChevronDown size={14} aria-hidden="true" />
          </ChatActionsMenu>
        </h1>
        <div className="header-actions">
          {onSideChat && <Button variant="ghost" size="sm" aria-label="Side chat" aria-expanded={sideChatOpen}
            title="Side chat (⌘/Ctrl+;)" onClick={onSideChat}><MessageSquare size={16} aria-hidden="true"/></Button>}
          {chat.mode === 'code' ? <Menu.Root><Menu.Trigger asChild>
            <Button variant="ghost" size="sm" aria-label="Workspace panels" title="Workspace panels"><PanelRight size={18}/></Button>
          </Menu.Trigger><Menu.Portal><Menu.Content className="chat-context" align="end" sideOffset={6}>
            {chat.folder && (['files','git','terminal'] as const).filter(pane => pane !== 'terminal' || !chat.archived).map(pane =>
              <Menu.CheckboxItem key={pane} className="chat-context-item" checked={panes.includes(pane)} onCheckedChange={() => onPane(pane)}>
                {{files:'Project files',git:'Git changes',terminal:'Terminal'}[pane]} <Menu.ItemIndicator aria-hidden="true">✓</Menu.ItemIndicator>
              </Menu.CheckboxItem>)}
            {onBrowser && <Menu.CheckboxItem className="chat-context-item" checked={browserOpen} onCheckedChange={onBrowser}>Browser <Menu.ItemIndicator aria-hidden="true">✓</Menu.ItemIndicator></Menu.CheckboxItem>}
            {chat.folder && !chat.archived && <Menu.CheckboxItem className="chat-context-item" checked={devPreviewOpen} onCheckedChange={onDevPreview}>Live preview <Menu.ItemIndicator aria-hidden="true">✓</Menu.ItemIndicator></Menu.CheckboxItem>}
            {chat.folder && <Menu.Item className="chat-context-item" onSelect={onRevealProject}>Show project in Finder</Menu.Item>}
            {chat.worktree && <Menu.Label className="chat-context-item" title={chat.worktree}>Git worktree</Menu.Label>}
            {chat.folder && !chat.worktree && !chat.archived && !chat.entries.length && <Menu.Item className="chat-context-item" disabled={busy} onSelect={onWorktree}>Create Git worktree</Menu.Item>}
            {canExport && <Menu.Item className="chat-context-item" disabled={exporting} onSelect={onExport}>Export conversation</Menu.Item>}
            {onIncognito && <Menu.Item className="chat-context-item" onSelect={onIncognito}>Use incognito</Menu.Item>}
          </Menu.Content></Menu.Portal></Menu.Root> : <>          {onIncognito && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Use incognito"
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
