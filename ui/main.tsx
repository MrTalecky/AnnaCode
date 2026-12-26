import { replyPrompt } from './message-replies';
import { webDesignTarget } from './agent-stage';
import { chatCopy } from './chat-language';
import { ExportNotice } from './components/export-notice';
import { SessionContext } from './components/session-context';
import { rejectedDestination, traceExtension } from './activity-trace';
import {DesignCard,DesignHome,Studio,initDesign,designBrief,designTranscript} from './components/design-studio';
import { listProjectAttachments } from './desktop';
import { budgetPrompt, readBudget } from './budget';
import { nextSchedule, parseSchedule, readProjectSchedules, scheduleStorageKey, type ProjectSchedule } from './project-schedule';
import { applyBackground } from './background';
import { backgroundUpdates, acknowledgeBackground, setScheduledWakeups, supportsScheduledWakeups } from './desktop';
import { AgentsPanel, sessionAgents } from './components/agents-panel';
import { TurnEntries } from './components/turn-entries';
import type { SourceRange } from './components/highlighted-code';
import { CodeAuditCard } from './components/code-audit-card';
import { codeAuditId, codeAuditReport, pendingAuditTasks, shouldShowCodeAudit } from './code-audit';
import { PanelDivider } from './components/panel-divider';
import { WorkspaceMark } from './components/workspace-mark';
import { Archive, ArrowDown, Network, FolderOpen, FolderPlus, Ghost, Play, X } from 'lucide-react';
import { lazy, Suspense, useCallback, useEffect, useEffectEvent, useLayoutEffect, useRef, useState } from 'react';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { cardMarkdown } from './chat-cards';
import { SideChat, emptySideThread, type SideThread } from './components/side-chat';
import { DetachedWorkspace, openWorkspaceWindow, returnWorkspaceWindow, type DockSession } from './components/detached-workspace';
import { documentDraftKey, readDocumentDraft } from './document-drafts';
import { MotionConfig, useReducedMotion } from 'motion/react';
import { ActivityEntry, ApprovalDialog, ChatActionDialog, GroupDialog, Sidebar, type ChatAction } from './components';
import ArcadePixel from './components/smoothui/arcade-pixel/arcade-pixel';
import type { ThemePreference } from './components/arc/user-menu/user-menu';
import { ArtifactCard, ArtifactPanel, opensInArtifactPreview } from './components/artifact-panel';
import { DevPreviewPanel } from './components/dev-preview-panel';
import { BrowserPageCard, BrowserPagePanel, PreviewTabs, type LiveBrowserTab } from './components/browser-pages';
import { LiveBrowserPanel } from './components/live-browser-panel';
import { ProjectHub } from './components/project-hub';
import { ChangesPanel, type ProjectPane, type ReviewChoice } from './components/changes-panel';
import { useAppUpdates } from './components/app-updates';
import { GitHubInstaller, requestedGitHub } from './components/github-installer';
import { ServiceDirectory, requestedConnector, type ConnectorRequest } from './components/service-directory';
import { SettingsDialog, type SettingsTab } from './components/settings-dialog';
import { ProjectActionDialog, type ProjectAction } from './components/project-actions';
import { ProjectDialog, type ProjectRequest } from './components/project-dialog';
import type { ProjectActivity } from './components/project-catalog';
import { TranscriptRail } from './components/transcript-rail';
import { WorkspaceSearch } from './components/workspace-search';
import { SessionLayout, SessionSplitPicker, readSplitPair, splitPairKey, type SplitPair } from './components/session-split';
import { addScenarioEvent, addSubagentEvent, fileAction, isEmptyReplyError, recordReasoning, scenarioAttempt, traceText, type BrowserScenarioActivity, type SubagentActivity, type TraceEntry, type TraceOutcome, type TraceStep } from './activity-trace';
import { CodeWorkspaceMenu, WorkspaceToolbar } from './components/workspace-toolbar';
import { CodeActivity } from './components/code-activity';
import { CodeWaitingSessions } from './components/code-waiting-sessions';
import { Composer, readComposerPreferences, storeComposerPreferences } from './components/composer';
import { SidebarPage } from './sidebar-pages';
import { Button } from './components/arc/button/button';
import { EmptyState } from './components/arc/empty-state/empty-state';
import { planProjectThreads, actOnBrowser, cancelTurn, closeIncognito, createCodeWorktree, createProjectSession, decide, deleteSession, exportConversation, generateTitle, importProjectReferences, liveBrowserAvailable, sessionCatalog, openIncognito, openProjectSession, openWorkspace, respondChatHistory, revealProject, runTurn, saveProjectContext, saveSkillProposal, saveVisualArtifact, setCodeSessionArchived, steerTurn, worktreeDiff, type AgentDecision, type DecisionAnswer, type AgentEvent, type Artifact, type LiveBrowserStatus, type OutputChoice } from './desktop';
import { reviewMessage, type DiffComment } from './diff-review';
import { findHistorySource, pickHistory, type HistoryAnchor, type HistorySource } from './chat-history';
import { artifactCardsByTurn, conversationMarkdown, mentionsLinks } from './transcript';
import { ReducedWorkspaceMotion } from './workspace-motion';
import { applyWorkspaceAppearance, personalContext, preferencesKey, readWorkspacePreferences, storeWorkspacePreferences, type WorkspacePreferences } from './workspace-preferences';
import { suppressedTopicCommand, withheldTopicWords } from './workspace-memory';
import { writingPreferenceCommand, writingScopes } from './writing-preferences';
import { projectMemoryCommand } from './project-memory-command';
import { applyChatMemory } from './desktop';
import { chatActivityAt, completedReplies, folderName, greetings, id, modelConnection, newChat, ready, restoreChats, selectComposerModel, sessionWait, storeChats, type Chat, type Entry, type LiveChat, type Mode, type ModeAttention, type QueuedMessage, type SessionWait, type UserEntry, type View } from './sessions';
import '@fontsource-variable/geist';
import './components/arc/foundation.css';
import './components/workspace-kit/type.css';
import './components/workspace-kit/menu.css';
import './style.css';
import './components/chat-surfaces.css';
import './components/chat-sidebar.css';
import './components/workspace-kit/collection.css';

function ProjectDate({ at }: { at?: number }) {
  if (!at) return null;
  const date = new Date(at);
  return <div className="project-date"><time dateTime={date.toISOString()}>
    {new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(date)}
  </time></div>;
}

type Location = { chatId: string; view: View; project?: string; connector?: string };
const SavedFolder = lazy(() => import('./components/react-bits/Folder/Folder'));

const sidebarKey = 'agent-harness/sidebar-hidden';
const projectActivityKey = 'agent-harness/projects/activity/v1';

function readProjectActivity(): ProjectActivity {
  try {
    const saved = JSON.parse(localStorage.getItem(projectActivityKey) ?? '{}');
    const result: ProjectActivity = Object.create(null);
    for (const [folder, value] of Object.entries(saved ?? {})) {
      if (!value || typeof value !== 'object') continue;
      const { rootChatId, openedAt, pinned, name, archived, removed, threadModel } = value as ProjectActivity[string];
      result[folder] = {
        threadModel: threadModel && typeof threadModel.connection?.model === 'string' &&
          typeof threadModel.connection?.baseUrl === 'string' && typeof threadModel.preset === 'string' ? threadModel : undefined,
        rootChatId: typeof rootChatId === 'string' ? rootChatId : undefined,
        openedAt: typeof openedAt === 'number' && openedAt > 0 && openedAt <= 8.64e15 ? openedAt : undefined,
        pinned: pinned === true, name: typeof name === "string" ? name : undefined, archived: archived === true, removed: removed === true,
      };
    }
    return result;
  } catch { return {}; }
}

function readSidebarPreference() {
  try { return localStorage.getItem(sidebarKey) === 'true'; } catch { return false; }
}

type ReadingPosition = { top: number; first?: string };

function readingPosition(element: HTMLElement): ReadingPosition {
  return { top: element.scrollTop, first: element.querySelector<HTMLElement>('[data-history-start]')?.dataset.historyStart };
}

function isAboveLatest(element: HTMLElement) {
  return element.scrollHeight - element.scrollTop - element.clientHeight > 64;
}

function App({ initial }: { initial: Awaited<ReturnType<typeof restoreChats>> }) {
  const [theme, setTheme] = useState<ThemePreference>(initialTheme);
  const [chats, setChats] = useState(initial.chats);
  const latestChats = useRef(chats);
  const [messageJump, setMessageJump] = useState<HistoryAnchor>();
  const [historySource, setHistorySource] = useState<HistorySource>();
  const [privateChat, setPrivateChat] = useState<Chat | null>(null);
  const [privateError, setPrivateError] = useState('');
  const privateId = useRef<string | null>(null);
  const openingPrivate = useRef(false);
  const privateReturnPosition = useRef<ReadingPosition | undefined>(undefined);
  const [active, setActive] = useState(initial.active);
  const updates = useAppUpdates();
  const [live, setLive] = useState<Record<string, LiveChat>>({});
  const [questions, setQuestions] = useState<Record<string, AgentDecision | null>>({});
  const [loadingCatalog, setLoadingCatalog] = useState(true);
  const [knownProjects, setKnownProjects] = useState<string[]>([]);
  const [projectActivity, setProjectActivity] = useState(readProjectActivity);
  const [projectSchedules, setProjectSchedules] = useState(readProjectSchedules);
  const scheduleRef = useRef(projectSchedules);
  const wakeupKey = 'annacode-scheduled-wakeups';
  const [wakeups, setWakeups] = useState<boolean | undefined>(() => {
    try {
      const value = localStorage.getItem(wakeupKey);
      return value === null ? undefined : value === 'enabled';
    } catch { return undefined; }
  });
  const [wakeupError, setWakeupError] = useState('');
  const wakeupQueue = useRef(Promise.resolve());
  const wakeupSupported = supportsScheduledWakeups();
  const wakeupCalendar = JSON.stringify(wakeups ? projectSchedules.filter(task => task.enabled
    && !projectActivity[task.folder]?.removed && !projectActivity[task.folder]?.archived
    && chats.some(candidate => candidate.id === task.chatId && candidate.folder === task.folder
      && !candidate.archived && !candidate.connection.chatOnly && candidate.skill?.kind !== 'agent'))
    .map(({ day, hour, minute }) => ({ day, hour, minute })) : []);
  useEffect(() => {
    if (!wakeupSupported || wakeups === undefined || loadingCatalog) return;
    let active = true;
    wakeupQueue.current = wakeupQueue.current.then(async () => {
      if (!active) return;
      try {
        await setScheduledWakeups(JSON.parse(wakeupCalendar));
        if (active) setWakeupError('');
      } catch (error) {
        if (active) setWakeupError(String(error));
      }
    });
    return () => { active = false; };
  }, [wakeupSupported, wakeups, wakeupCalendar, loadingCatalog]);

  function toggleScheduledWakeups() {
    try {
      localStorage.setItem(wakeupKey, wakeups ? 'disabled' : 'enabled');
      setWakeups(!wakeups);
    } catch {
      setWakeupError('Could not save the calendar wakeup setting.');
    }
  }

  const projectPlanning = useRef(new Map<string, { canceled: boolean }>());

  function saveSchedules(items: ProjectSchedule[]) {
    try {
      localStorage.setItem(scheduleStorageKey, JSON.stringify(items));
      scheduleRef.current = items;
      setProjectSchedules(items);
      return true;
    } catch {
      setStorageError(true);
      return false;
    }
  }

  function toggleSchedule(task: ProjectSchedule) {
    saveSchedules(scheduleRef.current.map(item => item.id === task.id ? {
      ...item, enabled: !item.enabled, next: nextSchedule(item), dispatch: undefined,
    } : item));
  }

  const [menuError, setMenuError] = useState('');
  const [projectError, setProjectError] = useState('');
  const [projectSettingsRequest, setProjectSettingsRequest] = useState<{ folder: string }>();
  const [projectAction,setProjectAction] = useState<{folder:string;action:"delete"}>();
  const [catalogProjectOpen, setCatalogProjectOpen] = useState<'hub'|'code'|false>(false);
  const [searchOpen, setSearchOpen] = useState(false);
  const [searchRevision, setSearchRevision] = useState(0);
  const searchTrigger = useRef<HTMLElement | null>(null);
  const searchMessage = useRef<HistoryAnchor | undefined>(undefined);
  const [chatAction, setChatAction] = useState<{ id: string; action: Exclude<Extract<ChatAction, string>, 'pin' | 'archive' | 'restore' | 'open-in-split' | 'rename' | 'branch'> } | null>(null);
  const [picking, setPicking] = useState(false);
  const [storageError, setStorageError] = useState(false);
  const [savedVisual, setSavedVisual] = useState<string>();
  const [artifactRevision, setArtifactRevision] = useState(0);
  const initialProject = initial.chats.find(item => item.id === initial.active)?.folder;
  const [view, setView] = useState<View>(() => initialProject && projectActivity[initialProject]?.rootChatId === initial.active
    && !projectActivity[initialProject]?.removed && !projectActivity[initialProject]?.archived ? 'projects' : 'session');
  const [selectedProject, setSelectedProject] = useState<string | undefined>(() => view === 'projects' ? initialProject ?? undefined : undefined);
  const [projectContextStart, setProjectContextStart] = useState<string>();
  const [selectedConnector, setSelectedConnector] = useState<string>();
  const [localPreview, setLocalPreview] = useState<{ file: Artifact; revision: string; focus: boolean; updates?: number; chatId?: string }>();
  const [restoredBrowser] = useState(() => {
    const chatId = liveBrowserAvailable() ? localStorage.getItem('annacode/open-browser') : null;
    return chatId ? { chatId, id: id() } : undefined;
  });
  const [previewTab, setPreviewTab] = useState<{ chatId: string; id: string; focus?: boolean } | undefined>(restoredBrowser);
  const [webTabs, setWebTabs] = useState<Record<string, LiveBrowserTab[]>>(() => restoredBrowser
    ? { [restoredBrowser.chatId]: [{ id: restoredBrowser.id, initialUrl: null, title: 'New tab' }] } : {});
  const [closedPageTabs, setClosedPageTabs] = useState<Set<string>>(() => new Set());
  const visibleSession = useRef<string | undefined>(undefined);
  const visibleSplitSession = useRef<string | undefined>(undefined);
  const [splitPair, setSplitPair] = useState<SplitPair | undefined>(readSplitPair);
  const [splitPickerFor, setSplitPickerFor] = useState<string>();
  const [devPreviewChat, setDevPreviewChat] = useState<string>();
  const visibleCodeSession = useRef<string | undefined>(undefined);
  const previewTrigger = useRef<HTMLElement | null>(null);
  const [sidebarHidden, setSidebarHidden] = useState(readSidebarPreference);
  const [navigation, setNavigation] = useState<{ back: Location[]; forward: Location[] }>({ back: [], forward: [] });
  const [showLatest, setShowLatest] = useState(false);
  const [showSplitLatest, setShowSplitLatest] = useState(false);
  const [exporting, setExporting] = useState(false);
  const [exportNotice, setExportNotice] = useState<{ chatId: string; error?: string }>();
  const [gitRequest, setGitRequest] = useState<{ initial: string; chatId: string; text: string }>();
  const [connectionRequest, setConnectionRequest] = useState<ConnectorRequest>();
  const [panel, setPanel] = useState<'settings' | null>(null);
  const [changes, setChanges] = useState<{ chatId: string; reviewId: string; panes: ProjectPane[] } | null>(() => {
    try {
      const value = JSON.parse(localStorage.getItem('annacode/open-project-panes') ?? 'null');
      if (value && typeof value.chatId === 'string' && Array.isArray(value.panes))
        return { chatId: value.chatId, reviewId: '', panes: value.panes.filter((pane: string) => ['files', 'git', 'terminal'].includes(pane)) };
    } catch { /* Start with closed project panes. */ }
    return null;
  });
  useEffect(() => {
    if (changes) localStorage.setItem('annacode/open-project-panes', JSON.stringify(changes));
    else localStorage.removeItem('annacode/open-project-panes');
  }, [changes]);
  const [contextVisible, setContextVisible] = useState(false);
  const [agentsVisible, setAgentsVisible] = useState(false);
  const [sideOpen, setSideOpen] = useState<string>();
  const [sideThreads, setSideThreads] = useState<Record<string, SideThread>>({});
  const sidePending = useRef(new Set<string>());
  const [fileRequest, setFileRequest] = useState<{ chatId: string; path: string; range?: SourceRange }>();
  const consumeFileRequest = useCallback((request: { path: string }) => {
    setFileRequest(current => current === request ? undefined : current);
  }, []);
  const [detached, setDetached] = useState<string>();
  const dockTransfer = useRef<string | undefined>(undefined);
  const changesTrigger = useRef<HTMLElement | null>(null);
  const [settingsTab, setSettingsTab] = useState<SettingsTab>('appearance');
  const [settingsRevision, setSettingsRevision] = useState(0);
  const [settingsSession, setSettingsSession] = useState<string>();
  const settingsTrigger = useRef<HTMLElement | null>(null);
  const [workspacePreferences, setWorkspacePreferences] = useState(initialWorkspacePreferences);
  const referenceHistory = useRef(workspacePreferences.referenceHistory);
  const systemReduced = useReducedMotion();
  const reduceMotion = workspacePreferences.motion === 'reduced' || systemReduced;
  const [composerPreferences, setComposerPreferences] = useState(readComposerPreferences);
  const requestOrder = useRef(new Map<string, number>());
  const creating = useRef(new Set<string>());
  const activeTurns = useRef(new Map<string, string>());
  const steerRequests = useRef(new Map<string, QueuedMessage>());
  const titleRequests = useRef(new Set<string>());
  const transcript = useRef<HTMLDivElement>(null);
  const splitTranscript = useRef<HTMLDivElement>(null);
  const splitFollowLatest = useRef(true);
  const lastSplitSession = useRef<string | undefined>(undefined);
  const followLatest = useRef(true);
  const scrollPositions = useRef(new Map<string, ReadingPosition>());
  const restorePosition = useRef<ReadingPosition | undefined>(undefined);
  const lastActive = useRef<Partial<Record<Mode, string>>>({});
  const incognito = privateChat !== null;
  const primaryChat = privateChat ?? chats.find(item => item.id === active) ?? chats[0];
  const splitChat = !incognito && view === 'session' && primaryChat.mode === 'code' && !primaryChat.archived && splitPair?.primary === primaryChat.id
    ? chats.find(item => item.id === splitPair.secondary && item.mode === 'code' && !item.archived) : undefined;
  const splitId = splitChat?.id;
  const [focusedPane, setFocusedPane] = useState<string | undefined>(() => changes?.chatId ?? devPreviewChat ?? previewTab?.chatId);
  const chat = splitChat && focusedPane === splitId ? splitChat : primaryChat;
  const sessionVisible = incognito || view === 'session';
  const inProjectConversation = !incognito && view === 'projects' && !!selectedProject
    && chat.folder === selectedProject && projectActivity[selectedProject]?.rootChatId === chat.id;
  const state = live[chat.id] ?? ready;
  const [parkedDock, setParkedDock] = useState<{ chatId: string; panes: ProjectPane[]; preview: boolean } | null>(null);
  const splitTabs = useRef(new Map<string, string>());
  function activatePane(target: Chat) {
    if (!splitChat || target.id === chat.id) return;
    if (previewTab?.chatId === chat.id) splitTabs.current.set(chat.id, previewTab.id);
    else splitTabs.current.delete(chat.id);
    const tab = splitTabs.current.get(target.id);
    setPreviewTab(tab ? { chatId: target.id, id: tab } : undefined);
    setFocusedPane(target.id);
    setParkedDock(hasProjectDock ? { chatId: chat.id, panes: projectPanes, preview: hasDevPreview } : null);
    setChanges(previous => previous?.chatId === chat.id ? { ...previous, chatId: target.id, reviewId: '' } : previous);
    setDevPreviewChat(current => current === chat.id ? target.id : current);
    setSideOpen(current => current === chat.id ? target.id : current);
  }
  const splitPickerPrimary = !incognito && view === 'session' && splitPickerFor === primaryChat.id ? primaryChat : undefined;
  const configuredChat = incognito ? chat : chats.find(item => item.id === settingsSession) ?? chat;
  const savedPreview = !chat.design && !incognito && (view === 'session' || inProjectConversation) ? chat.artifactPreview : undefined;
  const preview = (localPreview && (!localPreview.chatId || localPreview.chatId === chat.id) ? localPreview : undefined)
    ?? (savedPreview ? { file: savedPreview, revision: artifactPreviewKey(chat.id, savedPreview), focus: false } : undefined);
  const hasArtifactPreview = !incognito && !!preview;
  const canPreview = !incognito && !chat.archived && view === 'session' && chat.mode === 'code' && !!chat.folder;
  const hasDevPreview = canPreview && devPreviewChat === chat.id;
  const selectedTab = previewTab?.chatId === chat.id ? previewTab.id : undefined;
  const canBrowse = !incognito && view === 'session' && liveBrowserAvailable();
  const sessionWebTabs = webTabs[chat.id] ?? [];
  const activeWebTab = canBrowse ? sessionWebTabs.find(tab => tab.id === selectedTab) : undefined;
  const observedPages = chat.entries.filter(entry => entry.kind === 'browser-page');
  const browserPage = !incognito && view === 'session' ? observedPages.find(page => page.id === selectedTab) : undefined;
  const recentPages = observedPages.filter(page => !closedPageTabs.has(page.id)).slice(-12);
  if (browserPage && !recentPages.some(page => page.id === browserPage.id)) recentPages.unshift(browserPage);
  const browserOpen = !!(browserPage || activeWebTab);
  useEffect(() => {
    if (view !== 'session' || incognito) return;
    if (browserOpen && chat.mode === 'code') localStorage.setItem('annacode/open-browser', chat.id);
    else if (localStorage.getItem('annacode/open-browser') === chat.id) localStorage.removeItem('annacode/open-browser');
  }, [browserOpen, chat.id, chat.mode, incognito, view]);
  const devPreviewOpen = !browserOpen && hasDevPreview && (!hasArtifactPreview || selectedTab === 'live');
  const previewOpen = !browserOpen && !devPreviewOpen && hasArtifactPreview;
  const previewPanelOpen = previewOpen || devPreviewOpen || browserOpen;
  const changesOpen = (chat.mode === "code" || !previewPanelOpen) && !incognito && view === 'session' && !!chat.folder && changes?.chatId === chat.id;
  const restoreGit = changesOpen && changes?.panes.includes('git') && !changes.reviewId;
  useEffect(() => {
    if (restoreGit || (view === 'session' && chat.mode === 'code' && chat.folder)) {
      const refresh = () => void refreshDiff(chat.id, !restoreGit);
      refresh();
      window.addEventListener('focus', refresh);
      return () => window.removeEventListener('focus', refresh);
    }
  }, [restoreGit, view, chat.id, chat.mode, chat.folder, chat.worktree]);
  useEffect(() => {
    const other = splitId === chat.id ? primaryChat : splitChat;
    if (other?.folder) void refreshDiff(other.id, true);
  }, [splitId, splitChat?.folder, splitChat?.worktree]);
  const reviewChoices: ReviewChoice[] = changesOpen ? chat.entries.flatMap(entry => entry.kind === 'trace'
    ? entry.steps.flatMap(step => step.kind === 'subagent' && step.reviewId
      ? [{ id: step.reviewId, title: step.title }] : []) : []).reverse() : [];
  const selectedReview = reviewChoices.find(choice => choice.id === changes?.reviewId)?.id ?? '';
  const question = questions[chat.id];
  const recoveredQuestion: Entry | null = question && !chat.entries.some(entry => entry.id === question.id)
    ? { ...question, kind: 'decision' } : null;
  const empty = chat.entries.length === 0 && !recoveredQuestion;
  const codeGreeting = workspacePreferences.profileName.trim() ? "What’s next, " + workspacePreferences.profileName.trim() + '?' : 'What are we working on?';
  const attention: Partial<Record<Mode, ModeAttention>> = {};
  const waitingCode: { chat: Chat; wait: SessionWait }[] = [];
  for (const item of chats) {
    if (item.archived) continue;
    const wait = sessionWait(questions[item.id], live[item.id]);
    if (wait) {
      attention[item.mode] = 'waiting';
      if (item.mode === 'code') waitingCode.push({ chat: item, wait });
    } else if (item.unreadResult) attention[item.mode] ??= 'unread';
  }
  waitingCode.sort((a, b) => chatActivityAt(b.chat) - chatActivityAt(a.chat));
  const actionChat = chatAction && chats.find(item => item.id === chatAction.id);
  const catalogFolders = [...new Set([...knownProjects, ...chats.flatMap(item => item.folder ? [item.folder] : [])])];
  const groups = [...new Set(chats.flatMap(item => item.group ? [item.group] : []))].sort((a, b) => a.localeCompare(b));
  const projects = catalogFolders.filter(folder => !projectActivity[folder]?.removed && !projectActivity[folder]?.archived);
  function renameProject(folder: string, name: string) {
    setProjectActivity(items => ({ ...items, [folder]: { ...items[folder], name } }));
  }
  const chatMenu = { projects, groups, activity: projectActivity, renameProject,
    renameChat: (id: string, title: string) => updateChat(id, { title, renamed: true, titlePending: false }) };
  function manageProject(folder:string, action:ProjectAction) {
    if (action === 'pin') { pinProject(folder); return; }
    if (action === 'edit') { setProjectSettingsRequest({ folder }); openProject(folder); return; }
    if (action === 'delete') { setProjectAction({folder,action}); return; }
    setProjectActivity(items => ({...items, [folder]: {...items[folder], archived:action === 'archive'}}));
    if (action === 'archive' && selectedProject === folder) navigate('projects');
  }
  const historyLocation = { chatId: primaryChat.id, view, project: selectedProject, connector: selectedConnector };
  const exists = (location: Location) => chats.some(item => item.id === location.chatId);
  const canBack = navigation.back.some(exists);
  const canForward = navigation.forward.some(exists);
  const firstAudit = workspacePreferences.codeAudit === undefined
    ? chats.reduce<Extract<Entry, { kind: 'code-audit'; status: 'complete' }> | undefined>((first, item) => {
        for (const entry of item.entries) {
          if (entry.kind === 'code-audit' && entry.status === 'complete' && (!first || entry.at < first.at)) first = entry;
        }
        return first;
      }, undefined) : undefined;
  const canExport = !incognito && (chat.entries.some(entry => entry.kind === 'agent' || entry.kind === 'agent-message' || entry.kind === 'chat-card' || entry.kind === 'task-start' || entry.kind === 'user' || entry.kind === 'decision') || !!recoveredQuestion);

  useLayoutEffect(() => {
    visibleSession.current = !incognito && (view === 'session' || inProjectConversation) ? chat.id : undefined;
    visibleSplitSession.current = splitChat && (chat.id === splitId ? primaryChat.id : splitId);
    visibleCodeSession.current = canPreview ? chat.id : undefined;
  }, [canPreview, chat.id, incognito, inProjectConversation, splitId, view]);

  useEffect(() => {
    try {
      if (splitPair) localStorage.setItem(splitPairKey, JSON.stringify(splitPair));
      else localStorage.removeItem(splitPairKey);
    } catch { /* The active split works without local storage. */ }
  }, [splitPair]);

  useEffect(() => {
    if (incognito || view !== 'session' || !(primaryChat.unreadResult || splitChat?.unreadResult)) return;
    setChats(items => items.map(item => item.unreadResult && (item.id === primaryChat.id || item.id === splitId)
      ? { ...item, unreadResult: undefined } : item));
  }, [chat.id, chat.unreadResult, incognito, splitChat?.unreadResult, splitId, view]);

  useEffect(() => {
    if (theme !== 'system') return;
    const sync = () => applyTheme(theme);
    systemTheme.addEventListener('change', sync);
    return () => systemTheme.removeEventListener('change', sync);
  }, [theme]);

  const backgroundVersions = useRef(new Map<string, string>());
  const awaitingStorage = useRef(new Map<string, string>());
  const reconnect = useEffectEvent(async () => {
    const jobs = await backgroundUpdates();
    for (const job of jobs ?? []) {
      const version = job.events.length + ':' + job.done;
      if (backgroundVersions.current.get(job.id) === version) continue;
      backgroundVersions.current.set(job.id, version);
      if (job.done) {
        awaitingStorage.current.set(job.session, job.id);
        if (activeTurns.current.get(job.session) === job.id) activeTurns.current.delete(job.session);
        if (job.question) setQuestions(items => ({ ...items, [job.session]: job.question }));
      } else {
        activeTurns.current.set(job.session, job.id);
      }
      updateLive(job.session, { running: !job.done, status: job.done ? 'Ready' : 'Working in background' });
      setChats(items => items.map(item => item.id === job.session
        ? applyBackground(item, job, isSessionVisible(job.session)) : item));
    }
    for (const id of backgroundVersions.current.keys()) {
      if (!jobs?.some(job => job.id === id)) backgroundVersions.current.delete(id);
    }
  });
  useEffect(() => {
    let current = true;
    let timer: number;
    async function poll() {
      try { await reconnect(); } catch (error) { if (current && liveBrowserAvailable()) setMenuError(String(error)); }
      finally { if (current) timer = window.setTimeout(poll, 1000); }
    }
    const firstPoll = isTauri() ? poll() : Promise.resolve();
    sessionCatalog().then(({ projects, deleted, questions, worktrees, archived }) => {
      if (!current) return;
      setKnownProjects(items => [...new Set([...items, ...projects])]);
      setQuestions(items => ({ ...questions, ...items }));
      if (worktrees || archived) {
        const archiveIds = archived && new Set(archived);
        setChats(items => items.map(item => {
          const worktree = worktrees ? worktrees[item.id] : item.worktree;
          const isArchived = archiveIds ? archiveIds.has(item.id) : !!item.archived;
          return item.worktree === worktree && !!item.archived === isArchived
            ? item : { ...item, worktree, archived: isArchived || undefined };
        }));
      }
      if (!deleted.length) return;
      const removed = new Set(deleted);
      if (!initial.chats.some(item => removed.has(item.id))) return;
      const former = initial.chats.find(item => item.id === initial.active);
      const replacement = newChat(former);
      const currentChats = initial.chats.filter(item => !removed.has(item.id));
      const next = currentChats.find(item => item.mode === former?.mode) ?? currentChats[0] ?? replacement;
      setChats(items => {
        const kept = items.filter(item => !removed.has(item.id));
        return kept.length ? kept : [replacement];
      });
      setActive(id => removed.has(id) ? next.id : id);
    }).catch(() => undefined).finally(async () => { await firstPoll; if (current) setLoadingCatalog(false); });
    return () => { current = false; window.clearTimeout(timer); };
  }, [initial]);

  useEffect(() => {
    async function save() {
      try {
        await storeChats(chats, active);
        for (const [session, turn] of awaitingStorage.current) {
          if (!chats.find(c => c.id === session)?.entries.some(e => e.kind === 'trace' && e.id === 'background-' + turn && e.outcome !== 'running' && e.outcome !== 'interrupted')) continue;
          void acknowledgeBackground(session, turn).then(() => {
            if (awaitingStorage.current.get(session) === turn) awaitingStorage.current.delete(session);
          }).catch(() => backgroundVersions.current.delete(turn));
        }
        setStorageError(false);
      } catch {
        setStorageError(true);
      }
    }
    if (awaitingStorage.current.size) save();
    const timer = window.setTimeout(save, 250);
    window.addEventListener('pagehide', save);
    return () => {
      window.clearTimeout(timer);
      window.removeEventListener('pagehide', save);
    };
  }, [chats, active]);

  useLayoutEffect(() => {
    latestChats.current = chats;
  }, [chats]);

  useLayoutEffect(() => {
    const element = transcript.current;
    if (!element) return;
    if (messageJump && messageJump.chatId === primaryChat.id && (view === 'session' || inProjectConversation)) {
      const selector = '[data-message-id="' + CSS.escape(messageJump.messageId) + '"]';
      const message = element.querySelector<HTMLElement>(selector)
        ?? element.closest('.session')?.querySelector<HTMLElement>('.composer-decision' + selector);
      if (message) {
        message.scrollIntoView({ block: 'center' });
        message.focus({ preventScroll: true });
        restorePosition.current = undefined;
      }
      setMessageJump(undefined);
    } else if (restorePosition.current !== undefined) {
      element.scrollTop = restorePosition.current.top;
      restorePosition.current = undefined;
    } else if (followLatest.current) {
      element.scrollTop = element.scrollHeight;
    }
    const above = isAboveLatest(element);
    followLatest.current = !above;
    setShowLatest(above);
  }, [primaryChat.id, primaryChat.entries, primaryChat.queued, questions[primaryChat.id], view, inProjectConversation, sidebarHidden, messageJump]);

  // The Design render check resizes the transcript after the reply has
  // settled. Keep the final suggestions visible unless the reader scrolled up.
  useLayoutEffect(() => {
    const element = transcript.current;
    if (!primaryChat.design || !element) return;
    const observer = new ResizeObserver(() => {
      if (followLatest.current) element.scrollTop = element.scrollHeight;
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [primaryChat.id, primaryChat.design, view]);

  const splitQuestion = splitId ? questions[splitId] : undefined;
  useLayoutEffect(() => {
    const element = splitTranscript.current;
    if (!element || !splitId) { lastSplitSession.current = undefined; return; }
    if (lastSplitSession.current !== splitId) {
      lastSplitSession.current = splitId;
      const previous = scrollPositions.current.get(splitId);
      splitFollowLatest.current = previous === undefined;
      if (previous !== undefined) element.scrollTop = previous.top;
    }
    if (messageJump?.chatId === splitId) {
      const selector = '[data-message-id="' + CSS.escape(messageJump.messageId) + '"]';
      const message = element.querySelector<HTMLElement>(selector)
        ?? element.closest('.session')?.querySelector<HTMLElement>('.composer-decision' + selector);
      message?.scrollIntoView({ block: 'center' });
      message?.focus({ preventScroll: true });
      setMessageJump(undefined);
    } else if (splitFollowLatest.current) element.scrollTop = element.scrollHeight;
    splitFollowLatest.current = !isAboveLatest(element);
    setShowSplitLatest(!splitFollowLatest.current);
  }, [splitId, splitChat?.entries, splitChat?.queued, splitQuestion, messageJump]);

  useEffect(() => {
    try { localStorage.setItem(projectActivityKey, JSON.stringify(projectActivity)); } catch { /* Optional preference. */ }
  }, [projectActivity]);

  const canSideChat = !incognito && view === 'session' && chat.mode === 'code' && chat.entries.some(entry => entry.kind === 'user');
  const sideChatOpen = canSideChat && sideOpen === chat.id;
  function toggleSideChat() { setSideOpen(value => value === chat.id ? undefined : chat.id); }
  function updateSideThread(chatId: string, change: (thread: SideThread) => SideThread) {
    setSideThreads(threads => ({ ...threads, [chatId]: change(threads[chatId] ?? emptySideThread) }));
  }
  async function askSideQuestion() {
    const chatId = chat.id;
    const thread = sideThreads[chatId] ?? emptySideThread;
    const question = thread.draft.trim();
    if (!canSideChat || !question || sidePending.current.has(chatId)) return;
    const anchoredQuestion = (text: string, anchor?: SideThread['anchor']) => anchor
      ? `Selected message (${anchor.role}):\n> ${anchor.text.replaceAll('\n', '\n> ')}\n\n${text}` : text;
    const requestQuestion = anchoredQuestion(question, thread.anchor);
    if (new TextEncoder().encode(requestQuestion).length > 8000) {
      updateSideThread(chatId, current => ({ ...current, error: 'Shorten the side question to 8 KiB.' }));
      return;
    }
    const previous = [];
    let remaining = 16000;
    const encoder = new TextEncoder();
    for (const exchange of thread.exchanges.slice(-8).reverse()) {
      const previousQuestion = anchoredQuestion(exchange.question, exchange.anchor);
      remaining -= encoder.encode(previousQuestion + exchange.answer).length;
      if (remaining < 0) break;
      previous.unshift({ question: previousQuestion, answer: exchange.answer });
    }
    sidePending.current.add(chatId);
    updateSideThread(chatId, current => ({ ...current, draft: '', pending: question, error: undefined }));
    try {
      const answer = await invoke<string>('ask_code_side_chat', {
        sessionId: chatId, connection: modelConnection(chat), question: requestQuestion, previous,
      });
      updateSideThread(chatId, current => ({ ...current, pending: undefined, anchor: current.anchor === thread.anchor ? undefined : current.anchor, exchanges: [...current.exchanges, { question, answer, anchor: thread.anchor }] }));
    } catch (reason) {
      updateSideThread(chatId, current => ({ ...current, draft: current.draft || question, pending: undefined, error: String(reason) }));
    } finally { sidePending.current.delete(chatId); }
  }
  const shortcutsAvailable = !panel && !chatAction && !catalogProjectOpen && !splitPickerFor && (view !== 'session' || !state.permission);
  const searchAvailable = shortcutsAvailable && !incognito;

  const openSearch = useCallback((trigger?: HTMLElement) => {
    const origin = trigger ?? document.activeElement;
    searchTrigger.current = origin instanceof HTMLElement ? origin : null;
    setSearchRevision(revision => revision + 1);
    setSearchOpen(true);
  }, []);

  const handleShortcut = useEffectEvent((event: KeyboardEvent) => {
    if ((!event.metaKey && !event.ctrlKey) || event.altKey || event.repeat || event.isComposing) return;
    const key = event.key.toLowerCase();
    if ((key === ';' || event.code === 'Semicolon') && !event.shiftKey && shortcutsAvailable && !searchOpen && canSideChat) {
      event.preventDefault(); toggleSideChat(); return;
    }
    if ((key === ',' || key === '/') && !event.shiftKey && (shortcutsAvailable || panel === 'settings') && !searchOpen) {
      event.preventDefault();
      if (panel === 'settings') setSettingsTab(key === ',' ? 'appearance' : 'shortcuts');
      else openSettings(key === ',' ? 'appearance' : 'shortcuts');
      return;
    }
    if (!shortcutsAvailable) return;
    if (!searchOpen && !event.shiftKey && (key === 'f' || event.code === 'KeyF')
      && !document.querySelector('[role="dialog"], [role="menu"], [role="listbox"]')) {
      const field = document.querySelector<HTMLInputElement>('.collection-search input');
      if (field) {
        event.preventDefault();
        field.focus();
        field.select();
        return;
      }
    }
    if (!searchOpen && !incognito && view === 'session' && chat.mode === 'code' && chat.folder
      && !document.querySelector('[role="dialog"][data-state="open"], [role="menu"][data-state="open"]')) {
      if (event.shiftKey && key === 'd') {
        event.preventDefault();
        animatePanels(() => toggleProjectPane('git'));
        return;
      }
      if (event.shiftKey && key === 'p' && canPreview) {
        event.preventDefault();
        toggleDevPreview();
        return;
      }
      if (event.ctrlKey && !event.metaKey && !event.shiftKey && event.code === 'Backquote' && !chat.archived) {
        event.preventDefault();
        animatePanels(() => toggleProjectPane('terminal'));
        return;
      }
    }
    if (key === 'i' && event.shiftKey && !searchOpen) {
      event.preventDefault();
      if (incognito) leaveIncognito();
      else void enterIncognito();
    } else if (key === 'n' && !event.shiftKey && !incognito && !searchOpen) {
      event.preventDefault();
      void createChat();
    } else if (key === 'k' && !event.shiftKey && searchAvailable) {
      event.preventDefault();
      if (searchOpen) setSearchOpen(false);
      else openSearch();
    }
  });

  useEffect(() => {
    const shortcut = (event: KeyboardEvent) => handleShortcut(event);
    window.addEventListener('keydown', shortcut);
    return () => window.removeEventListener('keydown', shortcut);
  }, []);

  useEffect(() => {
    if (!searchAvailable) setSearchOpen(false);
  }, [searchAvailable]);

  function returnSearchFocus(navigating: boolean) {
    const targetMessage = searchMessage.current;
    searchMessage.current = undefined;
    if (navigating && targetMessage) {
      setMessageJump({ ...targetMessage });
      return;
    }
    if (document.querySelector('[role="dialog"][data-state="open"]')) return;
    const trigger = searchTrigger.current;
    if (!navigating && trigger?.isConnected && trigger !== document.body && !trigger.closest('[hidden]')) trigger.focus();
    else {
      const target = document.querySelector<HTMLElement>('.session[data-empty] textarea')
        ?? document.querySelector<HTMLElement>('.workspace-toolbar button[aria-controls="workspace-sidebar"]');
      target?.focus({ preventScroll: true });
    }
  }

  function markProjectOpened(folder: string) {
    const openedAt = Date.now();
    setProjectActivity(items => ({ ...items, [folder]: { ...items[folder], openedAt } }));
  }

  function pinProject(folder: string) {
    setProjectActivity(items => ({ ...items, [folder]: { ...items[folder], pinned: !items[folder]?.pinned } }));
  }

  function openSettings(tab: SettingsTab, trigger?: HTMLElement, sessionId = chat.id) {
    settingsTrigger.current = trigger ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
    setSettingsTab(tab);
    setSettingsSession(sessionId);
    setSettingsRevision(revision => revision + 1);
    setPanel('settings');
  }

  useEffect(() => {
    function syncPreferences(event: StorageEvent) {
      if (event.key !== preferencesKey && event.key !== null) return;
      const next = readWorkspacePreferences();
      referenceHistory.current = next.referenceHistory;
      setWorkspacePreferences(next);
      applyWorkspaceAppearance(next);
    }
    window.addEventListener('storage', syncPreferences);
    return () => window.removeEventListener('storage', syncPreferences);
  }, []);

  function updateWorkspacePreferences(updates: Partial<WorkspacePreferences>) {
    if (updates.referenceHistory !== undefined) referenceHistory.current = updates.referenceHistory;
    const next = { ...readWorkspacePreferences(), ...updates };
    try { storeWorkspacePreferences(next); } catch { setStorageError(true); }
    setWorkspacePreferences(next);
  }

  useLayoutEffect(() => {
    applyWorkspaceAppearance(workspacePreferences);

  }, [workspacePreferences]);

  function changeAppearance(next: ThemePreference, trigger: HTMLElement) {
    setTheme(next);
    revealTheme(next, trigger);
    try { localStorage.setItem(themeKey, next); } catch { /* Optional preference. */ }
  }

  async function enterIncognito() {
    if (openingPrivate.current || privateId.current) return;
    const next = newChat(chat, 'chat');
    setPrivateError('');
    openingPrivate.current = true;
    try {
      await openIncognito(next.id);
      privateReturnPosition.current = !followLatest.current && transcript.current ? readingPosition(transcript.current) : undefined;
      restorePosition.current = undefined;
      followLatest.current = true;
      privateId.current = next.id;
      setPrivateChat({ ...next, title: 'Incognito chat' });
    } catch (error) {
      setPrivateError(error instanceof Error ? error.message : String(error));
    } finally {
      openingPrivate.current = false;
    }
  }

  function leaveIncognito() {
    const closed = privateId.current;
    if (!closed) return;
    privateId.current = null;
    restorePosition.current = privateReturnPosition.current;
    followLatest.current = restorePosition.current === undefined;
    setPanel(null);
    setPrivateChat(null);
    setLive(items => {
      const remaining = { ...items };
      delete remaining[closed];
      return remaining;
    });
    void closeIncognito(closed).catch(error => setPrivateError(String(error)));
  }

  function animatePanels(change: () => void) {
    if (reduceMotion || !document.startViewTransition || !CSS.supports('selector(:active-view-transition-type(workspace-panels))')) {
      change();
      return;
    }
    const transition = document.startViewTransition({ update: () => flushSync(change), types: ['workspace-panels'] });
    void transition.ready.catch(() => undefined);
  }

  function toggleSidebar() {
    const hidden = !sidebarHidden;
    animatePanels(() => setSidebarHidden(hidden));
    try { localStorage.setItem(sidebarKey, String(hidden)); } catch { /* Optional preference. */ }
  }

  function updateChat(chatId: string, updates: Partial<Chat> | ((item: Chat) => Partial<Chat>)) {
    const update = (item: Chat) => ({ ...item, ...(typeof updates === 'function' ? updates(item) : updates) });
    if (chatId === privateId.current) setPrivateChat(item => item ? update(item) : null);
    else setChats(items => items.map(item => item.id === chatId ? update(item) : item));
  }

  function updateLive(chatId: string, updates: Partial<LiveChat>) {
    setLive(items => ({ ...items, [chatId]: { ...(items[chatId] ?? ready), ...updates } }));
  }

  function append(chatId: string, entry: Entry) {
    updateChat(chatId, item => ({ entries: [...item.entries, entry] }));
  }

  function isSessionVisible(chatId: string) {
    return visibleSession.current === chatId || visibleSplitSession.current === chatId;
  }

  function focusSessionInput(chatId: string) {
    requestAnimationFrame(() => {
      document.querySelector<HTMLElement>(`[data-session-pane="${CSS.escape(chatId)}"] textarea[aria-label="Task"]`)?.focus({ preventScroll: true });
    });
  }

  const [dragSession, setDragSession] = useState<string>();
  const [dropRevision, setDropRevision] = useState(0);
  function openSplit(secondary: string) {
    const chat = primaryChat;
    if (incognito || view !== 'session' || chat.mode !== 'code' || chat.archived || chat.id === secondary
      || !chats.some(item => item.id === secondary && item.mode === 'code' && !item.archived)) return;
    activatePane(primaryChat);
    setFocusedPane(undefined);
    setSplitPair({ primary: chat.id, secondary });
    setSplitPickerFor(undefined);
    focusSessionInput(secondary);
  }

  function closeSplit(keep: Chat) {
    setSplitPair(undefined);
    activatePane(keep);
    setFocusedPane(undefined);
    setParkedDock(null);
    if (keep.id !== primaryChat.id) {
      // The surviving pane remounts in the primary slot. Carry its history boundary with its offset.
      const current = transcript.current;
      if (current && !followLatest.current) scrollPositions.current.set(primaryChat.id, readingPosition(current));
      else scrollPositions.current.delete(primaryChat.id);
      const next = splitTranscript.current;
      restorePosition.current = next && isAboveLatest(next) ? readingPosition(next) : undefined;
      followLatest.current = restorePosition.current === undefined;
      setActive(keep.id);
    }
    focusSessionInput(keep.id);
  }

  function showLocation(location: Location) {
    setFocusedPane(undefined);
    setParkedDock(null);
    splitTabs.current.clear();
    const chat = primaryChat;
    if (view === 'session' && transcript.current) {
      if (followLatest.current) scrollPositions.current.delete(chat.id);
      else scrollPositions.current.set(chat.id, readingPosition(transcript.current));
    }
    restorePosition.current = location.view === 'session' ? scrollPositions.current.get(location.chatId) : undefined;
    followLatest.current = restorePosition.current === undefined;
    setPanel(null);
    setSplitPickerFor(undefined);
    setLocalPreview(undefined);
    setPreviewTab(undefined);
    previewTrigger.current = null;
    setSelectedProject(location.project);
    setSelectedConnector(location.connector);
    setHistorySource(undefined);
    setView(location.view);
    setActive(location.chatId);
  }

  function navigate(view: View, chatId = chat.id, project?: string, connector?: string) {
    if (view === historyLocation.view && chatId === historyLocation.chatId
      && project === selectedProject && connector === selectedConnector) return;
    setNavigation(history => ({ back: [...history.back, historyLocation].slice(-50), forward: [] }));
    showLocation({ view, chatId, project, connector });
  }

  function traverseHistory(direction: -1 | 1) {
    const back = navigation.back.filter(exists);
    const forward = navigation.forward.filter(exists);
    const location = (direction === -1 ? back : forward).pop();
    if (!location) return;
    (direction === -1 ? forward : back).push(historyLocation);
    const targetChat = chats.find(item => item.id === location.chatId);
    if (targetChat) lastActive.current[targetChat.mode] = targetChat.id;
    setNavigation({ back, forward });
    showLocation(location);
  }

  function select(chatId: string, mode: Mode) {
    lastActive.current[mode] = chatId;
    const folder = chats.find(item => item.id === chatId)?.folder;
    if (folder && projectActivity[folder]?.rootChatId === chatId && !projectActivity[folder]?.removed) {
      navigate('projects', chatId, folder);
    } else navigate('session', chatId);
  }

  function openHistoryMessage(anchor: HistoryAnchor) {
    const target = chats.find(item => item.id === anchor.chatId);
    if (incognito || !target) return false;
    const source = findHistorySource(target, anchor.messageId);
    if (!source) return false;
    if (splitChat && (target.id === splitId || target.id === primaryChat.id)) activatePane(target);
    else select(target.id, target.mode);
    setHistorySource(source);
    setMessageJump(anchor);
    return true;
  }

  async function createChat(mode: Mode = chat.mode, project?: string, draft = '', design = false, output?: OutputChoice, addIfMissing = false, studio?: {title:string;data:Parameters<typeof initDesign>[1]}) {
    if (!draft && !studio) {
      const reusable = [chat, ...latestChats.current].find(item =>
        item.mode === mode && (item.folder === (project ?? null) || (!project && item.id === chat.id)) && !!item.design === design && item.output === output &&
        (!output || !item.connection.chatOnly) &&
        !item.archived && !item.entries.length && !item.prompt && !item.attachments?.length &&
        !item.queued?.length && !item.worktree && !item.renamed && !item.pinned &&
        !item.skill && !item.group && !item.diffComments?.length && !creating.current.has(item.id) &&
        !live[item.id]?.running && !questions[item.id] && item.id !== privateId.current);
      if (reusable) { select(reusable.id, mode); return; }
    }
    const next = { ...newChat(chat, mode), prompt: draft, design, output, ...(studio ? {title:studio.title, renamed:true} : {}) };
    if (studio) initDesign(next.id,studio.data);
    if (project) creating.current.add(next.id);
    setChats(items => [next, ...items]);
    select(next.id, mode);
    if (!project) return;
    try {
      const folder = await openProjectSession(next.id, project, addIfMissing);
      if (folder) {
        if (addIfMissing) setKnownProjects(items => items.includes(folder) ? items : [...items, folder]);
        updateChat(next.id, item => ({ folder: item.folder ?? folder }));
        setProjectActivity(items => ({...items,[folder]:{...items[folder],archived:false,removed:false,openedAt:Date.now()}}));
      }
    } catch (error) {
      append(next.id, { id: id(), kind: 'error', text: String(error) });
    } finally {
      creating.current.delete(next.id);
      updateChat(next.id, {});
    }
  }

  function switchMode(mode: Mode) {
    if (mode === chat.mode) { navigate('session'); return; }
    lastActive.current[chat.mode] = chat.id;
    const candidates = chats.filter(item => item.mode === mode && !item.archived);
    const target = candidates.find(item => item.id === lastActive.current[mode]) ?? candidates[0];
    if (target) select(target.id, mode);
    else void createChat(mode);
  }

  function openProject(folder: string) {
    markProjectOpened(folder);
    const root = chats.find(item => item.id === projectActivity[folder]?.rootChatId && item.folder === folder && !item.archived);
    if (root) lastActive.current.code = root.id;
    navigate('projects', root?.id ?? chat.id, folder);
  }

  async function createProjectThreads(folder: string, drafts: string[], coordinator?: Chat): Promise<Chat[]> {
    const created: Chat[] = [];
    for (const draft of drafts) {
      const next = newChat(coordinator ?? chat, 'code');
      const model = projectActivity[folder]?.threadModel;
      try {
        const confirmed = await openProjectSession(next.id, folder);
        if (!confirmed) throw new Error('Project folder was not available.');
        created.push({
          ...next, ...(model ? selectComposerModel(next, model) : {}), folder: confirmed, prompt: coordinator ? '' : draft,
          ...(coordinator ? { plan: coordinator.plan, queued: [{ id: id(), text: draft }] } : {}),
          ...(draft ? { title: Array.from(draft.split('\n')[0]).slice(0, 80).join(''), renamed: true } : {}),
        });
      } catch (error) {
        setMenuError(String(error));
        break;
      }
    }
    if (created.length) setChats(items => [...created, ...items]);
    return created;
  }

  function artifactPreviewKey(chatId: string, file: Artifact) {
    return JSON.stringify([chatId, file.project, file.path]);
  }

  function showChatArtifact(chatId: string, file: Artifact, focus: boolean) {
    const key = artifactPreviewKey(chatId, file);
    updateChat(chatId, { artifactPreview: file });
    setLocalPreview(current => ({
      file, chatId, revision: key, focus,
      updates: current?.revision === key ? (current.updates ?? 0) + 1 : 1,
    }));
  }

  function previewFile(file: Artifact, remember = view === 'session' || inProjectConversation) {
    if (!previewOpen) previewTrigger.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    if (chat.mode !== "code") setChanges(null);
    setPreviewTab(undefined);
    if (!incognito && remember) showChatArtifact(chat.id, file, true);
    else setLocalPreview({ file, revision: id(), focus: true });
  }

  function dismissArtifactPreview() {
    setLocalPreview(undefined);
    if (savedPreview && (!localPreview || localPreview.chatId === chat.id)) {
      updateChat(chat.id, { artifactPreview: undefined });
    }
  }

  function closePreview() {
    dismissArtifactPreview();
    const trigger = previewTrigger.current;
    previewTrigger.current = null;
    if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    else if (canPreview && devPreviewChat === chat.id) {
      document.querySelector<HTMLElement>('.workspace-toolbar [aria-label="Workspace panels"]')?.focus({ preventScroll: true });
    }
  }

  function addBrowserTab(url?: string) {
    if (!canBrowse) return;
    if (sessionWebTabs.length >= 12) {
      setMenuError('Close a browser tab before opening another.');
      return;
    }
    const tab = { id: id(), initialUrl: url ?? null, title: url ? new URL(url).hostname : 'New tab' };
    setWebTabs(previous => ({ ...previous, [chat.id]: [...(previous[chat.id] ?? []), tab] }));
    setPreviewTab({ chatId: chat.id, id: tab.id, focus: !url });
  }

  function closeBrowserTab(tabId: string) {
    const index = sessionWebTabs.findIndex(tab => tab.id === tabId);
    if (index < 0) {
      setClosedPageTabs(previous => new Set(previous).add(tabId));
      if (selectedTab === tabId) {
        const next = recentPages.find(page => page.id !== tabId) ?? sessionWebTabs.at(-1);
        setPreviewTab(next ? { chatId: chat.id, id: next.id } : undefined);
      }
      return;
    }
    const tabs = sessionWebTabs.filter(tab => tab.id !== tabId);
    setWebTabs(previous => ({ ...previous, [chat.id]: tabs }));
    if (selectedTab === tabId) {
      const next = tabs[Math.min(index, tabs.length - 1)] ?? recentPages.at(-1);
      setPreviewTab(next ? { chatId: chat.id, id: next.id } : undefined);
      if (!next) window.requestAnimationFrame(() => document.querySelector<HTMLElement>('.workspace-toolbar [aria-label="Workspace panels"], .workspace-toolbar [aria-label="Browser"]')?.focus());
    }
    void actOnBrowser(tabId, { type: 'close' }).catch(problem => setMenuError(String(problem)));
  }

  function toggleBrowser() {
    if (browserOpen) {
      setPreviewTab(undefined);
      return;
    }
    const recent = sessionWebTabs.at(-1);
    if (recent) setPreviewTab({ chatId: chat.id, id: recent.id });
    else addBrowserTab();
  }

  function updateBrowserTab(tabId: string, status: LiveBrowserStatus) {
    if (!status.url) return;
    const title = status.title?.trim() || new URL(status.url).hostname;
    setWebTabs(previous => {
      const tabs = previous[chat.id];
      const tab = tabs?.find(item => item.id === tabId);
      if (!tab || tab.title === title && tab.currentUrl === status.url) return previous;
      return { ...previous, [chat.id]: tabs.map(item => item.id === tabId
        ? { ...item, title, currentUrl: status.url ?? undefined } : item) };
    });
  }

  function refineDesign(file: Artifact) {
    const path = file.project.startsWith('chat:') ? file.path : '.agent-harness/artifacts/' + file.path;
    const app = file.project.startsWith('chat:') && file.path.endsWith('.webapp.html');
    const draft = app
      ? 'Update the app ' + JSON.stringify(path.slice(0, -'.webapp.html'.length)) + ' in place.\n\n'
      : 'Refine the prototype in ' + JSON.stringify(path) + '.\n\n';
    const matches = (item: Chat) => item.entries.some(entry => entry.kind === 'artifact'
      && entry.file.project === file.project && entry.file.path === file.path);
    const source = matches(chat) ? chat : chats.find(matches);
    if (!source) {
      if (!file.project.startsWith('chat:')) void createChat('chat', file.project, draft, true);
      return;
    }
    updateChat(source.id, item => ({ prompt: item.prompt || draft }));
    if (source.id === chat.id && view === 'session') {
      if (app) focusSessionInput(source.id);
      else closePreview();
    } else select(source.id, source.mode);
  }

  function handoffDesign(file: Artifact, defaults: Record<string, string>) {
    const path = '.agent-harness/artifacts/' + file.path;
    const variables = Object.keys(defaults).length ? '\nUse these selected CSS variables as defaults: ' + JSON.stringify(defaults) + '.' : '';
    void createChat('code', file.project, 'Implement the design in ' + JSON.stringify(path)
      + ' as a working interface in this project. Read the prototype and its relevant assets, preserve its design intent, and verify desktop and mobile layouts.' + variables);
  }

  async function changeCodeArchive(target: Chat, archived: boolean) {
    if (picking || target.mode !== 'code' || !!target.archived === archived) return;
    if (activeTurns.current.has(target.id) || creating.current.has(target.id)) {
      setMenuError('Wait for the current operation to finish before archiving this Code session.');
      return;
    }
    setPicking(true);
    try {
      await setCodeSessionArchived(target.id, archived);
      updateChat(target.id, item => ({ archived: archived || undefined, queuePaused: !!item.queued?.length }));
      if (!archived) {
        select(target.id, target.mode);
      } else if (visibleSession.current === target.id) {
        const next = chats.find(item => item.id !== target.id && item.mode === 'code' && !item.archived);
        if (next) select(next.id, next.mode);
        else void createChat('code');
      }
    } catch (error) {
      setMenuError(String(error));
    } finally {
      setPicking(false);
    }
  }

  function chatMenuAction(chatId: string, action: ChatAction) {
    setMenuError('');
    if (action === 'branch') {
      const source = chats.find(item => item.id === chatId && item.mode === 'code' && !item.archived);
      if (!source || incognito || workspaceHasTurn(source)) return;
      const branch: Chat = {
        ...newChat(source, 'code'),
        title: source.title + ' · Branch',
        renamed: true,
        entries: source.entries,
        folder: source.folder,
        worktree: source.worktree,
        recentModels: source.recentModels,
      };
      void invoke<void>('branch_code_session', { source: source.id, branch: branch.id }).then(() => {
        setChats(items => [branch, ...items]);
        select(branch.id, 'code');
      }).catch(error => setMenuError(String(error)));
      return;
    }
    if (action === 'open-in-split') {
      const target = chats.find(item => item.id === chatId && item.mode === 'code' && !item.archived);
      if (!target || incognito) return;
      if (view === 'session' && chat.mode === 'code' && !chat.archived && target.id !== chat.id) openSplit(target.id);
      else { select(target.id, target.mode); setSplitPickerFor(target.id); }
      return;
    }
    if (action === 'archive' || action === 'restore') {
      const target = chats.find(item => item.id === chatId);
      if (target) void changeCodeArchive(target, action === 'archive');
      return;
    }
    if (typeof action === 'object') {
      if (action.kind === 'group') updateChat(chatId, { group: action.name });
      else {
        const target = chats.find(item => item.id === chatId);
        if (target) void assignProject(target, { kind: 'existing', folder: action.folder }).catch(error => setMenuError(String(error)));
      }
      return;
    }
    if (action === 'pin') {
      updateChat(chatId, item => ({ pinned: !item.pinned }));
      return;
    }
    if (action === 'rename') return;
    setPanel(null);
    setChatAction({ id: chatId, action });
  }

  async function confirmChatAction() {
    if (!chatAction || !actionChat || chatAction.action !== 'delete') return;
    const removed = actionChat.id;
    if (activeTurns.current.has(removed) || creating.current.has(removed) || picking) {
      throw new Error('Wait for the current operation to finish before deleting this conversation.');
    }
    await deleteSession(removed);
    const remaining = latestChats.current.filter(item => item.id !== removed);
    if (active === removed) {
      let next = (actionChat.design && remaining.find(item => item.design && !item.archived)) || remaining.find(item => item.mode === actionChat.mode && !item.archived);
      if (!next) {
        next = newChat(actionChat);
        remaining.unshift(next);
      }
      if (actionChat.design && !next.design) navigate('design', next.id);
      else select(next.id, next.mode);
    }
    setChats(remaining);
    setLive(items => {
      const updated = { ...items };
      delete updated[removed];
      return updated;
    });
    setQuestions(items => ({ ...items, [removed]: null }));
    requestOrder.current.delete(removed);
    scrollPositions.current.delete(removed);
    for (const tab of webTabs[removed] ?? []) void actOnBrowser(tab.id, { type: 'close' }).catch(() => {});
    setWebTabs(previous => {
      const updated = { ...previous };
      delete updated[removed];
      return updated;
    });
  }

  function openDevPreview(chatId: string) {
    setPreviewTab({ chatId, id: 'live' });
    setDevPreviewChat(chatId);
  }

  function toggleDevPreview() {
    animatePanels(() => {
      if (devPreviewOpen) setDevPreviewChat(undefined);
      else openDevPreview(chat.id);
    });
  }

  function showTaskActivity() {
    window.requestAnimationFrame(() => {
      const row = Array.from((chat.id === splitId ? splitTranscript : transcript).current?.querySelectorAll<HTMLButtonElement>('.finished-activity > button') ?? []).at(-1);
      if (!row) return;
      if (row.getAttribute('aria-expanded') === 'false') row.click();
      row.focus({ preventScroll: true });
      row.scrollIntoView({ block: 'nearest' });
    });
  }

  function openChanges(reviewId = '') {
    if (chat.mode !== "code") { setDevPreviewChat(undefined); dismissArtifactPreview(); setPreviewTab(undefined); }
    if (!changesOpen) changesTrigger.current = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    setChanges(previous => ({ chatId: chat.id, reviewId, panes: [...new Set<ProjectPane>([...(previous?.chatId === chat.id ? previous.panes : []), 'git'])] }));
    if (!reviewId && restoreGit) void refreshDiff(chat.id);
  }

  function openProjectLink(target: Chat, path: string, range?: SourceRange) {
    if (detached === target.id) {
      void returnWorkspaceWindow().then(() => showProjectLink(target, path, range)).catch(reason => setMenuError(String(reason)));
    } else {
      showProjectLink(target, path, range);
    }
  }

  function showProjectLink(target: Chat, path: string, range?: SourceRange) {
    if (splitChat && (target.id === splitId || target.id === primaryChat.id)) activatePane(target);
    else if (target.id !== chat.id) {
      setSplitPair({ primary: target.id, secondary: chat.id });
      select(target.id, target.mode);
    }
    setFileRequest({ chatId: target.id, path, range });
    setChanges(previous => ({
      chatId: target.id, reviewId: previous?.chatId === target.id ? previous.reviewId : '',
      panes: [...new Set<ProjectPane>([...(previous?.chatId === target.id ? previous.panes : []), 'files'])],
    }));
  }

  function toggleProjectPane(pane: ProjectPane) {
    setChanges(previous => {
      const current = previous?.chatId === chat.id ? previous.panes : [];
      const panes = current.includes(pane) ? current.filter(value => value !== pane) : [...current, pane];
      return panes.length ? { chatId: chat.id, reviewId: previous?.chatId === chat.id ? previous.reviewId : '', panes } : null;
    });

  }

  function closeChanges() {
    setChanges(null);
    setParkedDock(null);
    setFileRequest(undefined);
    const trigger = changesTrigger.current;
    changesTrigger.current = null;
    if (trigger?.isConnected) trigger.focus({ preventScroll: true });
    else document.querySelector<HTMLElement>('.workspace-toolbar [aria-label="Workspace panels"]')?.focus({ preventScroll: true });
  }

  async function refreshDiff(chatId: string, summary = false) {
    const request = (requestOrder.current.get(chatId) ?? 0) + 1;
    requestOrder.current.set(chatId, request);
    try {
      const diff = await worktreeDiff(chatId, summary);
      if (requestOrder.current.get(chatId) === request) updateLive(chatId, { diff: { ...diff, summary }, diffError: null });
    } catch (error) {
      if (requestOrder.current.get(chatId) === request) updateLive(chatId, { diff: null, diffError: String(error) });
    }
  }

  async function assignProject(target: Chat, request: ProjectRequest, isNew = false): Promise<boolean> {
    if (picking || activeTurns.current.has(target.id) || creating.current.has(target.id)) {
      throw new Error('Wait for the current operation to finish before changing projects.');
    }
    setPicking(true);
    try {
      let selected: string | null;
      switch (request.kind) {
        case 'existing': selected = await openProjectSession(target.id, request.folder, request.addIfMissing); break;
        case 'folder': selected = await openWorkspace(target.id); break;
        case 'new': selected = await createProjectSession(target.id, request.name, request.chooseLocation); break;
      }
      if (!selected) return false;
      const folder = selected;
      const root = request.kind === 'new' && target.mode === 'code';
      setProjectActivity(items => ({ ...items, [folder]: { ...items[folder], openedAt: Date.now(), removed: false, archived: false, ...(root ? { rootChatId: target.id } : {}),
        ...(request.kind === 'new' && request.chooseLocation && request.name ? { name: request.name } : {}) } }));
      setKnownProjects(items => items.includes(folder) ? items : [...items, folder]);
      if (isNew) setChats(items => [{ ...target, folder }, ...items]);
      else updateChat(target.id, { folder });
      if (root) {
        lastActive.current.code = target.id;
        setProjectContextStart(request.kind === 'new' && request.openContext ? folder : undefined);
        navigate('projects', target.id, folder);
      } else if (catalogProjectOpen !== 'code' && (view === 'projects' || catalogProjectOpen)) navigate('projects', chat.id, folder);
      else select(target.id, target.mode);
      updateLive(target.id, ready);
      void refreshDiff(target.id);
      if (request.kind === 'new' && request.brief) {
        try {
          await saveProjectContext(folder, request.brief, '');
        } catch (error) {
          setMenuError('Project created. Could not save its instructions: ' + String(error));
        }
      }
      if (request.kind === 'new' && request.files?.length) {
        try {
          await importProjectReferences(folder, request.files);
        } catch (error) {
          setMenuError('Project created. Could not import its reference files: ' + String(error));
        }
      }
      setArtifactRevision(revision => revision + 1);
      return true;
    } finally {
      setPicking(false);
    }
  }

  async function openFolderFromProjects() {
    const isNew = !!chat.folder || chat.entries.length > 0;
    setProjectError('');
    try {
      await assignProject(isNew ? newChat(chat) : chat, { kind: 'folder' }, isNew);
    } catch (error) {
      setProjectError(String(error));
    }
  }

  async function isolateCodeSession(target: Chat) {
    if (picking || target.mode !== 'code' || target.worktree || activeTurns.current.has(target.id)) return;
    setPicking(true);
    setMenuError('');
    try {
      const worktree = await createCodeWorktree(target.id);
      updateChat(target.id, { worktree, useWorktree: undefined });
      setDevPreviewChat(undefined);
      void refreshDiff(target.id);
    } catch (error) {
      setMenuError(String(error));
    } finally {
      setPicking(false);
    }
  }

  function enqueue(target: Chat, input: QueuedMessage, clearDraft = false) {
    updateChat(target.id, item => ({
      queued: [...(item.queued ?? []), input],
      ...(clearDraft ? { prompt: '', replies: undefined, attachments: undefined, output: undefined, budget: undefined } : {}),
    }));
  }

  function workspaceHasTurn(target: Chat) {
    const workspace = target.connection.chatOnly ? undefined : target.worktree ?? target.folder;
    return !!workspace && latestChats.current.some(candidate => candidate.id !== target.id && !candidate.connection.chatOnly
      && (candidate.worktree ?? candidate.folder) === workspace && activeTurns.current.has(candidate.id));
  }

  function sendDraft(chat: Chat, text: string, immediate = false) {
    const question = questions[chat.id];
    const incognito = privateId.current === chat.id;
    const replies = !question ? chat.replies : undefined;
    const service = requestedConnector(text);
    const initial = service ? undefined : requestedGitHub(text);
    if (!replies?.length && (service || initial) && !incognito && !question && !chat.archived && !chat.attachments?.length &&
      !chat.queued?.length && !activeTurns.current.has(chat.id) && !live[chat.id]?.running) {
      if (service) setConnectionRequest({ service, chatId: chat.id, text });
      else if (initial) setGitRequest({ initial, chatId: chat.id, text });
      return;
    }
    const sideCommand = text.trim().match(/^\/(?:btw|side)(?:\s+([\s\S]+))?$/u);
    if (!replies?.length && sideCommand && chat.id === visibleSession.current && canSideChat && !chat.attachments?.length) {
      if (sideCommand[1]) updateSideThread(chat.id, current => ({ ...current, draft: sideCommand[1] }));
      setSideOpen(chat.id);
      updateChat(chat.id, { prompt: '' });
      return;
    }
    if (!replies?.length && chat.folder && !incognito && !question && !chat.archived && !chat.attachments?.length) {
      const recurrence = parseSchedule(text);
      const explicit = /^(?:schedule a task|поставь задачу|запланируй задачу)(?:[\s:,.!?]|$)/iu.test(text.trim());
      if (recurrence || explicit) {
        const inputId = id();
        const at = Date.now();
        const russian = /^[а-яё]/iu.test(text.trim());
        let reply = russian ? 'Укажи расписание и действие. Например: «Каждый понедельник в 8:00, подготовь отчёт».' :
          'Include a time and the work to run. For example: “Every Monday at 8 AM, prepare the report.”';
        if (recurrence) {
          const key = (prompt: string) => prompt.toLowerCase().replace(/[.!?]+$/, '').replace(/\s+/gu, ' ').trim();
          const duplicate = scheduleRef.current.find(task => task.folder === chat.folder && task.day === recurrence.day &&
            task.hour === recurrence.hour && task.minute === recurrence.minute && key(task.prompt) === key(recurrence.prompt));
          const task = { ...recurrence, id: id(), chatId: chat.id, folder: chat.folder, enabled: true, next: nextSchedule(recurrence, at) };
          if (duplicate) reply = russian ? (duplicate.enabled ? 'Эта задача уже запланирована.' : 'Эта задача уже есть и сейчас на паузе.') :
            (duplicate.enabled ? 'This task is already scheduled.' : 'This task already exists and is paused.');
          else if (saveSchedules([...scheduleRef.current, task])) {
            const next = new Date(task.next).toLocaleString(russian ? 'ru' : undefined);
            reply = russian ? `Задача запланирована. Следующий запуск — ${next}, если AnnaCode открыт. После запуска задача продолжится в фоне.` :
              `Task scheduled. The next run is ${next} while AnnaCode is open. Once started, work continues in the background.`;
          } else reply = russian ? 'Сохранить расписание не удалось.' : 'The schedule could not be saved.';
        }
        updateChat(chat.id, current => ({
          prompt: '', updatedAt: at,
          entries: [...current.entries, { kind: 'user', id: inputId, text, at, model: chat.connection.model },
            { kind: 'agent-message', id: id(), text: reply, at, replyTo: inputId }],
        }));
        return;
      }
    }
    const files = incognito ? undefined : chat.attachments;
    if (creating.current.has(chat.id) || loadingCatalog || picking || (!text.trim() && !replies?.some(r => r.note) && (question || !files?.length)) || !chat.connection.model.trim()) return;
    const output = !incognito && !question && !chat.connection.chatOnly && !(chat.mode === 'code' && chat.plan) ? chat.output : undefined;
    const input = { id: id(), text, files, replies, output, budget: question ? undefined : chat.budget };
    if (!replies?.length && !incognito && !question && !files?.length && !output && !input.budget && !chat.skill && !chat.design && !chat.useWorktree && !chat.worktree &&
      chat.folder && chat.id === projectActivity[chat.folder]?.rootChatId &&
      !text.trimStart().startsWith('/') && !activeTurns.current.has(chat.id) && !workspaceHasTurn(chat) &&
      !chat.queued?.length) {
      void dispatchProjectRequest(chat, chat.folder, input);
      return;
    }
    if (activeTurns.current.has(chat.id) || (!question && (workspaceHasTurn(chat) || (chat.queued?.length && !chat.queuePaused)))) {
      enqueue(chat, input, true);
      // Keep the draft queued until the running turn acknowledges this exact message.
      if (immediate && activeTurns.current.has(chat.id)) void sendNow(chat, input);
    } else void submitTurn(chat, input, 'draft');
  }

  async function dispatchProjectRequest(coordinator: Chat, folder: string, input: QueuedMessage) {
    const plan = { canceled: false };
    projectPlanning.current.set(coordinator.id, plan);
    creating.current.add(coordinator.id);
    updateLive(coordinator.id, { running: true, status: 'Checking for independent tasks' });
    let launched: Chat[] = [];
    let planned = 0;
    try {
      const tasks = await planProjectThreads(modelConnection(coordinator), input.text).catch(() => []);
      const current = latestChats.current.find(item => item.id === coordinator.id);
      if (plan.canceled || !current || current.archived || current.folder !== folder) return;
      projectPlanning.current.delete(coordinator.id);
      planned = tasks?.length ?? 0;
      if (planned >= 2) launched = await createProjectThreads(folder, tasks.map(task =>
        `${task}\n\nOriginal project request (for shared context):\n${input.text}\n\nWork only on the assigned task above.`), coordinator);
    } finally {
      projectPlanning.current.delete(coordinator.id);
      creating.current.delete(coordinator.id);
      updateLive(coordinator.id, { running: false, status: 'Ready' });
    }
    if (!launched.length) {
      if (workspaceHasTurn(coordinator)) enqueue(coordinator, input, true);
      else void submitTurn(coordinator, input, 'draft');
      return;
    }
    const at = Date.now();
    const russian = /^[а-яё]/iu.test(input.text.trim());
    const reply = russian
      ? `Открыто тредов: ${launched.length} из ${planned}. Работу можно отслеживать во вкладке Threads.`
      : `Started ${launched.length} of ${planned} threads. Follow their progress in Threads.`;
    updateChat(coordinator.id, current => ({
      prompt: '', updatedAt: at,
      entries: [...current.entries, { ...input, kind: 'user', at, model: coordinator.connection.model },
        { id: id(), kind: 'agent-message', text: reply, replyTo: input.id, at }],
    }));
  }

  useEffect(() => {
    if (!projectSchedules.some(task => task.enabled)) return;
    const timer = window.setInterval(() => {
      const now = Date.now();
      for (const task of scheduleRef.current) {
        if (!task.enabled || task.next > now || (task.dispatch?.retryAt ?? 0) > now) continue;
        const target = latestChats.current.find(item => item.id === task.chatId && item.folder === task.folder);
        if (!target || target.archived || target.connection.chatOnly || target.skill?.kind === 'agent' || projectActivity[task.folder]?.removed || projectActivity[task.folder]?.archived) continue;
        if (questions[target.id] || activeTurns.current.has(target.id) || workspaceHasTurn(target) ||
          creating.current.has(target.id) || loadingCatalog || picking || !target.connection.model.trim() ||
          (target.queued?.length && !target.queuePaused)) continue;
        const runId = task.dispatch?.id ?? id();
        const dispatch = { id: runId, retryAt: now + 60_000 };
        if (!saveSchedules(scheduleRef.current.map(item => item.id === task.id ? { ...item, dispatch } : item))) return;
        void submitTurn({ ...target, bypassPermissions: false }, { id: runId, text: task.prompt }, 'schedule').then(accepted => {
          if (!accepted) return;
          saveSchedules(scheduleRef.current.map(item => item.id === task.id && item.dispatch?.id === runId
            ? { ...item, next: nextSchedule(item, now), dispatch: undefined } : item));
        });
      }
    }, 1000);
    return () => window.clearInterval(timer);
  });

  function answerQuestion(chat: Chat, questionId: string, choice: DecisionAnswer) {
    const question = questions[chat.id];
    if (question?.id !== questionId) return;
    if (choice === 'skip') {
      if (question.can_skip) void submitTurn(chat, { id: id(), text: 'Use a reversible default.' }, 'skip');
      return;
    }
    if (typeof choice === 'object') {
      if (choice.text.trim()) void submitTurn(chat, { id: id(), text: choice.text.trim() }, 'decision');
      return;
    }
    const option = question.options[choice];
    if (option) void submitTurn(chat, { id: id(), text: `${choice + 1}. ${option.label}` }, 'decision');
  }

  function repeatRequest(chat: Chat, prompt: UserEntry) {
    if (questions[chat.id] || loadingCatalog || picking || creating.current.has(chat.id) || !chat.connection.model.trim()) return;
    const input = { id: id(), text: prompt.text, replies: prompt.replies, files: prompt.files, output: prompt.output, budget: prompt.budget };
    if (activeTurns.current.has(chat.id) || workspaceHasTurn(chat) || chat.queued?.length) enqueue(chat, input);
    else void submitTurn(chat, input, 'repeat');
  }

  function updateQueued(chat: Chat, input: QueuedMessage, edit: boolean) {
    if (steerRequests.current.get(chat.id)?.id === input.id) return;
    updateChat(chat.id, current => {
      if (edit && (current.prompt.trim() || current.replies?.length || current.attachments?.length)) return {};
      return {
        queued: current.queued?.filter(item => item.id !== input.id),
        ...(edit ? { prompt: input.text, replies: input.replies, attachments: input.files, output: input.output, budget: input.budget } : {}),
      };
    });
  }

  async function sendNow(chat: Chat, input = chat.queued?.[0]) {
    const chatId = chat.id;
    const incognito = privateId.current === chatId;
    if (!input || questions[chatId] || steerRequests.current.has(chatId) || creating.current.has(chatId) || loadingCatalog || picking || !chat.connection.model.trim()) return;
    const turnId = activeTurns.current.get(chatId);
    if (turnId === input.id || (turnId && input.budget)) return;
    if (!turnId) {
      if (workspaceHasTurn(chat)) { updateChat(chatId, { queuePaused: false }); return; }
      void submitTurn(chat, input, 'queue', true);
      return;
    }
    const inputId = input.id;
    steerRequests.current.set(chatId, input);
    updateLive(chatId, { steeringId: inputId });
    function clear() {
      if (steerRequests.current.get(chatId)?.id !== inputId) return;
      steerRequests.current.delete(chatId);
      updateLive(chatId, { steeringId: undefined });
    }
    try {
      if (!await steerTurn(chatId, turnId, { ...input, text: replyPrompt(input.text, input.replies) }, incognito)) clear();
    } catch (error) {
      clear();
      if (!incognito || privateId.current === chatId) append(chatId, { id: id(), kind: 'error', text: String(error) });
    }
  }

  const drainQueues = useEffectEvent(() => {
    if (loadingCatalog || picking) return;
    for (const target of privateChat ? [...chats, privateChat] : chats) {
      const first = target.queued?.[0];
      if (!first || target.archived || target.queuePaused || questions[target.id] || activeTurns.current.has(target.id)
        || creating.current.has(target.id) || !target.connection.model.trim()) continue;
      if (workspaceHasTurn(target)) continue;
      void submitTurn(target, first, 'queue');
    }
  });
  useEffect(() => { drainQueues(); }, [chats, privateChat, live, questions, loadingCatalog, picking]);

  function canSendDiffComment(target: Chat) {
    return target.mode === 'code' && !target.archived && !target.connection.chatOnly
      && !!(target.worktree ?? target.folder) && !!target.connection.model.trim()
      && !questions[target.id] && !activeTurns.current.has(target.id) && !creating.current.has(target.id)
      && !loadingCatalog && !picking && (!target.queued?.length || !!target.queuePaused)
      && !chats.some(candidate => (candidate.worktree ?? candidate.folder) === (target.worktree ?? target.folder)
        && activeTurns.current.has(candidate.id));
  }

  async function sendDiffComment(target: Chat, comment: DiffComment) {
    if (!canSendDiffComment(target) || comment.sent) return;
    if (comment.anchor.workspace !== (target.worktree ?? target.folder)) {
      throw new Error("The comment belongs to a different worktree.");
    }
    const prompt = reviewMessage([comment]);
    if (new TextEncoder().encode(prompt).length > 64 * 1024) {
      throw new Error('The commented line is too long to send to the agent.');
    }
    const sent = await submitTurn(target, { id: id(), text: prompt }, 'review', false, comment.anchor.workspace);
    if (!sent) throw new Error('The turn was interrupted. Check the conversation before sending the comment again.');
    updateChat(target.id, current => ({
      diffComments: current.diffComments?.map(item => item.id === comment.id ? { ...item, sent: true } : item),
    }));
  }

  async function submitTurn(chat: Chat, input: QueuedMessage, source: 'draft' | 'queue' | 'repeat' | 'decision' | 'skip' | 'review' | 'schedule' | 'continue', resume = false, reviewWorkspace?: string) {
    const chatId = chat.id;
    let turnFolder = chat.worktree ?? chat.folder;
    const incognito = privateId.current === chatId;
    const backgroundCommand = /^\/background(?:\s+|$)/i;
    const explicitBackground = !incognito && backgroundCommand.test(input.text);
    const background = explicitBackground || (!incognito && source === 'schedule') || (!incognito && !chat.connection.chatOnly && chat.skill?.kind !== 'agent' && source === 'queue' && !isSessionVisible(chatId));
    const prompt = explicitBackground ? input.text.replace(backgroundCommand, '') : input.text;
    const wirePrompt = budgetPrompt(replyPrompt(prompt, input.replies), input.budget);
    const limitedTurn = /^\s*\/budget(?:\s|$)/u.test(wirePrompt);
    const files = incognito ? [] : input.files ?? [];
    if (chat.archived || activeTurns.current.has(chatId) || creating.current.has(chatId) || loadingCatalog || picking || (!prompt.trim() && !input.replies?.some(r => r.note) && !files.length) || !chat.connection.model.trim()) return;
    const queuedQuestion = questions[chatId];
    if (queuedQuestion && source === 'queue') return;
    const recoveredQuestion: Entry | null = queuedQuestion && !chat.entries.some(entry => entry.id === queuedQuestion.id)
      ? { ...queuedQuestion, kind: 'decision' } : null;
    const previousMessage = chat.entries.find(entry => entry.kind === 'user');
    const first = !incognito && !chat.renamed && !previousMessage;
    const connection = modelConnection(chat);
    if (!incognito && !connection.chatOnly && chat.mode === 'code') connection.agentRoutes = chat.agentRoutes;
    activeTurns.current.set(chatId, input.id);
    if (!incognito && chat.mode === 'code' && chat.useWorktree && !chat.worktree) {
      setMenuError('');
      creating.current.add(chatId);
      updateLive(chatId, { status: 'Creating Git worktree…' });
      try {
        const worktree = await createCodeWorktree(chatId);
        chat = { ...chat, worktree, useWorktree: undefined };
        turnFolder = worktree;
        updateChat(chatId, { worktree, useWorktree: undefined });
        setDevPreviewChat(current => current === chatId ? undefined : current);
      } catch (error) {
        activeTurns.current.delete(chatId);
        if (source === 'queue') updateChat(chatId, { queuePaused: true });
        updateLive(chatId, { status: ready.status });
        setMenuError('Could not create the Git worktree. ' + String(error));
        return false;
      } finally {
        creating.current.delete(chatId);
      }
    }
    if (chatId === (privateChat?.id ?? active)) followLatest.current = true;
    if (chatId === splitId) splitFollowLatest.current = true;
    const updatedAt = Date.now();
    const selected = incognito || connection.chatOnly ? undefined : chat.skill;
    const extension = selected ? { name: selected.name, kind: selected.kind } : undefined;
    const userEntry: UserEntry = { ...input, kind: 'user', at: updatedAt, model: connection.model, files: files.length ? files : undefined };
    const canSavePreference = !input.replies?.length && !background && !incognito && !files.length && !input.output && !queuedQuestion && (source === 'draft' || source === 'queue');
    const memoryChange = canSavePreference ? projectMemoryCommand(prompt) : undefined;
    const preference = canSavePreference && !memoryChange ? writingPreferenceCommand(prompt) : undefined;
    const topic = canSavePreference && !memoryChange ? suppressedTopicCommand(prompt) : undefined;
    if (memoryChange || preference || topic) {
      let saved = false;
      const russian = preference?.russian ?? /^[а-я]/iu.test(prompt.trim());
      const scopes = { workEmail: 'рабочих писем', personalEmail: 'личных писем', workMessage: 'рабочих сообщений' };
      let text = russian ? 'Сохранить настройку не удалось.' : 'The preference could not be saved.';
      try {
        if (memoryChange) {
          if (!chat.folder) throw new Error('Открой проект, чтобы изменить его память.');
          await applyChatMemory(chat.folder, chatId, input.id, memoryChange);
          saved = true;
          text = memoryChange.kind === 'forget' ? 'Запись удалена из памяти проекта.'
            : memoryChange.kind === 'correct' ? 'Запись в памяти проекта исправлена.'
            : 'Запись сохранена в памяти проекта.';
        } else {
          const current = readWorkspacePreferences();
          const updates = preference
            ? { writingPreferences: { ...current.writingPreferences, [preference.scope]: preference.preference } }
            : { suppressedTopics: [...new Set([...current.suppressedTopics, topic!])] };
          storeWorkspacePreferences({ ...current, ...updates });
          setWorkspacePreferences({ ...current, ...updates });
          saved = true;
          text = preference ? russian ? `Сохранил предпочтение для ${scopes[preference.scope]}.` : `Saved for ${writingScopes[preference.scope].toLowerCase()}.`
            : russian ? 'В заметках рабочего пространства эта тема будет использоваться только при прямом вопросе.' : 'Workspace notes on this topic will be used only for a direct question.';
        }
      } catch (error) {
        if (memoryChange) text = `Память проекта не изменена. ${error instanceof Error ? error.message : String(error)}`;
        else setStorageError(true);
      }
      updateChat(chatId, current => ({
        ...(source === 'draft' ? { prompt: '', replies: queuedQuestion ? current.replies : undefined, attachments: undefined, output: undefined, budget: undefined } : { queued: current.queued?.filter(item => item.id !== input.id) }),
        updatedAt,
        title: first && !current.renamed ? prompt.trim().slice(0, 60) : current.title,
        entries: [...current.entries, userEntry, { id: id(), kind: 'agent-message', text, replyTo: input.id, at: updatedAt }],
      }));
      activeTurns.current.delete(chatId);
      return saved;
    }
    const started = performance.now();
    let trace: TraceEntry = { selectedSkill: selected?.kind === 'agent' ? undefined : selected?.name, id: background ? 'background-' + input.id : id(), conditions: readBudget(wirePrompt), kind: 'trace', startedAt: updatedAt, duration: 0, outcome: 'running', steps: [] };
    const initialTrace = trace;
    let detached = false;
    const registerInput = (current: Chat): Partial<Chat> => ({
      ...(source === 'draft' ? { prompt: '', replies: queuedQuestion ? current.replies : undefined, attachments: undefined, output: undefined, budget: undefined } : {}),
      ...(source === 'queue' ? { queued: current.queued?.filter(item => item.id !== input.id) } : {}),
      ...(resume ? { queuePaused: false } : {}),
      updatedAt,
      title: first && !current.renamed ? Array.from((prompt.trim() || files.map(file => file.name).join(', ')).replace(/\s+/gu, ' ')).slice(0, 60).join('') : current.title,
      titlePending: current.renamed || limitedTurn ? false : first || current.titlePending,
      entries: source === 'schedule' && current.entries.some(entry => entry.id === input.id)
        ? current.entries.some(entry => entry.id === initialTrace.id)
          ? current.entries.map(entry => entry.id === initialTrace.id ? initialTrace : entry)
          : [...current.entries, initialTrace]
        : [...current.entries, ...(recoveredQuestion ? [recoveredQuestion] : []), { ...userEntry, extension }, initialTrace],
    });
    const earlyTitle = chat.mode === 'code' && !chat.design;
    const requestTitle = () => {
      if (!incognito && !limitedTurn && (first || chat.titlePending) && !titleRequests.current.has(chatId)) {
        const seed = previousMessage ?? userEntry;
        const titlePrompt = seed.text.trim() || seed.files?.map(file => file.name).join(', ') || '';
        titleRequests.current.add(chatId);
        void generateTitle(connection, titlePrompt).then(title => {
          if (!title) return;
          updateChat(chatId, current => !current.renamed && current.titlePending
            && current.entries.find(entry => entry.kind === 'user')?.id === seed.id ? { title, titlePending: false } : {});
        }).catch(() => { /* Keep the provisional title and retry on a subsequent turn. */ })
          .finally(() => titleRequests.current.delete(chatId));
      }
    };
    updateChat(chatId, registerInput);
    updateLive(chatId, { running: true, outputEstimate: undefined, status: 'Preparing response' });

    const isCurrent = () => !incognito || privateId.current === chatId;
    const elapsed = () => Math.round(performance.now() - started);
    function updateTrace(steps: TraceStep[], outcome: TraceOutcome = trace.outcome) {
      trace = { ...trace, steps, outcome, duration: elapsed() };
      const snapshot = trace;
      updateChat(chatId, current => ({ entries: current.entries.map(entry => entry.id === snapshot.id ? snapshot : entry) }));
    }

    function record(step: TraceStep) {
      // Keep older updates in the trace, but never replay them over a later action.
      if (trace.progress && (step.kind === 'text' || step.kind === 'user-message'
        || step.kind === 'tool' && step.name !== 'user_message')) trace = { ...trace, progress: undefined };
      updateTrace([...trace.steps, step]);
    }

    let round = 0;
    let compactionId: string | undefined;
    let response: string | null = null;
    let pendingText = '';
    let textTimer: number | undefined;
    function flushText() {
      window.clearTimeout(textTimer);
      textTimer = undefined;
      const text = pendingText;
      const entryId = response;
      pendingText = '';
      if (!text || !entryId || !isCurrent()) return;
      updateChat(chatId, current => ({
        entries: current.entries.map(entry => entry.kind === 'agent' && entry.id === entryId
          ? { ...entry, text: entry.text + text } : entry),
      }));
    }
    let replyTo = input.id;
    const inputs = [input];
    const auditId = codeAuditId(input.id);
    const priorAuditTasks = pendingAuditTasks(chat.entries);
    const tools = new Map<string, string>();
    // Keep the draft until the receipt arrives. The activity trace truncates long inputs.
    const pendingDrafts = new Map<string, string>();
    const turnArtifacts = new Set<string>();
    let waitingTimer: number | undefined;
    let waitingForDelta = false;
    let streamingDesign = false;
    function receive(event: AgentEvent) {
      if (!isCurrent()) return;
      if (event.type === 'turn_estimate') {
        if (chat.mode === 'code' && !chat.design && activeTurns.current.get(chatId) === input.id)
          updateLive(chatId, { outputEstimate: event.output_tokens });
        return;
      }
      if (event.type === 'design_activity') {
        if (chat.design && activeTurns.current.get(chatId) === input.id) {
          window.clearTimeout(waitingTimer);
          streamingDesign = true;
          updateLive(chatId, { designActivity: event });
        }
        return;
      }
      if (streamingDesign && !(event.type === 'model_phase' && event.phase === 'receiving')
          && !['context_usage', 'turn_usage'].includes(event.type)) {
        streamingDesign = false;
        updateLive(chatId, { designActivity: undefined });
      }
      const resumedStream = waitingForDelta;
      if (event.type === 'response_started' || event.type === 'model_phase'
          || ((event.type === 'text' || event.type === 'reasoning') && event.text)) {
        waitingForDelta = false;
        window.clearTimeout(waitingTimer);
        waitingTimer = window.setTimeout(() => {
          if (!isCurrent() || activeTurns.current.get(chatId) !== input.id) return;
          waitingForDelta = true;
          setLive(items => ['Preparing response', 'Retrying request', 'Receiving tokens', 'Thinking', 'Responding'].includes(items[chatId]?.status ?? '')
            ? { ...items, [chatId]: { ...items[chatId], status: 'Waiting for model' } }
            : items);
        }, 12_000);
      } else if (['reasoning', 'text', 'tool_started', 'context_compaction_started', 'task_started', 'model_progress', 'input_steered'].includes(event.type)) {
        window.clearTimeout(waitingTimer);
      }
      if (event.type !== 'text') flushText();
      switch (event.type) {
        case 'code_audit_started':
          append(chatId, { id: auditId, kind: 'code-audit', at: Date.now(), status: 'running' });
          break;
        case 'code_audit_finished': {
          if (!shouldShowCodeAudit(trace.steps, event.evidence.file_count)) {
            updateChat(chatId, chat => ({ entries: chat.entries.filter(entry => entry.id !== auditId) }));
            break;
          }
          const report = codeAuditReport(event.evidence, [...priorAuditTasks, prompt, ...inputs.slice(1).map(item => item.text)], trace.steps);
          updateChat(chatId, chat => ({ entries: chat.entries.map(entry => entry.id === auditId
            ? { id: auditId, kind: 'code-audit', at: Date.now(), status: 'complete', report } : entry) }));
          break;
        }
        case 'chat_history_requested': {
          if (incognito) break;
          let result;
          try {
            if (!referenceHistory.current) throw new Error('Search and reference past chats is off in Settings → Privacy.');
            result = { Ok: pickHistory(latestChats.current, event.request, chatId, new Set(inputs.map(entry => entry.id))) };
          } catch (problem) {
            result = { Err: problem instanceof Error ? problem.message : String(problem) };
          }
          void respondChatHistory(chatId, input.id, event.id, result).catch(() => undefined);
          break;
        }
        case 'connector_suggested': {
          if (incognito) break;
          const entry = { id: id(), kind: 'connector-suggestion' as const, suggestion: event.suggestion };
          updateChat(chatId, current => current.entries.some(item =>
            item.kind === 'connector-suggestion' && item.suggestion.id === entry.suggestion.id
          ) ? {} : { entries: [...current.entries, entry] });
          break;
        }
        case 'workspace_inspection': {
          const previous = trace.steps.findLast(step => step.kind === 'workspace-inspection' && step.paths === null);
          if (previous && event.paths !== null) {
            updateTrace(trace.steps.map(step => step.id === previous.id
              ? { ...previous, paths: event.paths, sources: event.sources, incomplete: event.incomplete } : step));
          } else {
            record({ id: id(), kind: 'workspace-inspection', at: elapsed(), paths: event.paths, sources: event.sources, incomplete: event.incomplete });
          }
          break;
        }
        case 'context_compaction_started':
          compactionId = id();
          record({ id: compactionId, kind: 'context', at: elapsed() });
          updateLive(chatId, { status: 'Compacting context' });
          break;
        case 'context_compacted':
        case 'context_compaction_failed': {
          const result = event.type === 'context_compacted'
            ? { messages: event.messages, before: event.estimated_before, after: event.estimated_after, summary: event.summary }
            : { error: event.error };
          updateTrace(trace.steps.map(step => step.kind === 'context' && step.id === compactionId ? { ...step, result } : step));
          compactionId = undefined;
          updateLive(chatId, { status: 'Preparing response' });
          break;
        }
        case 'input_steered': {
          const selected = steerRequests.current.get(chatId);
          if (!selected || selected.id !== event.id) break;
          steerRequests.current.delete(chatId);
          replyTo = selected.id;
          inputs.push(selected);
          record({ id: id(), kind: 'steering', at: elapsed() });
          response = null;
          updateChat(chatId, current => ({
            queued: current.queued?.filter(item => item.id !== selected.id),
            entries: [...current.entries, { ...selected, kind: 'user', at: Date.now(), model: connection.model }],
            updatedAt: Date.now(),
          }));
          updateLive(chatId, { steeringId: undefined, streamingReply: undefined });
          break;
        }
        case 'task_started':
          record({ id: id(), kind: 'task-start', mode: event.mode, at: elapsed(),
            reason: event.reason, assumption: event.assumption, stopBefore: event.stop_before });
          append(chatId, { id: id(), kind: 'task-start', mode: event.mode, text: event.text, assumption: background ? event.assumption : undefined });
          break;
        case 'model_budget':
          trace.budget = { limit: event.limit, remaining: event.remaining };
          updateTrace(trace.steps);
          break;
        case 'budget_paused':
          trace.budgetPause = { reason: event.reason, next_step: event.next_step && traceText(event.next_step) };
          updateTrace(trace.steps);
          break;
        case 'model_progress':
          trace.progress = traceText(event.text);
          record({ id: id(), kind: 'progress', text: trace.progress, at: elapsed() });
          break;
        case 'progress':
          record({ id: id(), kind: 'progress', text: traceText(event.text), at: elapsed() });
          break;
        case 'user_message':
          record({ id: id(), kind: 'user-message', at: elapsed() });
          append(chatId, { id: id(), kind: 'agent-message', text: event.text, replyTo, at: Date.now() });
          break;
        case 'chat_card':
          append(chatId, { id: id(), kind: 'chat-card', card: event.card, caption: event.caption });
          break;
        case 'output_selected':
          record({ id: id(), kind: 'output-selected', output: event.output, at: elapsed() });
          break;
        case 'context_usage':
          trace = { ...trace, contextUsage: { estimated: event.estimated, limit: event.limit } };
          updateTrace(trace.steps);
          break;
        case 'turn_usage':
          trace = { ...trace, outputTokens: event.output_tokens };
          updateTrace(trace.steps);
          break;
        case 'model_phase':
          updateLive(chatId, { status: event.phase === 'retrying' ? 'Retrying request' : 'Receiving tokens' });
          break;
        case 'response_started':
          if (earlyTitle && !round) requestTitle();
          response = null;
          record({ id: id(), kind: 'model', at: elapsed(), round: ++round });
          updateLive(chatId, { status: 'Preparing response', streamingReply: undefined });
          break;
        case 'reasoning':
          if (!event.text) break;
          if (resumedStream || trace.steps.at(-1)?.kind !== 'reasoning') updateLive(chatId, { status: 'Thinking' });
          updateTrace(recordReasoning(trace.steps, id(), event.text, elapsed()));
          break;
        case 'text': {
          if (!event.text) break;
          if (resumedStream && response) updateLive(chatId, { status: 'Responding' });
          if (!response || trace.steps.at(-1)?.kind === 'reasoning') {
            record({ id: id(), kind: 'text', at: elapsed() });
            updateLive(chatId, { status: 'Responding' });
          }
          if (response) {
            pendingText += event.text;
            textTimer ??= window.setTimeout(flushText, 24);
          } else {
            response = id();
            updateLive(chatId, { streamingReply: response });
            append(chatId, {
              id: response, kind: 'agent', text: event.text, replyTo, at: Date.now(), complete: false,
              artifactDelivery: incognito ? undefined : {
                turnId: input.id, project: turnFolder ?? `chat:${chatId}`,
                keepLinks: inputs.some(message => mentionsLinks(message.text)) || undefined,
              },
            });
          }
          break;
        }
        case 'workspace_selected':
          turnFolder = event.path;
          trace = { ...trace, workspace: event.path };
          if (event.reassigned) {
            updateChat(chatId, { folder: event.path });
            setKnownProjects(items => items.includes(event.path) ? items : [...items, event.path]);
            setProjectActivity(items => ({ ...items, [event.path]: { ...items[event.path], openedAt: Date.now(), removed: false, archived: false } }));
          }
          updateTrace(trace.steps);
          break;
        case 'workspace_switch_suggested':
          append(chatId, { id: id(), kind: 'workspace-switch', path: event.path });
          break;
        case 'external_action':
          append(chatId, { id: id(), kind: 'external-action', issue: event.issue, url: event.url });
          break;
        case 'source_routed':
          record({ id: id(), kind: 'source-route', at: elapsed(), decision: event.decision });
          break;
        case 'browser_started': {
          const entryId = tools.get(event.id);
          updateTrace(trace.steps.map(step => step.kind === 'tool' && step.id === entryId
            ? { ...step, browserAt: elapsed() } : step));
          updateLive(chatId, { status: 'Using browser' });
          break;
        }
        case 'browser_page': {
          if (incognito) break;
          const pageId = id();
          append(chatId, { id: pageId, kind: 'browser-page', title: event.title, url: event.url, screenshot: event.screenshot });
          if (visibleSession.current === chatId) setPreviewTab({ chatId, id: pageId });
          break;
        }
        case 'web_search_attempt':
          record({ id: id(), kind: 'web-search-attempt', at: elapsed(), attempt: event.attempt });
          break;
        case 'web_citations':
          record({ id: id(), kind: 'web-citations', at: elapsed(), citations: event.citations, issue: event.issue });
          break;
        case 'tool_started': {
          const entryId = id();
          tools.set(event.id, entryId);
          if (event.name === 'mcp_call') {
            try {
              const text = JSON.parse(event.input)?.arguments?.text;
              if (typeof text === 'string') pendingDrafts.set(entryId, text);
            } catch { /* No recoverable text in this call. */ }
          }
          updateLive(chatId, { status: 'Running tool' });
          const at = elapsed();
          const usesBrowser = event.name === 'inspect_preview';
          if (usesBrowser) updateLive(chatId, { status: 'Using browser' });
          record({ id: entryId, kind: 'tool', callId: event.id, name: event.name, input: traceText(event.input), extension: traceExtension(event.name, event.input), at,
            designTarget: event.name === 'build_web_artifact' ? webDesignTarget(event.input) : undefined,
            browserAt: usesBrowser ? at : undefined, fileAction: fileAction(event.name, event.input) });
          break;
        }
        case 'check_timing': {
          const entryId = tools.get(event.id);
          updateTrace(trace.steps.map(step => step.kind === 'tool' && step.id === entryId
            ? { ...step, timing: event } : step));
          break;
        }
        case 'tool_output': {
          const entryId = tools.get(event.id);
          updateTrace(trace.steps.map(step => step.kind === 'tool' && step.id === entryId
            ? { ...step, commandOutput: ((step.commandOutput ?? '') + (event.stream === 'stderr' ? '[stderr] ' : '') + event.text).slice(-6000) } : step));
          break;
        }
        case 'tool_finished': {
          const entryId = tools.get(event.id);
          if (entryId) {
            const rejectedDraft = event.status === 'failed' && rejectedDestination(event.result)
              ? pendingDrafts.get(entryId) : undefined;
            pendingDrafts.delete(entryId);
            if (trace.steps.some(step => step.kind === 'tool' && step.id === entryId && step.browserAt !== undefined))
              updateLive(chatId, { status: 'Running tool' });
            updateTrace(trace.steps.map(step => step.kind === 'tool' && step.id === entryId
              ? { ...step, rejectedDraft, result: traceText(event.result), commandOutput: event.status === 'succeeded' || /^Tool error: exit status: -?\d+\n/u.test(event.result) ? undefined : step.commandOutput, status: event.status, finishedAt: elapsed() } : step));
          }
          if (event.name === 'replace_text') void refreshDiff(chatId);
          break;
        }
        case 'independent_review_started':
          record({
            id: id(), kind: 'subagent', agentId: event.id, callId: event.id, title: 'Independent review',
            task: traceText(event.task), at: elapsed(), outcome: 'running', steps: [],
            verification: { candidate: traceText(event.candidate), evidence: event.evidence, historyMessages: event.history_messages },
          });
          updateLive(chatId, { status: 'Verifying result' });
          break;
        case 'independent_review_finished':
          updateTrace(trace.steps.map(step => step.kind === 'subagent' && step.agentId === event.id && step.verification
            ? { ...step, outcome: 'complete', verification: { ...step.verification, verdict: event.verdict, workspaceVersion: event.workspace_version },
              result: traceText(event.summary), finishedAt: elapsed() } : step));
          break;
        case 'subagent_review_recovered': {
          const ru = /[а-яё]/iu.test(prompt + event.task);
          const key = 'recovered-' + event.review_id;
          record({ id: id(), kind: 'subagent', agentId: key, callId: key,
            title: ru ? 'Восстановленная правка' : 'Recovered patch',
            task: traceText(event.task), editing: true, at: elapsed(), finishedAt: elapsed(),
            outcome: event.interrupted ? 'failed' : 'complete', steps: [], reviewId: event.review_id,
            result: event.interrupted
              ? (ru ? 'Проверьте незавершённую правку перед применением.' : 'Review the interrupted edit before applying it.')
              : (ru ? 'Правка сохранена для проверки.' : 'Patch saved for review.') });
          break;
        }
        case 'subagent_started': {
          const parentId = tools.get(event.parent_call_id);
          const activity: SubagentActivity = {
            id: parentId ?? id(), kind: 'subagent', agentId: event.id, callId: event.parent_call_id,
            title: event.title, model: connection.model, task: traceText(event.task), editing: event.editing, at: elapsed(), outcome: 'running', steps: [],
          };
          if (parentId) updateTrace(trace.steps.map(step => step.id === parentId ? activity : step));
          else record(activity);
          updateLive(chatId, { status: 'Running subagent' });
          break;
        }
        case 'subagent_activity':
          updateTrace(trace.steps.map(step => step.kind === 'subagent' && step.agentId === event.id
            ? addSubagentEvent(step, event.event, elapsed() - step.at) : step));
          break;
        case 'subagent_review_ready':
          updateTrace(trace.steps.map(step => step.kind === 'subagent' && step.agentId === event.id
            ? { ...step, reviewId: event.review_id } : step));
          break;
        case 'subagent_finished':
          updateTrace(trace.steps.map(step => step.kind === 'subagent' && step.agentId === event.id
            ? { ...step, outcome: event.outcome, result: traceText(event.result), finishedAt: elapsed() } : step));
          break;
        case 'preview_scenario_activity': {
          const scenario = event.event;
          const attempt = event.attempt ?? 1;
          const entry = tools.get(event.id);
          if (scenario.type === 'started' && attempt === 1) {
            const activity: BrowserScenarioActivity = {
              id: entry ?? id(), kind: 'browser-scenario', at: elapsed(),
              title: scenario.title, viewport: scenario.viewport, project: scenario.project,
              ...scenarioAttempt(scenario),
            };
            if (entry) updateTrace(trace.steps.map(step => step.id === entry ? activity : step));
            else {
              tools.set(event.id, activity.id);
              record(activity);
            }
          } else {
            updateTrace(trace.steps.map(step => step.kind === 'browser-scenario' && step.id === entry
              ? addScenarioEvent(step, attempt, scenario) : step));
          }
          if (scenario.type === 'started') updateLive(chatId, {
            status: 'Running browser scenario',
            ...(attempt > 1 && scenario.changes?.length ? { previewRevision: `${input.id}:${event.id}:${attempt}` } : {}),
          });
          break;
        }
        case 'dev_preview_ready':
          updateLive(chatId, { previewActive: true });
          if (visibleCodeSession.current === chatId) openDevPreview(chatId);
          break;
        case 'preview_draft':
          record({ id: id(), kind: 'preview-draft', at: elapsed(), source: traceText(event.source), error: event.error });
          break;
        case 'artifact_checked':
          record({ id: id(), kind: 'artifact-check', at: elapsed(), path: event.path,
            method: event.method, status: event.status, error: event.error });
          break;
        case 'document_updated': {
          const project = background ? `chat:${chatId}` : chat.worktree ?? chat.folder ?? `chat:${chatId}`;
          if (visibleSession.current === chatId) {
            const file = { project, path: event.path };
            const key = artifactPreviewKey(chatId, file);
            const saved = latestChats.current.find(item => item.id === chatId)?.artifactPreview;
            setLocalPreview(current => {
              if (current?.file.project === project && current.file.path === event.path) {
                return { ...current, updates: (current.updates ?? 0) + 1 };
              }
              return !chat.design && !current && saved && artifactPreviewKey(chatId, saved) === key
                ? { file, chatId, revision: key, focus: false, updates: 1 } : current;
            });
          }
          break;
        }
        case 'web_artifact_updated': {
          if (incognito || visibleSession.current !== chatId) break;
          const file = { project: `chat:${chatId}`, path: event.path };
          setPreviewTab(undefined);
          if (chat.design && /\.html?$/i.test(file.path)) updateChat(chatId,{artifactPreview:file});
          else showChatArtifact(chatId, file, false);
          break;
        }
        case 'chat_artifact_available':
        case 'artifact_available': {
          if (incognito) break;
          const project = background || event.type === 'chat_artifact_available' ? `chat:${chatId}` : turnFolder ?? `chat:${chatId}`;
          const artifactKey = JSON.stringify([project, event.path]);
          if (turnArtifacts.has(artifactKey)) break;
          turnArtifacts.add(artifactKey);
          const file = { project, path: event.path };
          append(chatId, { id: id(), kind: 'artifact', file, turnId: input.id });
          if (visibleSession.current === chatId && opensInArtifactPreview(file)) {
            if (chat.mode !== "code") setChanges(null);
            setPreviewTab(undefined);
            if (chat.design && /\.html?$/i.test(file.path)) updateChat(chatId,{artifactPreview:file});
            else showChatArtifact(chatId, file, false);
          }
          break;
        }
        case 'approval_requested':
          record({ id: `approval-${event.id}`, kind: 'approval', at: elapsed(), title: event.permission.title });
          updateLive(chatId, { permission: { id: event.id, ...event.permission }, status: 'Awaiting approval' });
          break;
        case 'approval_resolved':
          updateTrace(trace.steps.map(step => step.kind === 'approval' && step.id === `approval-${event.id}`
            ? { ...step, allowed: event.allowed } : step));
          break;
      }
    }

    try {
      const preferences = readWorkspacePreferences();
      if (background) {
        await storeChats(latestChats.current.map(item => item.id === chatId && !item.entries.some(e => e.id === input.id)
          ? { ...item, ...registerInput(item) } : item), active);
      }
      const completion = await runTurn(chatId, connection,
        { id: userEntry.id, prompt: chat.design && !incognito && !queuedQuestion ? wirePrompt + designBrief(chat.id) : wirePrompt, background, auto_workspace: chat.mode === 'code' && !incognito, continuation: source === 'continue', code_audit: chat.mode === 'code' && !incognito && preferences.codeAudit !== 'off', bypass_permissions: !!chat.bypassPermissions, plan: !incognito && chat.mode === 'code' && !!chat.plan && !chat.connection.chatOnly,
          preview: !incognito && chat.mode === 'code',
          design: !incognito && !!chat.design && (!input.output || input.output === 'design'), output: queuedQuestion ? undefined : input.output, personal_context: incognito ? undefined : personalContext(preferences, prompt),
          withheld_project_topics: incognito ? undefined : withheldTopicWords(prompt, preferences.suppressedTopics),
          web_search_mode: incognito ? undefined : workspacePreferences.webSearchMode,
          history_reference_off: !incognito && !referenceHistory.current,
          seen_connector_suggestions: incognito ? undefined : chat.entries.flatMap(entry =>
            entry.kind === 'connector-suggestion' ? [entry.suggestion.id] : []).slice(-512),
          attachment_ids: files.map(file => file.id),
          review_workspace: reviewWorkspace,
          selected_agent: !incognito && chat.skill?.kind === 'agent' ? chat.skill.id : undefined,
          decision: queuedQuestion ? { id: queuedQuestion.id, skip: source === 'skip' } : undefined },
        incognito || chat.skill?.kind === 'agent' ? null : chat.skill?.id ?? null,
        receive, incognito);
      flushText();
      if (completion.status === 'detached') {
        detached = true;
        updateLive(chatId, { status: 'Working in background', streamingReply: undefined });
        return true;
      }
      const { question: next, prepared, paused } = completion;
      if (!isCurrent()) return;
      if (next) record({ id: next.id, kind: 'question', at: elapsed() });
      updateTrace(trace.steps, next ? 'waiting' : paused ? 'paused' : prepared ? 'prepared' : 'complete');
      if ((prepared || paused) && !next) {
        updateChat(chatId, { queuePaused: true });
      }
      if (!incognito) setQuestions(items => ({ ...items, [chatId]: next }));
      if (next) append(chatId, { ...next, kind: 'decision' });
      const completed = response;
      const finishedAt = Date.now();
      const finishedInBackground = !incognito && !next && !isSessionVisible(chatId);
      updateChat(chatId, current => ({
        updatedAt: finishedAt,
        unreadResult: finishedInBackground || current.unreadResult,
        ...(!next && completed ? {
          entries: current.entries.map(entry => entry.id === completed && entry.kind === 'agent' ? { ...entry, complete: true } : entry),
        } : {}),
      }));
      updateLive(chatId, { status: prepared && !next ? 'Preparation complete' : 'Ready' });
      if (!earlyTitle || !round) requestTitle();
      return true;
    } catch (error) {
      flushText();
      if (!isCurrent()) return;
      const details = error instanceof Error ? error.message : String(error);
      const canceled = details === 'Turn canceled.';
      updateTrace(trace.steps, canceled ? 'canceled' : 'failed');
      updateLive(chatId, { status: canceled ? 'Stopped' : 'Interrupted' });
      updateChat(chatId, chat => ({ entries: chat.entries.filter(entry => entry.id !== auditId || entry.kind !== 'code-audit' || entry.status !== 'running') }));
      if (!canceled) append(chatId, { id: id(), kind: 'error', text: details });
      if (isEmptyReplyError(details)) {
        updateChat(chatId, { queuePaused: true });
        return;
      }
      if (source === 'decision' || source === 'skip' || source === 'review' || source === 'schedule' || source === 'continue') return;
      const unsaved = inputs.map(message => ({ ...message, id: id() }));
      updateChat(chatId, current => {
        if (source === 'draft' && unsaved.length === 1 && !current.prompt.trim() && !current.replies?.length && !current.attachments?.length) {
          return { prompt: input.text, replies: input.replies, attachments: input.files, output: input.output, budget: input.budget, queuePaused: true };
        }
        if (queuedQuestion) return { queuePaused: true };
        return { queued: [...unsaved, ...(current.queued ?? [])], queuePaused: true };
      });
    } finally {
      window.clearTimeout(waitingTimer);
      if (!detached) activeTurns.current.delete(chatId);
      steerRequests.current.delete(chatId);
      if (!detached && isCurrent()) updateLive(chatId, { running: false, outputEstimate: undefined, permission: null, steeringId: undefined, streamingReply: undefined, designActivity: undefined });
      if (!incognito) {
        if (chat.folder) void refreshDiff(chatId);
        setArtifactRevision(revision => revision + 1);
      }
    }
  }

  async function decision(chatId: string, allow: boolean, forSession = false) {
    const permission = live[chatId]?.permission;
    if (!permission) return;
    updateLive(chatId, { permission: null, status: allow ? 'Executing' : 'Declined' });
    try {
      await decide(chatId, permission.id, allow, forSession);
    } catch (error) {
      append(chatId, { id: id(), kind: 'error', text: String(error) });
    }
  }

  async function stop(chatId: string) {
    const plan = projectPlanning.current.get(chatId);
    if (plan) {
      plan.canceled = true;
      updateLive(chatId, { status: 'Stopping' });
      return;
    }
    const incognito = privateId.current === chatId;
    updateChat(chatId, { queuePaused: true });
    updateLive(chatId, { status: 'Stopping' });
    try {
      await cancelTurn(chatId, incognito);
    } catch (error) {
      if (!incognito || privateId.current === chatId) {
        updateLive(chatId, { status: 'Could not stop' });
        append(chatId, { id: id(), kind: 'error', text: String(error) });
      }
    }
  }

  useEffect(() => {
    if (!sessionVisible || exportNotice && exportNotice.chatId !== chat.id) setExportNotice(undefined);
  }, [chat.id, sessionVisible, exportNotice]);

  async function saveConversation() {
    if (exporting || !canExport) return;
    setExporting(true);
    setExportNotice(undefined);
    try {
      const entries = recoveredQuestion ? [...chat.entries, recoveredQuestion] : chat.entries;
      const saved = await exportConversation(chat.title, conversationMarkdown(chat.title, entries));
      if (saved) setExportNotice({ chatId: chat.id });
    } catch (error) {
      setExportNotice({ chatId: chat.id, error: error instanceof Error ? error.message : String(error) });
    } finally {
      setExporting(false);
    }
  }

  const dockAway = detached === chat.id;
  const agentsOpen = agentsVisible && sessionVisible && chat.mode === 'code' && !incognito;
  const agentRows = chat.mode === 'code' && (agentsOpen || state.running) ? sessionAgents(chat, state.running) : [];
  const toggleAgents = () => animatePanels(() => setAgentsVisible(value => !value));
  const contextOpen = contextVisible && sessionVisible && chat.mode === 'code' && !incognito;
  const workspacePanelOpen = contextOpen || agentsOpen || (!dockAway && changesOpen) || previewPanelOpen || sideChatOpen;
  const showRightPanel = workspacePanelOpen;
  async function detachDock() {
    if (!changesOpen || !chat.folder || !changes || dockTransfer.current) return;
    const file = localStorage.getItem('annacode/open-file/' + chat.id) ?? '';
    const workspace = chat.worktree ?? chat.folder;
    const session: DockSession = {
      sessionId: chat.id, title: chat.title, project: chat.folder, workspace,
      panes: changes.panes, review: selectedReview, file, archived: !!chat.archived,
      draft: readDocumentDraft(documentDraftKey(chat.id, workspace, file)),
    };
    dockTransfer.current = chat.id;
    setDetached(chat.id);
    try {
      await openWorkspaceWindow(session, () => {
        dockTransfer.current = undefined;
        setDetached(undefined);
        setChanges(current => current?.chatId === chat.id ? current : changes);
      });
    } catch (reason) {
      dockTransfer.current = undefined;
      setDetached(undefined);
      setMenuError(String(reason));
    }
  }

  const projectPanes = changesOpen && changes ? changes.panes : [];
  function revealCurrentProject() {
    if (!chat.folder) return;
    setMenuError('');
    void revealProject(chat.worktree ?? chat.folder).catch(error => setMenuError(String(error)));
  }
  const offerIncognito = empty && view === 'session' ? () => void enterIncognito() : undefined;
  const codePanels = {
    chat, panes: projectPanes, busy: state.running || picking || !!question, canPreview,
    previewOpen: devPreviewOpen, browserOpen, canExport, exporting,
    onPane: (pane: ProjectPane) => animatePanels(() => toggleProjectPane(pane)),
    onPreview: toggleDevPreview, onBrowser: canBrowse ? toggleBrowser : undefined,
    agentsOpen, agentCount: agentRows.filter(row => row.active).length, onAgents: incognito ? undefined : toggleAgents,
    onActivity: chat.entries.some(entry => ['trace', 'tool', 'thought', 'task-start'].includes(entry.kind)) ? showTaskActivity : undefined,
    onPlan: chat.archived || chat.connection.chatOnly ? undefined
      : () => updateChat(chat.id, { plan: !chat.plan, bypassPermissions: false }),
    onRevealProject: revealCurrentProject, onWorktree: () => void isolateCodeSession(chat),
    onExport: () => void saveConversation(), onIncognito: offerIncognito,
  };

  function renderPreview(chat: Chat, current: boolean) {
    const state = live[chat.id] ?? ready;
    const showDev = current ? hasDevPreview : parkedDock?.preview && hasDevPreview;
    return (current ? previewPanelOpen : showDev) ? <div className="changes-panel preview-stack">
        {current && (recentPages.length > 0 || sessionWebTabs.length > 0 || hasArtifactPreview && hasDevPreview) && <PreviewTabs pages={recentPages} web={sessionWebTabs}
          selected={activeWebTab?.id ?? browserPage?.id ?? (devPreviewOpen ? 'live' : 'artifact')}
          artifact={hasArtifactPreview && preview ? folderName(preview.file.path) : undefined} live={hasDevPreview}
          onNew={canBrowse ? () => addBrowserTab() : undefined} onClose={closeBrowserTab}
          onSelect={tab => setPreviewTab(tab === 'artifact' ? undefined : { chatId: chat.id, id: tab })} />}
      {current && hasArtifactPreview && preview && <ArtifactPanel key={preview.revision} visible={previewOpen} focusOnOpen={preview.focus && !splitChat}
        file={preview.file} updates={preview.updates} onClose={closePreview} onRefine={refineDesign}
        onHandoff={preview.file.project.startsWith('chat:') ? undefined : handoffDesign} />}
      {showDev && chat.folder && <DevPreviewPanel key={chat.worktree ?? chat.id} parked={!current} visible={current && devPreviewOpen} sessionId={chat.id} project={chat.folder} sourceRevision={state.previewRevision}
        projectName={projectActivity[chat.folder]?.name || folderName(chat.folder)}
        onRunning={previewActive => { if (state.previewActive !== previewActive) updateLive(chat.id, { previewActive }); }}
        panelMenu={<CodeWorkspaceMenu {...codePanels} label="Preview panels" />}
        canLaunchProfile={!state.running && !chat.plan && !questions[chat.id]}
        canSendFeedback={!!chat.connection.model.trim()}
        onSendFeedback={(text, image) => enqueue(chat, { id: id(), text, files: [image] })}
        onClose={() => {
          setDevPreviewChat(undefined);
          document.querySelector<HTMLElement>('.workspace-toolbar [aria-label="Workspace panels"]')?.focus({ preventScroll: true });
        }} onScreenshot={file => previewFile({ ...file, project: chat.worktree ?? file.project })} />}
        {current && browserPage && <BrowserPagePanel key={browserPage.id} page={browserPage} sessionId={chat.id} focusOnOpen={!!previewTab?.focus}
          onLive={canBrowse ? () => addBrowserTab(browserPage.url) : undefined} onClose={() => {
          setPreviewTab(undefined);
          window.requestAnimationFrame(() => document.getElementById(`browser-card-${browserPage.id}`)?.focus());
        }} />}
        {current && activeWebTab && <LiveBrowserPanel key={activeWebTab.id} tab={activeWebTab} focusAddress={!!previewTab?.focus}
          onTabStatus={status => updateBrowserTab(activeWebTab.id, status)} onNewTab={addBrowserTab}
          onClose={() => {
            setPreviewTab(undefined);
            window.requestAnimationFrame(() => document.querySelector<HTMLElement>('.workspace-toolbar [aria-label="Workspace panels"], .workspace-toolbar [aria-label="Browser"]')?.focus());
          }} />}
      </div> : null;

  }
  const dockPreview = renderPreview(chat, true);
  const combinedDock = chat.mode === 'code' && !!chat.folder && sessionVisible && !incognito;
  const hasProjectDock = !dockAway && (changesOpen || combinedDock && previewPanelOpen);
  const closeSidePane = () => animatePanels(() => setSideOpen(undefined));
  const sidePane = sideChatOpen ? <SideChat autoFocus={!splitChat} key={chat.id} thread={sideThreads[chat.id] ?? emptySideThread}
    onDraft={draft => updateSideThread(chat.id, current => ({ ...current, draft }))}
    onAsk={() => void askSideQuestion()} onClose={hasProjectDock ? undefined : closeSidePane}/> : null;
  function renderSession(chat: Chat, primary: boolean, projectIntro?: string) {
    const state = live[chat.id] ?? ready;
    const question = questions[chat.id];
    const copy = chatCopy(chat.entries, question?.prompt);
    const recoveredQuestion: Entry | null = question && !chat.entries.some(entry => entry.id === question.id)
      ? { ...question, kind: 'decision' } : null;
    const incognito = privateChat?.id === chat.id;
    const empty = chat.entries.length === 0 && !recoveredQuestion;
    const codeHome = empty && !projectIntro && !splitChat && !incognito && !chat.archived && chat.mode === 'code';
    const showStarterPrompts = empty && !incognito && chat.mode === 'chat' && !chat.design;
    const greeting = incognito ? 'You’re incognito' : chat.design ? 'What are we designing?' : showStarterPrompts && !chat.folder ? 'What should we try today?' : greetings[chat.greeting];
    const team = state.running && chat.mode === 'code' && !incognito
      ? sessionAgents(chat, true).filter(row => row.liveTurn && !row.step.verification) : [];
    const sessionTranscript = primary ? transcript : splitTranscript;
    const transcriptDesign = designTranscript(chat);
    const replies = completedReplies(chat.entries);
    const artifactCards = artifactCardsByTurn(chat.entries);
    return <section className="session" data-empty={empty || undefined} data-code-home={codeHome || undefined} data-session-mode={chat.mode}>
        <div className="transcript-shell">
          {exportNotice?.chatId === chat.id && <ExportNotice lang={copy.lang} error={exportNotice.error}
            onDismiss={() => setExportNotice(undefined)} />}
          <div className="transcript" ref={sessionTranscript} role="region" aria-label="Activity" tabIndex={0} onScroll={event => {
            const above = isAboveLatest(event.currentTarget);
            if (primary) {
              followLatest.current = !above;
              setShowLatest(above);
            } else {
              splitFollowLatest.current = !above;
              setShowSplitLatest(above);
              if (above) scrollPositions.current.set(chat.id, readingPosition(event.currentTarget));
              else scrollPositions.current.delete(chat.id);
            }
          }}>
            {!empty ? (
              <div className="activity-lane" key={chat.id}>
                {projectIntro && <ProjectDate at={chat.entries.find(entry => entry.kind === 'user')?.at ?? chat.updatedAt} />}
                <TurnEntries design={chat.design}
                  onDesignDraft={chat.design && !chat.archived && !state.running && !question && !chat.prompt.trim() && !chat.attachments?.length
                    ? prompt => {
                        updateChat(chat.id, current => current.prompt.trim() || current.replies?.length || current.attachments?.length ? {} : { prompt });
                        focusSessionInput(chat.id);
                      } : undefined}
                  revealAll={messageJump?.chatId === chat.id}
                  historyStart={(primary ? restorePosition.current : scrollPositions.current.get(chat.id))?.first}
                  deferHistory={!messageJump && (primary ? followLatest.current : !scrollPositions.current.has(chat.id))} live={state} insights={!incognito && workspacePreferences.sessionInsights !== false} code={chat.mode === "code"} entries={transcriptDesign.entries}
                  onSwitchWorkspace={chat.mode === 'code' && !incognito && !chat.archived && !state.running && !picking && !question
                    ? async (folder, draft) => {
                      if (folder === (chat.worktree ?? chat.folder)) return;
                      if (chat.worktree) {
                        await createChat('code', folder, draft, false, undefined, true);
                        return;
                      }
                      try {
                        if (await assignProject(chat, { kind: 'existing', folder, addIfMissing: true })) {
                          updateChat(chat.id, current => current.prompt.trim() || current.replies?.length || current.attachments?.length ? {} : { prompt: draft });
                          focusSessionInput(chat.id);
                        }
                      } catch (error) {
                        append(chat.id, { id: id(), kind: 'error', text: String(error) });
                      }
                    } : undefined}
                  onSearchFile={chat.mode === 'code' && chat.folder && !incognito && !chat.archived && !state.running
                    ? name => listProjectAttachments(chat.id, (chat.worktree ?? chat.folder)!, name, true) : undefined}
                  activeWorkspace={chat.worktree ?? chat.folder}
                  onContinue={!incognito && !chat.archived && !state.running && !question && !workspaceHasTurn(chat) ? text => {
                    void submitTurn(chat, { id: id(), text }, 'continue');
                  } : undefined}
                  onChanges={chat.folder && !incognito ? () => openChanges() : undefined}
                  onProjectLink={!incognito && chat.mode === 'code' && chat.folder ? (path, range) => openProjectLink(chat, path, range) : undefined}
                  render={entry => entry.kind === 'browser-page' ? <BrowserPageCard key={entry.id} page={entry} sessionId={chat.id}
                  selected={entry.id === browserPage?.id} onOpen={() => {
                    activatePane(chat);
                    if (closedPageTabs.has(entry.id)) setClosedPageTabs(previous => {
                      const next = new Set(previous);
                      next.delete(entry.id);
                      return next;
                    });
                    setPreviewTab({ chatId: chat.id, id: entry.id, focus: true });
                  }} />
                  : entry.kind === 'code-audit' ? <CodeAuditCard key={entry.id} entry={entry}
                    onFile={chat.folder && !incognito ? path => openProjectLink(chat, path) : undefined}
                    onDraft={chat.archived || incognito ? undefined : text => {
                      updateChat(chat.id, current => ({ prompt: [current.prompt.trimEnd(), text].filter(Boolean).join('\n\n') }));
                      focusSessionInput(chat.id);
                    }}
                    onChoice={entry.id === firstAudit?.id ? codeAudit => updateWorkspacePreferences({ codeAudit }) : undefined} />
                  : entry.kind === 'artifact' ? <div key={entry.id}>
                    {savedVisual === entry.id && !reduceMotion && <Suspense fallback={null}><div className="artifact-save-motion" inert aria-hidden="true">
                      <SavedFolder intro draggable={false} size={.4} variant="solid" items={[{ title: entry.file.path.split('/').at(-1) }]} />
                    </div></Suspense>}
                    {chat.design && !incognito && /\.html?$/i.test(entry.file.path) ? <DesignCard file={entry.file} count={entry.turnId ? transcriptDesign.counts.get(entry.turnId) : undefined}/> : <ArtifactCard compact file={entry.file} onPreview={file => previewFile(file, true)}
                      selected={previewOpen && preview?.file.project === entry.file.project && preview.file.path === entry.file.path} />}
                  </div> : <ActivityEntry design={chat.design} code={chat.mode === "code"} sessionId={chat.id} key={entry.id} entry={entry} status={state.status} streaming={state.streamingReply === entry.id} pending={!chat.archived && entry.id === question?.id}
                  onSideQuestion={canSideChat && (entry.kind === 'agent' || entry.kind === 'user' || entry.kind === 'chat-card') ? () => {
                    const text = entry.kind === 'chat-card' ? cardMarkdown(entry.card, entry.caption) : entry.text;
                    const anchor = { id: entry.id, role: entry.kind === 'user' ? 'You' : 'Agent', text: Array.from(text).slice(0, 800).join('') };
                    updateSideThread(chat.id, current => ({ ...current, anchor }));
                    setSideOpen(chat.id);
                  } : undefined} replyActions={replies.has(entry.id)} onRepeat={!chat.archived && replies.get(entry.id) && !question ? () => repeatRequest(chat, replies.get(entry.id)!) : undefined} onReview={chat.folder && !incognito ? openChanges : undefined}
                  onPreview={incognito ? undefined : file => previewFile(file, true)} onHistoryLink={incognito ? undefined : openHistoryMessage}
                  onProjectLink={!incognito && chat.mode === 'code' && chat.folder ? (path, range) => openProjectLink(chat, path, range) : undefined}
                  historySource={historySource?.chat_id === chat.id && historySource.message_id === entry.id ? historySource : undefined}
                  onVisualFollowUp={chat.archived ? undefined : text => {
                    updateChat(chat.id, current => ({ prompt: [current.prompt.trimEnd(), text].filter(Boolean).join('\n\n') }));
                    focusSessionInput(chat.id);
                  }}
                  onQuizProgress={chat.archived || entry.kind !== 'chat-card' || entry.card.kind !== 'quiz' ? undefined : progress =>
                    updateChat(chat.id, current => ({ entries: current.entries.map(item =>
                      item.kind === 'chat-card' && item.id === entry.id ? { ...item, quizProgress: progress } : item) }))}
                  onSaveSkill={incognito || chat.archived || entry.kind !== 'chat-card' || entry.card.kind !== 'skill_proposals' ? undefined : async draft => {
                    await saveSkillProposal(draft);
                    updateChat(chat.id, current => ({ entries: current.entries.map(item =>
                      item.id === entry.id && item.kind === 'chat-card'
                        ? { ...item, savedSkills: [...new Set([...(item.savedSkills ?? []), draft.name])] } : item) }));
                  }}
                  onSaveVisual={incognito || chat.archived || entry.kind !== 'chat-card' ? undefined : async (title, html) => {
                    const file = await saveVisualArtifact(chat.id, title, html);
                    const artifactId = id();
                    append(chat.id, { id: artifactId, kind: 'artifact', file });
                    setSavedVisual(artifactId);
                    setArtifactRevision(revision => revision + 1);
                    previewFile(file, true);
                    return file;
                  }}
                  onReviewConnector={connector => navigate('plugins', chat.id, undefined, connector)}
                  onDismissConnector={entryId => updateChat(chat.id, current => ({
                    entries: current.entries.map(item => item.kind === 'connector-suggestion' && item.id === entryId
                      ? { ...item, dismissed: true } : item),
                  }))}
                  artifactCards={entry.kind === 'agent' && entry.artifactDelivery ? artifactCards.get(entry.artifactDelivery.turnId) : undefined}
                  onScenarioSaved={source => updateChat(chat.id, current => ({
                    entries: current.entries.map(item => item.kind === 'trace' && item.id === entry.id
                      ? { ...item, steps: item.steps.map(step => step.kind === 'browser-scenario' && step.source === source
                        ? { ...step, saved: true } : step) } : item),
                  }))} />} />
                {team.length > 1 && <div className="agent-tree">
                  <strong>{copy.lang === 'ru' ? 'Запущено агентов · ' + team.length : team.length + ' agents launched'}</strong>
                  <ul>{team.map(({key,step}) => <li key={key}>{step.title}</li>)}</ul>
                </div>}
                <ApprovalDialog copy={copy} permission={state.permission} onDecide={(allow, forSession) => void decision(chat.id, allow, forSession)} />
                {recoveredQuestion && <ActivityEntry entry={recoveredQuestion} pending={!chat.archived} />}
              </div>
            ) : (
              <div className="empty-lane tab-reveal" key={chat.id}>
                {projectIntro ? <div className="project-welcome"><ProjectDate at={chat.updatedAt} /><p>{primary ? 'Welcome to this project. Ask a question or describe what you want to get done.' : projectIntro}</p>{primary && <p>{projectIntro}</p>}</div>
                  : splitChat ? <p className="split-empty-session">Start this Code session</p>
                  : codeHome ? <header className="code-home-heading">
                  <span className="code-home-mark"><WorkspaceMark code /></span>
                  <h1>{codeGreeting}</h1>
                </header> : showStarterPrompts && !chat.folder ? (
                  <h1 className="workspace-empty chat-greeting" aria-label={greeting}>
                    <ArcadePixel key={chat.id} text={greeting} animate={reduceMotion ? 'none' : 'type'}
                      speed={1.8} pixelSize={2.5} gap={0.6} palette={['transparent', 'var(--greeting-pixel)']} />
                  </h1>
                ) : <EmptyState key={chat.id} className="workspace-empty" title={greeting}
                  titleContent={<ArcadePixel key={chat.id} text={greeting} animate={reduceMotion ? 'none' : 'type'}
                    speed={1.8} pixelSize={2.5} gap={0.6} palette={['transparent', 'var(--greeting-pixel)']} />}
                  description={chat.design && !incognito ? chat.folder ? 'Describe a prototype to create in ' + folderName(chat.folder) + '.' : 'Describe a prototype to preview beside this chat.' : incognito ? 'This chat is cleared when you close it and stays out of AnnaCode history and search.' : 'Tell me what you’re building, fixing, or figuring out.'}
                  icon={incognito ? <Ghost size={24} aria-hidden="true" /> : <WorkspaceMark />}
                  action={incognito || chat.archived || chat.folder ? undefined : <>
                    <Button variant="secondary" onClick={() => chatMenuAction(chat.id, 'choose-project')} disabled={picking}>
                      <FolderOpen size={15} aria-hidden="true" />Choose project
                    </Button>
                    <Button variant="ghost" onClick={() => chatMenuAction(chat.id, 'create-project')} disabled={picking}>
                      <FolderPlus size={15} aria-hidden="true" />New project
                    </Button>
                  </>} />}
                {codeHome && <>
                  <CodeWaitingSessions sessions={waitingCode} onOpen={(target, questionId) => {
                    select(target.id, target.mode);
                    if (questionId) setMessageJump({ chatId: target.id, messageId: questionId });
                  }} />
                  <CodeActivity chats={chats} />
                </>}
              </div>
            )}
          </div>
          {!incognito && <TranscriptRail entries={chat.entries} transcript={sessionTranscript} />}
          {(primary ? showLatest : showSplitLatest) && question && !state.running && !chat.archived ?
            <Button className="jump-latest needs-jump" type="button" size="sm" variant="secondary" onClick={() => {
              const panel = sessionTranscript.current?.closest('.session')?.querySelector<HTMLElement>('.composer-decision');
              panel?.querySelector<HTMLButtonElement>('.decision-close[aria-expanded=false]')?.click();
              panel?.focus({preventScroll:true});
              panel?.scrollTo({top:0, behavior:reduceMotion?'instant':'smooth'});
              sessionTranscript.current?.scrollTo({top:sessionTranscript.current.scrollHeight,behavior:reduceMotion?'instant':'smooth'});
            }}>{copy.needed} <ArrowDown size={14}/></Button>
          : (primary ? showLatest : showSplitLatest) && <Button className="jump-latest" type="button" size="sm" variant="secondary" aria-label="Jump to latest message"
            title="Jump to latest message" onClick={() => {
              const element = sessionTranscript.current;
              if (!element) return;
              element.focus({ preventScroll: true });
              element.scrollTo({ top: element.scrollHeight,
                behavior: reduceMotion ? 'instant' : 'smooth' });
            }}><ArrowDown size={16} aria-hidden="true" /></Button>}
        </div>
        {chat.archived ? <div className="archived-session" aria-label="Archived Code session" role="region">
          <span><Archive size={16} aria-hidden="true" />Archived session</span>
          <Button size="sm" variant="secondary" disabled={loadingCatalog || picking}
            onClick={() => chatMenuAction(chat.id, 'restore')}>Restore session</Button>
        </div> : <Composer transcript={sessionTranscript} key={chat.id} focusOnMount={primary && !splitChat} chat={chat} codeHome={codeHome} live={state} disabled={loadingCatalog || picking || creating.current.has(chat.id)} storageError={!incognito && storageError} incognito={incognito}
          connections={incognito ? [] : chats}
          onBranch={() => openChanges()}
          onWorktreeChange={chat.mode === 'code' && chat.folder && !chat.worktree && !chat.entries.length && !chat.connection.chatOnly
            ? useWorktree => { setMenuError(''); updateChat(chat.id, { useWorktree }); } : undefined}
          onProject={incognito ? undefined : action => chatMenuAction(chat.id, action)} onComposerSettings={() => openSettings('composer', undefined, chat.id)}
          sources={workspacePreferences} onSourcePreferences={updateWorkspacePreferences}
          onSourceSettings={(tab, trigger) => openSettings(tab, trigger, chat.id)} onManagePlugins={() => navigate('plugins')}
          projectName={chat.folder ? projectActivity[chat.folder]?.name : undefined} question={state.running ? undefined : question} onPlan={mode => updateChat(chat.id, { plan: mode === 'plan', bypassPermissions: mode === 'bypass' })} onOutput={output => updateChat(chat.id, { output })}
          onClearSkill={() => updateChat(chat.id, { skill: undefined })}
          preferences={composerPreferences} onReplies={replies => updateChat(chat.id, { replies: replies.length ? replies : undefined })} onDraft={(prompt, consumedSuggestion) => updateChat(chat.id, consumedSuggestion ? { prompt, consumedSuggestion } : { prompt })}
          showStarterPrompts={showStarterPrompts} onStarter={starter => updateChat(chat.id, { starter })} onUseSkill={(skill, prompt) => updateChat(chat.id, prompt === undefined ? { skill } : { skill, prompt })}
          onAttachments={attachments => updateChat(chat.id, { attachments })} onSend={(text, immediate, inChat) => sendDraft(inChat ? { ...chat, output: 'chat' } : chat, text, immediate)}
          onContext={() => { activatePane(chat); animatePanels(() => setContextVisible(v => !v)); }}
          team={team} onOpenAgents={() => { activatePane(chat); animatePanels(() => setAgentsVisible(true)); }}
          onBudget={budget => updateChat(chat.id, { budget })}
          onBudgetResume={!question && !state.running && !workspaceHasTurn(chat) ? async (text, budget) => {
            return !!await submitTurn(chat, { id: id(), text, budget }, 'continue');
          } : undefined}
          onAnswer={(questionId, choice) => answerQuestion(chat, questionId, choice)} onSendNow={() => void sendNow(chat)}
          onQueued={(input, edit) => updateQueued(chat, input, edit)}
          onStop={() => void stop(chat.id)} onModel={model => updateChat(chat.id, current => selectComposerModel(current, model))}
          onModelSettings={trigger => openSettings('models', trigger, chat.id)} />}
        {incognito && <p className="incognito-note">Messages go to the selected model. Its provider’s data policies apply.</p>}
      </section>;
  }

  const projectRoot = selectedProject && chats.find(item =>
    item.id === projectActivity[selectedProject]?.rootChatId && item.folder === selectedProject && !item.archived);
  const related = projectRoot && workspacePreferences.referenceHistory
    ? chats.filter(item => item.id !== projectRoot.id && !item.archived && item.entries.some(entry => entry.kind === 'user'))
      .sort((a, b) => chatActivityAt(b) - chatActivityAt(a)).slice(0, 25) : [];
  const projectName = selectedProject ? projectActivity[selectedProject]?.name || folderName(selectedProject) : '';
  const relatedTitles = related.filter(item => item.title.toLocaleLowerCase().includes(projectName.toLocaleLowerCase()));
  const projectWelcome = !workspacePreferences.referenceHistory ? 'Ask a question or outline the first task.'
    : !related.length ? 'There are no recent conversations to reference. What would you like to work on first?'
    : !relatedTitles.length ? 'No matching titles in your recent conversations. What would you like to work on first?'
    : 'Found a matching title in your recent conversations. You can reopen it or start a new task.';

  return (
    <ReducedWorkspaceMotion.Provider value={!!reduceMotion}>
    <MotionConfig reducedMotion={workspacePreferences.motion === 'reduced' ? 'always' : 'user'}>
    <div className="workbench" data-middle={splitChat && workspacePanelOpen || undefined}
      onDragStart={event => {
        const source = (event.target as HTMLElement).closest<HTMLElement>('[data-code-drag]');
        if (!source) return;
        const id = source.dataset.codeDrag;
        if (!id || id === primaryChat.id || !sessionVisible || chat.mode !== 'code' || chat.archived) return event.preventDefault();
        event.dataTransfer.setData('application/x-annacode-session', id);
        event.dataTransfer.effectAllowed = 'move';
        setDragSession(id);
      }}
      onDragEnd={() => setDragSession(undefined)}
      onDragOver={event => {
      if (!event.dataTransfer.types.includes('Files')) return;
      event.preventDefault();
      event.dataTransfer.dropEffect = 'none';
    }} onDrop={event => {
      if (event.dataTransfer.types.includes('Files')) event.preventDefault();
    }} data-code-session={(sessionVisible && chat.mode === "code") || undefined} data-sidebar-hidden={sidebarHidden || incognito || undefined} data-incognito={incognito || undefined} data-changes-open={showRightPanel || undefined} data-preview-open={previewOpen || undefined} data-dev-preview-open={devPreviewOpen || undefined} data-browser-open={browserOpen || undefined}>
      {dragSession && <div className="session-drop" onDragOver={event => {
        event.preventDefault();
        event.dataTransfer.dropEffect = 'move';
        event.currentTarget.dataset.over = 'true';
      }} onDragLeave={event => delete event.currentTarget.dataset.over}
        onDrop={event => {
          event.preventDefault();
          setDragSession(undefined);
          if (event.dataTransfer.getData('application/x-annacode-session') !== dragSession) return;
          setDropRevision(n => n + 1);
          openSplit(dragSession);
        }}><span>{splitChat ? 'Replace right session' : 'Open in Split-screen'}</span></div>}
      {!sidebarHidden && !incognito && <PanelDivider side="left"/>}
      {showRightPanel && <PanelDivider side="right"/>}
      {incognito ? <header className="incognito-toolbar">
        <h1><Ghost size={17} aria-hidden="true" />Incognito chat</h1>
        <Button type="button" size="sm" variant="ghost" aria-label="Close incognito chat" title="Close incognito (⌘/Ctrl+Shift+I)"
          onClick={leaveIncognito}><X size={18} aria-hidden="true" /></Button>
      </header> : <>
      <WorkspaceToolbar chat={chat} data={chatMenu} onOpenProject={openProject}
        codeActions={<>
          {!incognito && !!codePanels.agentCount && <Button variant="ghost" size="sm" aria-label="Running agents"
            aria-pressed={agentsOpen} title="Running agents" onClick={toggleAgents}>
            <Network size={15}/>{codePanels.agentCount}
          </Button>}
          {canPreview && <Button className="toolbar-icon" variant="ghost" size="sm" aria-label="Toggle preview" title="Toggle preview (⌘/Ctrl+Shift+P)"
            aria-pressed={devPreviewOpen} onClick={toggleDevPreview}><Play size={16} aria-hidden="true" />
            {devPreviewOpen && state.previewActive && <span className="code-preview-indicator" title="Development server running" />}
          </Button>}
          <CodeWorkspaceMenu {...codePanels} onSplit={chat.archived ? undefined : () => setSplitPickerFor(primaryChat.id)} splitOpen={!!splitChat} />
        </>} view={view} sidebarHidden={sidebarHidden} canBack={canBack} canForward={canForward}
        busy={state.running || picking} canExport={canExport} exporting={exporting} changesOpen={changesOpen} attention={attention}
        browserOpen={browserOpen} onBrowser={canBrowse ? toggleBrowser : undefined}
        onSidebar={toggleSidebar} onHistory={traverseHistory} onSearch={openSearch} onMode={switchMode}
        onChatAction={action => chatMenuAction(chat.id, action)} onChanges={() => changesOpen ? closeChanges() : openChanges()}
        onRevealProject={revealCurrentProject} onExport={codePanels.onExport}
        onIncognito={offerIncognito} />
      <Sidebar activity={projectActivity} onProjectAction={manageProject} onNewProject={() => { setProjectError(''); setCatalogProjectOpen(chat.mode === 'code' ? 'code' : 'hub'); }}
        onOpenProject={openProject} selectedProject={selectedProject}
        onStartArtifact={(output, draft) => void createChat('chat', selectedProject, draft, output === 'design', output)} onNewProjectChat={folder => void createChat('code', folder)} chats={chats} current={chat} view={view} live={live} questions={questions} hidden={sidebarHidden}
        onSelect={chatId => splitChat && (chatId === splitId || chatId === primaryChat.id) ? focusSessionInput(chatId) : select(chatId, chat.mode)}
        onNew={() => createChat()} onSearch={openSearch} onNavigate={navigate}
        onChatAction={chatMenuAction} data={chatMenu} profileName={workspacePreferences.profileName} theme={theme} onThemeChange={changeAppearance}
        onSettings={() => openSettings('appearance')} updateNotice={updates.phase === 'available' ? `Update available · ${updates.available}` : updates.phase === 'installed' ? 'Update ready to apply' : undefined}
        onUpdates={() => openSettings('updates')} onKeyboardShortcuts={() => openSettings('shortcuts')}
        onModelSettings={() => openSettings('models')} />
      </>}
      {!sessionVisible ? view === 'design' ? <DesignHome chats={chats} projects={catalogFolders.filter(p=>!projectActivity[p]?.removed)} project={selectedProject}
        start={(title,folder,data)=>void createChat('chat',folder||undefined,'',true,undefined,false,{title,data})}
        open={id=>select(id,'chat')}/> : view === 'projects' && selectedProject ? (
        <ProjectHub key={'project-route:' + selectedProject} displayName={projectActivity[selectedProject]?.name} project={selectedProject} chats={chats.filter(item => item.folder === selectedProject)}
          busy={picking || loadingCatalog} memoryRevision={artifactRevision} onBack={() => navigate('projects')}
          settingsRequest={projectSettingsRequest?.folder === selectedProject ? projectSettingsRequest : undefined}
          onSettingsOpened={() => setProjectSettingsRequest(undefined)}
          onManage={action => manageProject(selectedProject, action)} onRename={name => renameProject(selectedProject, name)} connections={chats} threadModel={projectActivity[selectedProject]?.threadModel}
          onCoordinatorModel={model => { if (projectRoot) updateChat(projectRoot.id, current => selectComposerModel(current, model)); }}
          onThreadModel={threadModel => setProjectActivity(items => ({ ...items, [selectedProject]: { ...items[selectedProject], threadModel } }))}
          onModelSettings={() => openSettings('models')}
          schedules={projectSchedules.filter(task => task.folder === selectedProject)} onToggleSchedule={toggleSchedule}
          scheduledWakeups={wakeupSupported ? { enabled: !!wakeups, error: wakeupError, toggle: toggleScheduledWakeups } : undefined}
          root={projectRoot || undefined} related={relatedTitles} live={live}
          startWithContext={projectContextStart === selectedProject}
          conversation={projectRoot ? renderSession(projectRoot, true, projectWelcome) : undefined}
          renderThread={thread => renderSession(thread, false, 'Give this task its own history and use the shared project context.')}
          onNewThreads={drafts => createProjectThreads(selectedProject, drafts)}
          onOpenThread={thread => navigate('session', thread.id)}

          onNew={() => void createChat(chat.mode, selectedProject)}
          onDesign={() => navigate('design',chat.id,selectedProject)}
          onChat={item => select(item.id, item.mode)} onHistoryLink={openHistoryMessage} onFiles={() => navigate('artifacts', chat.id, selectedProject)} onScreenshot={previewFile} />
      ) : (
        <SidebarPage live={live} chats={chats} onNavigate={navigate} onSelect={select} onProjectAction={manageProject} onRenameProject={renameProject} key={view} view={view} projects={catalogFolders.filter(p=>!projectActivity[p]?.removed)} activity={projectActivity} projectError={projectError} chat={chat} picking={picking || state.running} artifactRevision={artifactRevision}
          project={selectedProject} connector={selectedConnector} onPreview={previewFile}

          onStartArtifact={(output, draft) => void createChat('chat', selectedProject, draft, output === 'design', output)}
          onOpenProject={openProject} onPickProject={openFolderFromProjects}
          onNewProject={() => { setProjectError(''); setCatalogProjectOpen('hub'); }} onPinProject={pinProject} onSettings={() => openSettings('models')}
          onExtensions={() => navigate('plugins')} onUseSkill={skill => {
            updateChat(chat.id, skill.kind === 'agent' ? { skill, output: undefined } : { skill });
            navigate('session');
          }}
          onDeactivate={folder => setChats(items => items.map(item => item.skill?.folder === folder ? { ...item, skill: undefined } : item))} />
      ) : chat.design && !incognito ? <Studio key={'design:'+chat.id} chat={chat} back={()=>navigate('design')} change={patch=>updateChat(chat.id,patch)}
        attach={()=>chatMenuAction(chat.id,'choose-project')} preview={file=>previewFile(file,false)}>{renderSession(chat,true)}</Studio> : <SessionLayout dropRevision={dropRevision} activeId={chat.id} onActivate={activatePane}
        primary={{ chat: primaryChat, project: primaryChat.folder ? projectActivity[primaryChat.folder]?.name || folderName(primaryChat.folder) : undefined,
          content: renderSession(primaryChat, true) }}
        secondary={splitChat ? { chat: splitChat, project: splitChat.folder ? projectActivity[splitChat.folder]?.name || folderName(splitChat.folder) : undefined,
          content: renderSession(splitChat, false) } : undefined} onClose={closeSplit} />}
      {menuError && <p className="activity-error incognito-error" role="alert">{menuError}</p>}
      {privateError && <p className="activity-error incognito-error" role="alert">{privateError}</p>}
      {splitPickerPrimary && <SessionSplitPicker key={splitPickerPrimary.id} primary={splitPickerPrimary} chats={chats}
        activity={projectActivity} onSelect={openSplit} onClose={() => setSplitPickerFor(undefined)} />}
      <WorkspaceSearch live={live} key={'search:' + searchRevision} open={searchOpen && searchAvailable} chats={chats} projects={projects} activity={projectActivity}
        onClose={() => setSearchOpen(false)} onChat={target => select(target.id, target.mode)} onMessage={anchor => {
          const opened = openHistoryMessage(anchor);
          if (opened) searchMessage.current = anchor;
          return opened;
        }}
        onProject={openProject} onArtifact={file => { navigate('artifacts'); previewFile(file, false); }}
        onPage={navigate} onNew={() => void createChat()} returnFocus={returnSearchFocus} />
      {projectAction && <ProjectActionDialog key={projectAction.folder} name={projectActivity[projectAction.folder]?.name || folderName(projectAction.folder)}
        close={() => setProjectAction(undefined)} remove={() => {
          const {folder} = projectAction;
          setProjectActivity(items => ({ ...items, [folder]: { ...items[folder], removed: true } }));
          if (selectedProject === folder) navigate('projects');
          setProjectAction(undefined);
        }} />}
      {catalogProjectOpen && <ProjectDialog activity={projectActivity} projects={projects} current={null} create
        onClose={() => setCatalogProjectOpen(false)} onCreate={() => undefined}
        onProject={request => assignProject(newChat(chat, catalogProjectOpen === 'code' ? 'code' : chat.mode), request, true)} />}
      {gitRequest && <GitHubInstaller initial={gitRequest.initial} ru={/[а-яё]/iu.test(gitRequest.text)}
        onClose={() => setGitRequest(undefined)} onInstalled={(plugin, source) => {
          const { chatId, text } = gitRequest;
          setGitRequest(undefined);
          const at = Date.now();
          const inputId = id();
          const status = /[а-яё]/iu.test(text)
            ? plugin.enabled ? 'Расширение доступно во всех проектах AnnaCode.' : 'Расширение установлено и выключено. Проверьте его и включите в Plugins.'
            : plugin.enabled ? 'Available across AnnaCode projects.' : 'Installed and disabled. Review and enable it in Plugins.';
          const manifest = source.path.split('/').map(encodeURIComponent).join('/');
          const reply = status + ' [' + source.repo + ' · ' + source.sha.slice(0, 8) + '](https://github.com/' + source.repo + '/blob/' + source.sha + '/' + manifest + ')';
          updateChat(chatId, current => ({
            prompt: '', updatedAt: at,
            entries: [...current.entries, { kind: 'user', id: inputId, text, at, model: current.connection.model },
              { kind: 'agent-message', id: id(), text: reply, at, replyTo: inputId }],
          }));
        }}/>}
      {connectionRequest && <ServiceDirectory plugins={[]} term="" busy={false} proposal={connectionRequest}
        onDismiss={() => setConnectionRequest(undefined)} onConnected={() => {
          const { chatId, text, service } = connectionRequest;
          const at = Date.now();
          const inputId = id();
          const reply = /[а-яё]/iu.test(text)
            ? `${service.name} подключён для всех проектов AnnaCode. Управление инструментами — Plugins → Connectors.`
            : `${service.name} is connected across AnnaCode projects. Manage tools in Plugins → Connectors.`;
          updateChat(chatId, current => ({
            prompt: '', updatedAt: at,
            entries: [...current.entries, { kind: 'user', id: inputId, text, at, model: current.connection.model },
              { kind: 'agent-message', id: id(), text: reply, at, replyTo: inputId }],
          }));
        }}/>}
      <SettingsDialog key={'settings:' + settingsRevision} tab={panel === 'settings' && (view !== 'session' || !state.permission) ? settingsTab : null}
        updates={updates} restartBusy={incognito || Object.values(live).some(session => session.running)}
        chat={configuredChat} chats={chats} busy={!!live[configuredChat.id]?.running} incognito={incognito} preferences={workspacePreferences} theme={theme} composer={composerPreferences}
        onTab={setSettingsTab} onClose={() => setPanel(null)} onTheme={changeAppearance} onPreferences={updateWorkspacePreferences}
        onComposer={value => { setComposerPreferences(value); storeComposerPreferences(value); }} onModel={updates => updateChat(configuredChat.id, updates)}
        onUsePluginSkill={skill => {
          updateChat(configuredChat.id, skill.kind === 'agent' ? { skill, output: undefined } : { skill });
          setPanel(null);
          navigate('session', configuredChat.id);
        }}
        onDeactivatePlugin={folder => setChats(items => items.map(item => item.skill?.folder === folder ? { ...item, skill: undefined } : item))}
        onPlugins={() => { setPanel(null); navigate('plugins'); }} onIncognito={() => { setPanel(null); void enterIncognito(); }}
        onRestoreFocus={() => {
          const trigger = settingsTrigger.current;
          if (document.querySelector('[role="dialog"][data-state="open"]')) return;
          const target = trigger?.isConnected && trigger !== document.body ? trigger
            : document.querySelector<HTMLElement>('.sidebar-account button[aria-haspopup="menu"], .session textarea');
          target?.focus({ preventScroll: true });
        }} />
      {dockAway && sessionVisible && !incognito && <div className="detached-indicator">
        <Button size="sm" variant="secondary" onClick={() => void returnWorkspaceWindow().catch(reason => setMenuError(String(reason)))}>
          Return workspace
        </Button>
      </div>}
      {(workspacePanelOpen || (splitChat && parkedDock)) && <div className="changes-panel workspace-dock" hidden={!workspacePanelOpen} data-owner={chat.id}>
      {contextOpen && <SessionContext chat={chat} live={state} onClose={() => animatePanels(() => setContextVisible(false))}/>}
      {agentsOpen && <AgentsPanel title={chat.title} key={chat.id} session={chat.id} rows={agentRows}
        onRouting={trigger => openSettings('agents', trigger, chat.id)}
        turn={activeTurns.current.get(chat.id)} onClose={toggleAgents} onReview={openChanges}/>}
      {(!combinedDock || dockAway) && dockPreview}
      {!hasProjectDock && sidePane}
      {(splitChat ? [primaryChat, splitChat] : [primaryChat]).map(owner => {
        const current = owner.id === chat.id;
        if (current ? !hasProjectDock : owner.id !== parkedDock?.chatId || !owner.folder || owner.id === detached) return null;
        return <ChangesPanel hidden={!current} ownerName={splitChat ? owner.title : undefined}
        preview={current ? (combinedDock ? dockPreview : undefined) : renderPreview(owner, false)} sideChat={current ? sidePane : undefined}
        fileRequest={current && fileRequest?.chatId === owner.id ? fileRequest : undefined} onFileRequest={consumeFileRequest}
        onCloseSideChat={closeSidePane} onCloseTerminal={() => animatePanels(() => toggleProjectPane('terminal'))}
        onDetach={changesOpen && chat.mode === 'code' && isTauri() && !detached ? () => void detachDock() : undefined}
        panes={chat.mode === "code" ? (current ? projectPanes : parkedDock?.panes) : undefined} key={owner.id} project={owner.folder!} workspace={(owner.worktree ?? owner.folder)!} consoleAvailable={chat.mode === "code" && !chat.archived} sessionId={owner.id} selection={current ? selectedReview : ""} choices={current ? reviewChoices : []} state={live[owner.id] ?? ready}
        discussion={current && chat.mode === 'code' ? {
          comments: chat.diffComments ?? [],
          readOnly: !!chat.archived,
          canSend: canSendDiffComment(chat),
          onAdd: (anchor, text) => updateChat(chat.id, current => ({
            diffComments: [...(current.diffComments ?? []), { id: id(), anchor, text }],
          })),
          onRemove: commentId => updateChat(chat.id, current => ({
            diffComments: current.diffComments?.filter(comment => comment.id !== commentId),
          })),
          onSend: comment => sendDiffComment(chat, comment),
        } : undefined}
        onSelect={openChanges} onClose={() => animatePanels(closeChanges)} onRefresh={() => void refreshDiff(owner.id)} />;
      })}
      </div>}
      {chatAction && actionChat && (chatAction.action === 'new-group'
        ? <GroupDialog key={'group:'+actionChat.id} groups={groups} onClose={() => setChatAction(null)} onCreate={name => {
          updateChat(actionChat.id, { group: name });
          setChatAction(null);
        }} />
        : chatAction.action === 'delete'
        ? <ChatActionDialog key={'delete:'+actionChat.id} chat={actionChat}
          onClose={() => setChatAction(null)} onConfirm={confirmChatAction} />
        : <ProjectDialog activity={projectActivity} key={`${actionChat.id}:${chatAction.action}`} projects={projects} current={actionChat.folder} create={chatAction.action === 'create-project'}
          onClose={() => setChatAction(null)} onCreate={() => setChatAction({ id: actionChat.id, action: 'create-project' })}
          onProject={request => assignProject(actionChat, request)} />)}
    </div>
    </MotionConfig>
    </ReducedWorkspaceMotion.Provider>
  );
}

const themeKey = 'agent-harness/theme';
const systemTheme = window.matchMedia('(prefers-color-scheme: dark)');

function readTheme(): ThemePreference {
  try {
    const value = localStorage.getItem(themeKey);
    if (value === 'dark' || value === 'light') return value;
  } catch { /* Default to system appearance. */ }
  return 'system';
}

function resolveTheme(theme: ThemePreference) {
  return theme === 'system' ? (systemTheme.matches ? 'dark' : 'light') : theme;
}

function applyTheme(theme: ThemePreference) {
  document.documentElement.dataset.theme = resolveTheme(theme);
}

let themeTransition: ViewTransition | undefined;
let themeRequest = 0;

// UIArc's Reveal transition starts at the button that selected the new appearance.
function revealTheme(theme: ThemePreference, trigger: HTMLElement) {
  const root = document.documentElement;
  const next = resolveTheme(theme);
  const request = ++themeRequest;
  themeTransition?.skipTransition();
  if (root.dataset.theme === next || !document.startViewTransition
      || root.dataset.motion === 'reduced' || window.matchMedia('(prefers-reduced-motion: reduce)').matches) {
    applyTheme(theme);
    return;
  }

  const bounds = trigger.getBoundingClientRect();
  const x = bounds.left + bounds.width / 2;
  const y = bounds.top + bounds.height / 2;
  const radius = Math.hypot(Math.max(x, innerWidth - x), Math.max(y, innerHeight - y));
  root.style.setProperty('--theme-x', `${x}px`);
  root.style.setProperty('--theme-y', `${y}px`);
  root.style.setProperty('--theme-radius', `${radius}px`);
  root.dataset.themeMotion = 'reveal';

  const transition = document.startViewTransition(() => {
    if (themeRequest === request) applyTheme(theme);
  });
  themeTransition = transition;
  void transition.ready.catch(() => undefined);
  void transition.finished.then(() => {
    if (themeTransition !== transition) return;
    themeTransition = undefined;
    delete root.dataset.themeMotion;
  });
}

const initialWorkspacePreferences = readWorkspacePreferences();
applyWorkspaceAppearance(initialWorkspacePreferences);
const initialTheme = readTheme();
applyTheme(initialTheme);
const root = createRoot(document.getElementById('root')!);
if (Reflect.get(globalThis, '__annacodeDetachedWorkspace') || location.hash === '#workspace-dock') {
  root.render(<DetachedWorkspace />);
} else {
  void restoreChats().then(initial => root.render(<App initial={initial} />));
}
