import { replyPrompt, type MessageReply } from '../message-replies';
import { SelectionReplies } from './selection-replies';
import { chatCopy, chatStatus } from '../chat-language';
import { pauseLabel, readBudget, type ModelBudget } from '../budget';
import { BudgetPauseCard, PauseSettings } from './turn-budget';
import { designLine, operational, stageStatus } from '../agent-stage';
import { AgentLiveLine } from './agent-stage';
import { AgentProgress, type sessionAgents } from './agents-panel';
import { SkillGlyph } from './skill-glyph';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { FileOutput, Monitor, SendHorizontal, CornerDownLeft, ArrowUpRight, Check, ChevronDown, ChevronRight, Clock3, Code2, Coffee, FolderOpen, FolderPlus, GitBranch, GitMerge, GraduationCap, Keyboard, ListTodo, Mic, Paperclip, PenLine, Pencil, Plus, Shield, Sparkles, Square, Terminal, X } from 'lucide-react';
import { useEffect, useId, useLayoutEffect, useRef, useState, type RefObject, type DragEvent, type FormEvent, type KeyboardEvent } from 'react';
import { AttachmentTile } from './attachment-tile';
import { ChatContextChip } from './chat-context-chip';
import { attachDroppedFiles, attachProjectFile, attachmentLimit, listPlugins, listProjectAttachments, pickAttachments, type AgentDecision, type DecisionAnswer, type ChatAttachment, type DictationEngine, type DictationLanguage, type LocalPlugin, type OutputChoice } from '../desktop';
import { cloudProvider, folderName, outputLabels, type Chat, type LiveChat, type ModelSelection, type QueuedMessage, type SelectedSkill } from '../sessions';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { Button } from './arc/button/button';
import { Textarea } from './arc/textarea/textarea';
import { CopyAction } from './reply-actions';
import { linksFromClipboard } from '../message-clipboard';
import { liveTurnPhase } from '../activity-phases';
import { ComposerModelMenu } from './composer-model-menu';
import { ComposerSourcesMenu } from './composer-sources-menu';
import type { WorkspacePreferences } from '../workspace-preferences';
import { DecisionPanel } from './decision-panel';
import { DesignTags } from './design-studio';
import { SendGlyph } from './send-glyph';
import { useVoiceDictation, VoiceMound } from './voice-dictation';
import styles from './voice-dictation.module.css';
import './composer-line.css';

const promptTemplates = [
  { name: 'summarize', description: 'Summarize this conversation', prompt: 'Summarize this conversation and list the decisions and open questions.' },
  { name: 'compare', description: 'Compare the options', prompt: 'Compare the options side by side and recommend one with a short explanation.' },
  { name: 'draft', description: 'Write a first draft', prompt: 'Write a first draft based on what we discussed.' },
  { name: 'explain', description: 'Explain in plain language', prompt: 'Explain this in plain language and give a concrete example.' },
  { name: 'tasks', description: 'Outline the next steps', prompt: 'Turn what we discussed into a short, prioritized task list.' },
];

const starters = [
  { title: 'Write', Icon: PenLine, prompt: 'Help me draft a polished first version of ' },
  { title: 'Learn', Icon: GraduationCap, prompt: 'Teach me the basics of this topic using a practical example: ' },
  { title: 'Build', Icon: Code2, prompt: 'Help me build a working prototype for ' },
  { title: 'Plan', Icon: Coffee, prompt: 'Help me make a practical plan for ' },
];

export type ComposerPreferences = { enterSends: boolean; engine: DictationEngine; language: DictationLanguage };
const shortcutKey = 'agent-harness/enter-sends';
const engineKey = 'agent-harness/dictation-engine';
const languageKey = 'agent-harness/dictation-language';

export function readComposerPreferences(): ComposerPreferences {
  try {
    const language = localStorage.getItem(languageKey);
    return {
      engine: localStorage.getItem(engineKey) === 'tiny' ? 'tiny' : 'whisper',
      enterSends: localStorage.getItem(shortcutKey) !== 'false',
      language: language === 'ru' || language === 'en' ? language : 'auto',
    };
  } catch {
    return { enterSends: true, language: 'auto', engine: 'whisper' };
  }
}

export function storeComposerPreferences(value: ComposerPreferences) {
  try {
    localStorage.setItem(shortcutKey, String(value.enterSends));
    localStorage.setItem(engineKey, value.engine);
    localStorage.setItem(languageKey, value.language);
  } catch { /* Optional preferences. */ }
}

function appendDictation(draft: string, spoken: string) {
  if (!spoken) return draft;
  const separator = draft && !/\s$/u.test(draft) ? ' ' : '';
  return draft + separator + spoken;
}

function projectMention(text: string, caret: number) {
  const token = /(?:^|[\s([{])@([^\s@]*)$/u.exec(text.slice(0, caret));
  if (!token) return null;
  const query = token[1];
  const end = caret + (text.slice(caret).match(/^[^\s@]*/u)?.[0].length ?? 0);
  return { start: caret - query.length - 1, end, query };
}

function contextualFollowUp(entries: Chat['entries']) {
  const turn = entries.slice(entries.findLastIndex(entry => entry.kind === 'user'));
  const prompt = turn[0];
  const answer = turn.findLast(entry => entry.kind === 'agent' && entry.complete && entry.text.trim());
  if (prompt?.kind !== 'user' || answer?.kind !== 'agent') return;
  const trace = turn.findLast(entry => entry.kind === 'trace');
  const steps = trace?.steps ?? [];
  if (turn.some(entry => entry.kind === 'workspace-switch') || steps.some(step =>
    step.kind === 'tool' && step.name === 'read_file' && step.status !== 'succeeded' &&
    /resolves outside the workspace|project-relative file path outside \.git|not linked to the active project/i.test(step.result ?? '')
  )) return;
  const russian = /[А-Яа-яЁё]/u.test(prompt.text + answer.text);
  const audit = turn.findLast(entry => entry.kind === 'code-audit' && entry.status === 'complete');
  if (audit?.status === 'complete' && audit.report.rows.some(row => row.status === 'issue')) {
    return russian ? 'Объясни, почему проверка не прошла и что нужно исправить.' : 'Explain why the check failed and what needs to change.';
  }
  if (/(?:осталось|следующ(?:ий|им) шаг)|\b(?:next step|still need)\b/iu.test(answer.text)) {
    return russian ? 'Какой следующий шаг и что для него нужно?' : 'What is the next step, and what does it require?';
  }
  const citedEvidence = steps.some(step => step.kind === 'web-citations' && step.citations.length > 0
    || step.kind === 'workspace-inspection' && !!step.sources?.length);
  if (citedEvidence && /\[[^\]\n]+\]\([^\)\n]+\)/u.test(answer.text)) {
    return russian ? 'Приведи ключевые выдержки из источников, которые подтверждают вывод.' : 'Show the key excerpts that support the conclusion.';
  }
}

function ComposerActivity({ entries, live, transcript, design, code }: { code: boolean; design?: boolean; entries: Chat['entries']; live: LiveChat; transcript: RefObject<HTMLDivElement | null> }) {
  const trace = entries.findLast(entry => entry.kind === 'trace');
  const hasActions = trace?.steps.some(operational);
  const firstStep = trace?.steps[0]?.id;
  const outputStep = trace?.steps.findLast(s => s.kind === 'tool' && s.name === 'run_check'
    && s.commandOutput && s.finishedAt === undefined && s.status === undefined)?.id;
  const draft = design && !live.permission ? live.designActivity : undefined;
  // The live line moves out of the disclosure on the first streamed element,
  // before the provider has produced a complete tool call.
  const drafting = !!draft;
  const answering = (!code || !!design) && !!live.streamingReply && live.status === 'Responding' && !draft && !live.permission;
  const [journalVisible, setJournalVisible] = useState(false);
  useLayoutEffect(() => {
    const root = transcript.current;
    const phase = root?.querySelector('[data-live-turn-phase]');
    if (!root || !phase) {
      setJournalVisible(false);
      return;
    }
    const viewport = root.getBoundingClientRect();
    const bounds = phase.getBoundingClientRect();
    setJournalVisible(bounds.height > 0 && bounds.top >= viewport.top && bounds.bottom <= viewport.bottom);
    const observer = new IntersectionObserver(([entry]) => setJournalVisible(entry.isIntersecting && entry.intersectionRatio >= 0.99), {
      root, threshold: 0.99,
    });
    observer.observe(phase);
    return () => observer.disconnect();
  }, [transcript, trace?.id, trace?.outcome, firstStep, hasActions, drafting, answering, outputStep, live.permission, live.status]);
  const active = trace?.outcome === 'running' ? trace : undefined;
  const phase = liveTurnPhase(live, active);
  const [, tick] = useState(0);
  useEffect(() => {
    if (journalVisible || drafting || answering || !phase.thinking) return;
    const timer = window.setInterval(() => tick(n => n + 1), 1000);
    return () => window.clearInterval(timer);
  }, [journalVisible, phase.thinking, drafting, answering]);
  if (journalVisible || answering) return null;
  const ru = chatCopy(entries).lang === 'ru';
  const label = draft ? designLine(draft, ru) : stageStatus(phase, active, !!design, ru, Date.now());
  return <AgentLiveLine location="composer" design={design} label={label} skill={phase.skill}/>;
}

export function Composer({ onReplies, onContext, team, onOpenAgents, transcript, projectName, chat, codeHome, live, disabled, storageError, preferences, question, incognito, connections, onPlan, onOutput, onProject, onBranch, onWorktreeChange, onClearSkill, onDraft, onAttachments, onSend, onBudget, onBudgetResume, onAnswer, onSendNow, onQueued, onStop, onModel, onModelSettings, onComposerSettings, sources, onSourcePreferences, onSourceSettings, onManagePlugins, showStarterPrompts, onStarter, onUseSkill, focusOnMount = true }: {
  chat: Chat; live: LiveChat; transcript: RefObject<HTMLDivElement | null>; disabled: boolean; storageError: boolean; preferences: ComposerPreferences;
  question: AgentDecision | null | undefined; incognito: boolean;
  connections: readonly ModelSelection[]; onModel: (model: ModelSelection) => void;
  onProject?: (action: 'choose-project' | 'create-project') => void; onComposerSettings: () => void;
  sources: Pick<WorkspacePreferences, 'useMemory' | 'referenceHistory' | 'webSearchMode'>;
  onSourcePreferences: (updates: Partial<WorkspacePreferences>) => void;
  onSourceSettings: (tab: 'assistant' | 'models' | 'agents', trigger?: HTMLElement) => void;
  onManagePlugins: () => void;
  team: ReturnType<typeof sessionAgents>;
  onOpenAgents: () => void;
  projectName?: string;
  onBranch?: () => void;
  onWorktreeChange?: (checked: boolean) => void;
  codeHome?: boolean;
  focusOnMount?: boolean;
  onPlan: (mode: string) => void; onOutput: (output?: OutputChoice) => void; onClearSkill: () => void;
  showStarterPrompts: boolean;
  onStarter: (name?: string) => void;
  onUseSkill: (skill: SelectedSkill, prompt?: string) => void;
  onReplies: (replies: MessageReply[]) => void;
  onDraft: (prompt: string, consumedSuggestion?: string) => void; onAttachments: (files: ChatAttachment[]) => void; onSend: (prompt: string, immediate?: boolean, inChat?: boolean) => void;
  onBudget: (budget?: ModelBudget) => void; onBudgetResume?: (text: string, budget: ModelBudget) => Promise<boolean>;
  onContext: () => void;
  onAnswer: (questionId: string, choice: DecisionAnswer) => void;
  onSendNow: () => void; onQueued: (input: QueuedMessage, edit: boolean) => void; onStop: () => void; onModelSettings: (trigger?: HTMLElement) => void;
}) {
  const editor = useRef<HTMLTextAreaElement>(null);
  const mirror = useRef<HTMLDivElement>(null);
  const form = useRef<HTMLFormElement>(null);
  const templatesId = useId();
  const projectFilesId = useId();
  const [permissionMenuOpen, setPermissionMenuOpen] = useState(false);
  const [bypassAnchor, setBypassAnchor] = useState<{ x: number; y: number }>();
  const starter = starters.find(item => item.title === chat.starter);
  const permissionTrigger = useRef<HTMLButtonElement>(null);
  const cancelBypass = useRef<HTMLButtonElement>(null);
  const bypassOpen = !!bypassAnchor;
  useEffect(() => {
    if (!bypassOpen) return;
    function reposition() {
      const bounds = permissionTrigger.current?.getBoundingClientRect();
      if (bounds) setBypassAnchor({ x: bounds.left + bounds.width / 2, y: bounds.top });
    }
    window.addEventListener('resize', reposition);
    return () => window.removeEventListener('resize', reposition);
  }, [bypassOpen]);
  const [caret, setCaret] = useState<number | null>(null);
  const [mentionsDismissed, setMentionsDismissed] = useState(false);
  const [fileIndex, setFileIndex] = useState(0);
  const [projectLookup, setProjectLookup] = useState<{ key: string; paths: string[]; error?: string }>();
  const [draggingFiles, setDraggingFiles] = useState(false);
  const attachmentsPending = useRef(false);
  const [templateIndex, setTemplateIndex] = useState(0);
  const [templatesDismissed, setTemplatesDismissed] = useState(false);
  const actionTrigger = useRef<HTMLButtonElement>(null);
  const leavingMenu = useRef(false);
  const [plugins, setPlugins] = useState<LocalPlugin[]>();
  const [pluginsError, setPluginsError] = useState('');

  const [pauseOpen, setPauseOpen] = useState(false);
  const [actionsOpen, setActionsOpen] = useState(false);
  const home = showStarterPrompts && !chat.folder && !question;
  const showSkills = showStarterPrompts && !home && !chat.connection.chatOnly;
  const loadPlugins = !incognito && (showSkills || actionsOpen);
  const skills = plugins?.filter(plugin => plugin.enabled)
    .flatMap(plugin => plugin.skills.map(skill => ({ id: skill.id, name: skill.name, folder: plugin.folder }))) ?? [];

  useEffect(() => {
    if (!loadPlugins) return;
    let current = true;
    void listPlugins().then(items => {
      if (!current) return;
      setPlugins(items);
      setPluginsError('');
    }).catch(error => {
      if (!current) return;
      setPlugins(undefined);
      setPluginsError(String(error));
    });
    return () => { current = false; };
  }, [loadPlugins, actionsOpen]);
  const files = chat.attachments ?? [];
  const hasReply = !question && chat.replies?.some(r => r.note);
  const [choosingFiles, setChoosingFiles] = useState(false);
  const [attachmentError, setAttachmentError] = useState('');
  const blocked = disabled || choosingFiles || !chat.connection.model.trim();
  const withStarter = (text: string) => starter ? starter.prompt + text : text;
  const [pendingDocs, setPendingDocs] = useState<{id:string; text:string; immediate:boolean}>();
  const checkFormat = (text:string) => chat.output === 'docs' && !question && !incognito && !chat.connection.chatOnly &&
    !(chat.mode === 'code' && chat.plan) && !files.length && !hasReply &&
    /^(?:(?:пожалуйста|please)[, ]+)?(?:поищи|найди|узнай|како[йеия]|какая|сколько|когда|где|search|find|look up|what|when|where|how many)(?:\s|[?,])/iu.test(text.trim()) &&
    !/(?:документ|отч[её]т|сохрани|оформи|\b(?:docs?|document|report|save|export)\b)/iu.test(text);
  const choosingDocs = pendingDocs?.id === chat.id && pendingDocs.text === withStarter(chat.prompt) && checkFormat(pendingDocs.text);
  useEffect(() => { if (!choosingDocs) setPendingDocs(undefined); }, [choosingDocs]);
  function sendPrompt(draft:string, immediate = false) {
    const text = withStarter(draft);
    if (checkFormat(text)) {
      if (draft !== chat.prompt) onDraft(draft);
      setPendingDocs({id:chat.id, text, immediate});
      return;
    }
    onSend(text, immediate);
    onStarter();
  }
  // Bias only with labels already visible in this project. Never send paths, file bodies or chat history.
  const answerTarget = useRef<{ id: string; insert: (text: string) => void } | null>(null);
  const dictation = {
    scope: JSON.stringify([chat.id, chat.folder, incognito]),
    engine: preferences.engine, language: preferences.language,
    context: preferences.engine === 'tiny' && !incognito && chat.folder
      ? [projectName || folderName(chat.folder), ...files.slice(0, 31).map(file => folderName(file.name))] : [],
  };
  const voice = useVoiceDictation(dictation, (text, send) => {
    if (answerTarget.current) {
      if (answerTarget.current.id === question?.id) answerTarget.current.insert(text);
      return;
    }
    const full = appendDictation(chat.prompt, text);
    if (send && !blocked) sendPrompt(full);
    else onDraft(full);
    editor.current?.focus();
  });
  const recordingAnswer = voice.phase !== 'idle' && !!answerTarget.current;
  useLayoutEffect(() => {
    if (voice.phase === 'idle') answerTarget.current = null;
    else if (answerTarget.current && answerTarget.current.id !== question?.id) voice.cancel();
  }, [voice.phase, question?.id]);
  const capturing = !recordingAnswer && (voice.phase === 'listening' || voice.phase === 'finishing');
  const promptPreview = recordingAnswer ? '' : voice.preview;
  const display = appendDictation(chat.prompt, promptPreview);
  const waveform = voice.phase !== 'idle';
  const templateQuery = !question && !blocked && !waveform && !templatesDismissed ? /^\/([a-z]*)$/i.exec(display) : null;
  const templates = templateQuery ? promptTemplates.filter(item => item.name.startsWith(templateQuery[1].toLowerCase())) : [];
  const activeTemplate = Math.min(templateIndex, templates.length - 1);
  const suggestionKey = question?.id ?? chat.entries.findLast(entry => entry.kind === 'agent' && entry.complete)?.id;
  const suggestion = suggestionKey && suggestionKey !== chat.consumedSuggestion
    && !blocked && !live.running && !waveform && !chat.replies?.length && !display
    ? question?.suggested_reply ?? (!incognito && !question && !files.length && !starter && !chat.queued?.length
      ? contextualFollowUp(chat.entries) : undefined)
    : undefined;

  const project = chat.folder;
  const remaining = attachmentLimit - files.length;
  const acceptsDrop = !incognito && !disabled && !choosingFiles && !waveform;
  const documents = !!cloudProvider(chat.preset);
  const mention = project && !incognito && !question && !disabled && !waveform && !mentionsDismissed
    && remaining > 0 && caret !== null ? projectMention(display, caret) : null;
  const query = mention?.query;
  const lookupKey = project && query !== undefined ? JSON.stringify([project, query]) : null;
  const lookup = projectLookup?.key === lookupKey ? projectLookup : undefined;
  const projectFiles = lookup?.paths ?? [];
  const activeFile = Math.min(fileIndex, projectFiles.length - 1);

  useEffect(() => {
    if (!project || query === undefined || !lookupKey || choosingFiles) return;
    let current = true;
    const timeout = setTimeout(() => {
      void listProjectAttachments(chat.id, project, query).then(paths => {
        if (current) setProjectLookup({ key: lookupKey, paths });
      }).catch(error => {
        if (current) setProjectLookup({ key: lookupKey, paths: [], error: String(error) });
      });
    }, query ? 100 : 0);
    return () => { current = false; clearTimeout(timeout); };
  }, [chat.id, project, query, lookupKey, choosingFiles]);

  useEffect(() => {
    if (activeFile < 0) return;
    document.getElementById(`${projectFilesId}-${activeFile}`)?.scrollIntoView?.({ block: 'nearest' });
  }, [activeFile, projectFilesId, lookup]);

  function fitEditor() {
    const textarea = editor.current;
    if (!textarea) return;
    const line = textarea.closest('.composer-line');
    const paragraphs = textarea.value.includes('\n');
    // Measure against the single-row width every time. Moving the buttons below the
    // field gives it more room and would otherwise undo the wrap on the next resize.
    line?.toggleAttribute('data-multiline', paragraphs);
    textarea.style.height = 'auto';
    if (line && !paragraphs && textarea.value && textarea.scrollHeight > textarea.clientHeight + 1) {
      line.setAttribute('data-multiline', '');
    }
    textarea.style.height = `${textarea.scrollHeight}px`;
    if (!mirror.current) return;
    textarea.scrollTop = textarea.scrollHeight;
    mirror.current.scrollTop = textarea.scrollTop;
  }

  useLayoutEffect(fitEditor, [display, home, chat.design, waveform]);
  useLayoutEffect(() => {
    const node = form.current;
    if (!node) return;
    let width = node.clientWidth;
    let frame = 0;
    const observer = new ResizeObserver(([entry]) => {
      if (!entry || entry.contentRect.width === width) return;
      width = entry.contentRect.width;
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(fitEditor);
    });
    observer.observe(node);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, []);

  const copy = chatCopy(chat.entries, question?.prompt);
  const modifier = /Mac/.test(navigator.userAgent) ? '⌘' : 'Ctrl+';
  const canSteer = live.running && !question && !blocked && !chat.budget && !live.steeringId && live.status !== 'Stopping';
  const busyHint = live.running && !question && !blocked
    ? canSteer && preferences.enterSends ? `↵ ${copy.queueHint} · ${modifier}↵ ${copy.sendHint}`
      : `${preferences.enterSends ? '' : modifier}↵ ${copy.queueHint}${canSteer ? ' · ' + copy.sendNow : ''}`
    : undefined;

  function submit(event: FormEvent, immediate = false) {
    event.preventDefault();
    if (blocked) return;
    if (capturing) { void voice.finish(true); return; }
    if (voice.phase === 'idle' && (chat.prompt.trim() || hasReply || (!question && files.length))) {
      sendPrompt(chat.prompt, immediate);
    }
  }

  async function addAttachments(load: () => Promise<ChatAttachment[]>, onAdded?: () => void) {
    if (attachmentsPending.current || incognito || disabled) return;
    attachmentsPending.current = true;
    setAttachmentError('');
    setChoosingFiles(true);
    try {
      const picked = await load();
      if (picked.length) {
        onAttachments([...files, ...picked]);
        onAdded?.();
      }
    } catch (error) {
      setAttachmentError(error instanceof Error ? error.message : String(error));
    } finally {
      attachmentsPending.current = false;
      setChoosingFiles(false);
      editor.current?.focus();
    }
  }

  function chooseProjectFile(path: string) {
    if (!project || !mention || choosingFiles) return;
    const original = display;
    const { start, end } = mention;
    void addAttachments(
      async () => [await attachProjectFile(chat.id, project, path, documents)],
      () => {
        if (editor.current?.value !== original) return;
        const reference = `@${/[\s"@]/u.test(path) ? JSON.stringify(path) : path}`;
        const suffix = original.slice(end);
        const separator = /^\s/u.test(suffix) ? '' : ' ';
        const cursor = start + reference.length + separator.length;
        setMentionsDismissed(true);
        onDraft(original.slice(0, start) + reference + separator + suffix);
        requestAnimationFrame(() => editor.current?.setSelectionRange(cursor, cursor));
      },
    );
  }

  function dropFiles(event: DragEvent<HTMLDivElement>) {
    if (!event.dataTransfer.types.includes('Files')) return;
    event.preventDefault();
    event.stopPropagation();
    setDraggingFiles(false);
    if (!acceptsDrop) return;
    if (Array.from(event.dataTransfer.items).some(item => item.webkitGetAsEntry?.()?.isDirectory)) {
      setAttachmentError('Drop individual files to attach them.');
      return;
    }
    const dropped = Array.from(event.dataTransfer.files);
    if (dropped.length) {
      setMentionsDismissed(true);
      void addAttachments(() => attachDroppedFiles(chat.id, dropped, remaining, documents));
    }
  }

  function chooseTemplate(template: typeof promptTemplates[number]) {
    setTemplatesDismissed(true);
    onDraft(template.prompt);
    editor.current?.focus();
  }

  function showStarter(choice: (typeof starters)[number]) {
    onStarter(choice.title);
    editor.current?.focus();
  }

  function onEditorKey(event: KeyboardEvent<HTMLTextAreaElement>) {
    if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229) return;
    if (mention && !event.altKey && !event.metaKey && !event.ctrlKey && !event.shiftKey) {
      if (event.key === 'Escape') {
        event.preventDefault();
        setMentionsDismissed(true);
        return;
      }
      if (projectFiles.length && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
        event.preventDefault();
        const shift = event.key === 'ArrowDown' ? 1 : -1;
        setFileIndex((activeFile + shift + projectFiles.length) % projectFiles.length);
        return;
      }
      if (event.key === 'Enter' || (event.key === 'Tab' && activeFile >= 0)) {
        event.preventDefault();
        if (!event.repeat && activeFile >= 0) chooseProjectFile(projectFiles[activeFile]);
        return;
      }
    }
    if (templates.length && !event.altKey && !event.metaKey && !event.ctrlKey && !event.shiftKey) {
      if (event.key === 'Escape') {
        event.preventDefault();
        setTemplatesDismissed(true);
        return;
      }
      if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
        event.preventDefault();
        const shift = event.key === 'ArrowDown' ? 1 : -1;
        setTemplateIndex((activeTemplate + shift + templates.length) % templates.length);
        return;
      }
      if (event.key === 'Enter' || event.key === 'Tab') {
        event.preventDefault();
        if (!event.repeat) chooseTemplate(templates[activeTemplate]);
        return;
      }
    }
    if (event.key === 'Escape' && suggestion && !question) {
      event.preventDefault();
      onDraft(chat.prompt, suggestionKey);
      return;
    }
    if (event.key === 'Tab' && suggestion && !event.repeat && !event.shiftKey && !event.altKey && !event.metaKey && !event.ctrlKey) {
      event.preventDefault();
      onDraft(suggestion, suggestionKey);
      return;
    }
    if (event.key !== 'Enter'
        || event.shiftKey || event.altKey || !(preferences.enterSends || event.metaKey || event.ctrlKey)) return;
    event.preventDefault();
    if (event.repeat) return;
    if (canSteer && preferences.enterSends && (event.metaKey || event.ctrlKey)) submit(event, true);
    else form.current?.requestSubmit();
  }

  const voiceLabel = voice.phase === 'listening' ? 'Stop dictation' : waveform ? 'Cancel dictation' : 'Voice dictation';
  const status = voice.phase === 'downloading' ? 'Downloading voice model…'
    : voice.phase === 'starting' ? 'Opening microphone…'
    : voice.phase === 'listening' ? 'Listening…'
    : 'Finishing dictation…';

  const latestTrace = chat.entries.findLast(entry => entry.kind === 'trace');
  const lastUser = chat.entries.findLast(entry => entry.kind === 'user');
  const latestPrompt = lastUser?.text ?? '';
  const teamAction = live.running && team.length && latestTrace?.outcome === 'running'
    ? liveTurnPhase(live, latestTrace).action : undefined;
  const russianBudget = copy.lang === 'ru';
  const pause = latestTrace?.kind === 'trace' && latestTrace.outcome === 'paused' ? latestTrace.budgetPause : undefined;
  const conditions = latestTrace?.conditions ?? readBudget(latestPrompt) ?? lastUser?.budget;
  const activeBudget = live.running ? conditions : undefined;

  function openBudgetDetails(traceId: string) {
    const activity = transcript.current?.querySelector(`[data-turn-journal="${CSS.escape(traceId)}"]`);
    activity?.scrollIntoView({ block: 'center' });
    const trigger = activity?.querySelector<HTMLButtonElement>('button[aria-expanded]');
    if (trigger?.getAttribute('aria-expanded') === 'false') trigger.click();
    trigger?.focus({ preventScroll: true });
  }

  const projectButton = onProject && <button type="button" className="composer-config-button composer-project-button"
    aria-haspopup="dialog" title={chat.folder ?? 'Choose a project or folder'} disabled={disabled || live.running || choosingFiles}
    onClick={() => onProject('choose-project')}>
    <FolderOpen size={15} aria-hidden="true" />
    <span className="composer-config-name">{chat.folder ? projectName || folderName(chat.folder) : codeHome ? 'Choose project' : 'Project or folder'}</span>
    <ChevronDown size={13} aria-hidden="true" />
  </button>;

  const outputOptions = <DropdownMenu.RadioGroup value={chat.output ?? 'auto'} onValueChange={value => onOutput(value === 'auto' ? undefined : value as OutputChoice)}>
              {([['auto', 'Auto', 'Choose from the request'],
                ['docs', 'Docs', 'Editable document'],
                ['design', 'Design', 'HTML prototype'],
                ['artifact', 'Artifact', 'Let the agent choose a saved format']] as const).map(([value, title, detail]) =>
                <DropdownMenu.RadioItem key={value} value={value} className="chat-context-item">
                  <span>{title}</span><small className="subtle">{detail}</small>
                  <DropdownMenu.ItemIndicator asChild><Check size={14} aria-hidden="true" /></DropdownMenu.ItemIndicator>
                </DropdownMenu.RadioItem>)}
            </DropdownMenu.RadioGroup>;
  const designStart = chat.design && !chat.entries.length && !live.running;
  const sendButton = (chat.design || !home || live.running || capturing || hasReply || chat.prompt.trim() || files.length > 0) && <Button type={live.running ? 'button' : 'submit'} className="send" size="sm"
            aria-label={live.running ? 'Stop' : 'Send'}
            title={live.running ? 'Stop response and pause queue' : preferences.enterSends ? 'Send (Enter)' : 'Send (⌘ / Ctrl + Enter)'}
            onClick={live.running ? onStop : undefined}
            disabled={live.running ? live.status === 'Stopping' : blocked || (!capturing && (waveform || (!chat.prompt.trim() && !hasReply && (!!question || !files.length))))}>
            {designStart ? <><SendHorizontal size={14} />Send</> : chat.design && !live.running ? <CornerDownLeft size={17}/> : <SendGlyph busy={live.running} />}
          </Button>;
  const code = chat.mode === 'code';
  const [routingHidden, hideRouting] = useState(() => localStorage.getItem('anna.hideRoutingTip') === '1');
  const routingRu = /[а-яё]/iu.test(chat.prompt) || russianBudget;
  const showRouting = code && !incognito && !question && !chat.connection.chatOnly && !routingHidden
    && !Object.keys(chat.agentRoutes ?? {}).length
    && (team.length > 0 || /(?:^|\s)(?:\/parallel(?=\s|$)|sub[ -]?agents?\b|(?:саб|суб)[ -]?агент[а-я]*)/iu.test(chat.prompt));
  const usage = latestTrace?.contextUsage;
  const percent = usage?.limit ? Math.min(100, 100 * usage.estimated / usage.limit) : 0;
  const contextLabel = usage
    ? `Last request · estimated ${usage.estimated.toLocaleString()} of ${usage.limit.toLocaleString()} tokens (${Math.round(percent)}%)`
    : 'Context estimate available after the next model request';
  const permissionControls = <>
        {!incognito && !chat.connection.chatOnly && <DropdownMenu.Root open={permissionMenuOpen} onOpenChange={setPermissionMenuOpen}>
          <DropdownMenu.Trigger asChild><Button ref={permissionTrigger} className="composer-permission" data-risk={chat.bypassPermissions || undefined} type="button" variant={chat.plan ? 'secondary' : 'ghost'} size="sm"
            aria-label={`Permission mode: ${chat.plan ? 'Plan' : chat.bypassPermissions ? 'Bypass permissions' : 'Manual'}`} disabled={disabled || live.running}
            onClick={event => { if (event.detail === 0) setPermissionMenuOpen(value => !value); }}>
            {(chat.design || code) && !chat.plan && !chat.bypassPermissions ? 'Manual' : chat.plan ? <ListTodo size={15} aria-hidden="true" /> : <Shield size={15} aria-hidden="true" />}
            {(chat.plan || chat.bypassPermissions) && <span>{chat.plan ? 'Plan' : 'Bypass'}</span>}<ChevronDown size={11} aria-hidden="true" />
          </Button></DropdownMenu.Trigger>
          <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" side="top" align="end" sideOffset={8}>
            <DropdownMenu.RadioGroup value={chat.plan ? 'plan' : chat.bypassPermissions ? 'bypass' : 'manual'} onValueChange={mode => {
              if (mode === 'bypass') {
                const bounds = permissionTrigger.current?.getBoundingClientRect();
                if (bounds) setBypassAnchor({ x: bounds.left + bounds.width / 2, y: bounds.top });
              } else onPlan(mode);
            }}>
              <DropdownMenu.RadioItem value="manual" className="chat-context-item permission-mode-option">
                <span><strong>Manual</strong><small>Ask before edits and commands</small></span>
                <DropdownMenu.ItemIndicator><Check size={15} aria-hidden="true" /></DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>
              <DropdownMenu.RadioItem value="bypass" className="chat-context-item permission-mode-option" data-danger>
                <span><strong>Bypass permissions</strong><small>Approve enabled tools automatically in this chat</small></span>
                <DropdownMenu.ItemIndicator><Check size={15} aria-hidden="true" /></DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>
              {chat.mode === 'code' && <DropdownMenu.RadioItem value="plan" className="chat-context-item permission-mode-option">
                <span><strong>Plan</strong><small>Inspect files and propose a plan</small></span>
                <DropdownMenu.ItemIndicator><Check size={15} aria-hidden="true" /></DropdownMenu.ItemIndicator>
              </DropdownMenu.RadioItem>}
            </DropdownMenu.RadioGroup>
          </DropdownMenu.Content></DropdownMenu.Portal>
        </DropdownMenu.Root>}
        <Dialog open={!!bypassAnchor} onOpenChange={open => { if (!open) setBypassAnchor(undefined); }}>
          <DialogContent className="permission-confirmation" title="Enable bypass permissions?"
            description="Edits and commands will run without approval."
            style={bypassAnchor ? { '--approval-x': `${bypassAnchor.x}px`, '--approval-y': `${bypassAnchor.y}px` } as React.CSSProperties : undefined}
            onOpenAutoFocus={event => {
              event.preventDefault();
              cancelBypass.current?.focus();
            }}
            onCloseAutoFocus={event => {
              event.preventDefault();
              permissionTrigger.current?.focus();
            }}>
            <div className="dialog-actions">
              <Button ref={cancelBypass} type="button" variant="secondary" onClick={() => setBypassAnchor(undefined)}>Cancel</Button>
              <Button type="button" disabled={disabled || live.running || chat.connection.chatOnly}
                onClick={() => { onPlan('bypass'); setBypassAnchor(undefined); }}>Enable bypass</Button>
            </div>
          </DialogContent>
        </Dialog>
      </>;
  const modelControls = <div className="composer-config-model">
        <ComposerModelMenu home={home} chat={chat} connections={connections} busy={disabled || live.running || choosingFiles}
          onSelect={onModel} onSettings={onModelSettings} />
        {code ? <button type="button" className="context-meter" onClick={onContext} aria-label={'Session usage · ' + contextLabel} title={'Session usage · ' + contextLabel}>
          <svg width="18" height="18" viewBox="0 0 20 20" fill="none" strokeWidth="2.5" aria-hidden="true">
            <circle cx="10" cy="10" r="8" stroke="var(--border)" />
            <circle cx="10" cy="10" r="8" stroke="var(--accent-strong)" transform="rotate(-90 10 10)"
              pathLength="100" strokeDasharray={percent + ' 100'} />
          </svg>
        </button> : permissionControls}
      </div>;

  const git = live.diff?.workspace === (chat.worktree ?? chat.folder) ? live.diff : undefined;
  const branch = git?.branch || (git?.base && git.branch === null ? 'Detached · ' + git.base.slice(0, 8) : undefined);

  const outputControl = <>
      {!incognito && !chat.connection.chatOnly && !(chat.mode === 'code' && chat.plan) && !question &&
        <DropdownMenu.Root>
          <DropdownMenu.Trigger asChild><button type="button" className="composer-config-button"
            title={chat.output ? outputLabels[chat.output] : 'Output format'} aria-label={`Output format: ${chat.output ? outputLabels[chat.output] : 'Auto'}`}
            disabled={disabled || choosingFiles}>
            {code && <FileOutput className="compact-output" size={15} aria-hidden="true" />}
            {chat.output ? outputLabels[chat.output] : 'Output'}
            <ChevronDown size={13} aria-hidden="true" />
          </button></DropdownMenu.Trigger>
          <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" side="top" align="start" sideOffset={6} collisionPadding={8}>
            {outputOptions}
          </DropdownMenu.Content></DropdownMenu.Portal>
        </DropdownMenu.Root>}
  </>;
  const inlineControls = !chat.design && !home;
  const addMenu = (
          <DropdownMenu.Root open={actionsOpen} onOpenChange={setActionsOpen}>
            <DropdownMenu.Trigger asChild><Button ref={actionTrigger} type="button" variant="ghost" size="sm" className="composer-add"
              aria-label="Composer actions" title="Composer actions"><Plus size={18} aria-hidden="true" /></Button></DropdownMenu.Trigger>
            <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" data-home={home || undefined} side={home ? "bottom" : "top"} align="start" sideOffset={8} collisionPadding={8}
              onCloseAutoFocus={event => {
                if (!leavingMenu.current) return;
                leavingMenu.current = false;
                event.preventDefault();
              }}>
              {!incognito && <><DropdownMenu.Item className="chat-context-item" disabled={disabled || choosingFiles || files.length >= attachmentLimit}
                onSelect={() => void addAttachments(() => pickAttachments(chat.id, remaining, documents))}>
                <Paperclip size={15} aria-hidden="true" />Attach files…
              </DropdownMenu.Item>
              {home || chat.design ? <>
                <DropdownMenu.Sub>
                  <DropdownMenu.SubTrigger className="chat-context-item chat-sub-trigger">
                    <FolderOpen size={15} />Add to project<ChevronRight size={14} />
                  </DropdownMenu.SubTrigger>
                  <DropdownMenu.Portal><DropdownMenu.SubContent className="chat-context chat-submenu" collisionPadding={8}>
                    <DropdownMenu.Item className="chat-context-item" disabled={disabled || live.running || choosingFiles}
                      onSelect={() => onProject?.('choose-project')}>Choose project</DropdownMenu.Item>
                    <DropdownMenu.Item className="chat-context-item" disabled={disabled || live.running || choosingFiles}
                      onSelect={() => onProject?.('create-project')}>New project…</DropdownMenu.Item>
                  </DropdownMenu.SubContent></DropdownMenu.Portal>
                </DropdownMenu.Sub>
                <DropdownMenu.Separator className="chat-context-divider" />
                {!chat.design && !chat.connection.chatOnly && <DropdownMenu.Sub>
                  <DropdownMenu.SubTrigger disabled={disabled || choosingFiles} className="chat-context-item chat-sub-trigger">
                    <Sparkles size={15} />Output format<ChevronRight size={14} />
                  </DropdownMenu.SubTrigger>
                  <DropdownMenu.Portal><DropdownMenu.SubContent className="chat-context chat-submenu" collisionPadding={8}>
                    {outputOptions}
                  </DropdownMenu.SubContent></DropdownMenu.Portal>
                </DropdownMenu.Sub>}
              </> : <>
              <DropdownMenu.Separator className="chat-context-divider" />
              <DropdownMenu.Item className="chat-context-item" disabled={disabled || live.running || choosingFiles} onSelect={() => onProject?.('create-project')}>
                <FolderPlus size={15} aria-hidden="true" />New project…
              </DropdownMenu.Item>
              </>}
              {!chat.connection.chatOnly && !!skills.length && <DropdownMenu.Sub>
                <DropdownMenu.SubTrigger className="chat-context-item chat-sub-trigger" disabled={disabled || live.running}>
                  <SkillGlyph /><span>Skills</span><ChevronRight size={14} aria-hidden="true" />
                </DropdownMenu.SubTrigger>
                <DropdownMenu.Portal><DropdownMenu.SubContent className="chat-context chat-submenu composer-skill-menu" collisionPadding={8} sideOffset={4}>
                  {skills.map(skill => <DropdownMenu.Item key={`${skill.folder}:${skill.id}`} className="chat-context-item"
                    onSelect={() => onUseSkill(skill)}>
                    <SkillGlyph />
                    <span>{skill.name}</span>
                  </DropdownMenu.Item>)}
                </DropdownMenu.SubContent></DropdownMenu.Portal>
              </DropdownMenu.Sub>}
              <DropdownMenu.Separator className="chat-context-divider" />
              <ComposerSourcesMenu plugins={plugins} catalogError={pluginsError} busy={disabled || live.running}
                chatOnly={!!chat.connection.chatOnly} preferences={sources} onPreferences={onSourcePreferences}
                onConnectorChange={(folder, serverId, enabled) => setPlugins(items => items?.map(plugin =>
                  plugin.folder === folder ? { ...plugin, servers: plugin.servers.map(server =>
                    server.id === serverId ? { ...server, enabled } : server) } : plugin))}
                onManagePlugins={() => { leavingMenu.current = true; onManagePlugins(); }}
                onSettings={tab => { leavingMenu.current = true; onSourceSettings(tab, actionTrigger.current ?? undefined); }} />
              <DropdownMenu.Separator className="chat-context-divider" />
              </>}
              <DropdownMenu.Item className="chat-context-item" disabled={blocked || waveform || !!question || !!activeBudget}
                onSelect={() => { leavingMenu.current = true; setPauseOpen(true); }}>
                <Clock3 size={15} aria-hidden="true" />Pause agent work…
              </DropdownMenu.Item>
              {!incognito && <DropdownMenu.Item className="chat-context-item" onSelect={onComposerSettings}>
                <Keyboard size={15} aria-hidden="true" />Composer settings
              </DropdownMenu.Item>}
            </DropdownMenu.Content></DropdownMenu.Portal>
          </DropdownMenu.Root>
  );
  const voiceControls = <>
          {voice.phase === 'listening' && <Button type="button" variant="ghost" size="sm"
            aria-label="Discard dictation" title="Discard dictation (Esc)" onClick={() => { voice.cancel(); editor.current?.focus(); }}>
            <X size={15} aria-hidden="true" />
          </Button>}
          <Button type="button" variant={waveform ? 'secondary' : 'ghost'} size="sm" aria-pressed={waveform} aria-label={voiceLabel} title={voiceLabel}
            onClick={() => {
              if (voice.phase === 'listening') void voice.finish();
              else if (waveform) voice.cancel();
              else { answerTarget.current = null; void voice.start(); editor.current?.focus(); }
            }}>
            {voice.phase === 'listening' ? <Square size={14} aria-hidden="true" /> : <Mic size={17} aria-hidden="true" />}
          </Button>
  </>;
  const context = ((code && projectButton) || (chat.mode === 'code' && (branch || chat.worktree || onWorktreeChange))) &&
      <div className="code-composer-context" role="group" aria-label="Project context">
        {projectButton}
        <span className="code-local"><Monitor size={14} aria-hidden="true" />Local</span>
        {branch && <button type="button" className="code-worktree-indicator" onClick={onBranch}
          data-state={git?.merged == null ? undefined : git.merged ? 'merged' : 'open'}
          title={branch + (git?.target ? ' → ' + git.target : '') + '\n' + git?.workspace + '\nShow local Git changes'}>
          {git?.merged ? <GitMerge size={14} aria-hidden="true" /> : <GitBranch size={14} aria-hidden="true" />}
          <span>{branch}</span>
          {git?.merged != null && <strong>{git.merged ? 'Merged' : 'Open'}</strong>}
        </button>}
        {chat.worktree && <span className="code-worktree-indicator" title={chat.worktree}>Worktree</span>}
        {onWorktreeChange && <label className="code-worktree-choice">
          <input type="checkbox" checked={!!chat.useWorktree} disabled={disabled || live.running}
            onChange={event => onWorktreeChange(event.target.checked)} />
          Use Git worktree
        </label>}
      </div>;
  const actions = (
      <div className="composer-actions">
        {inlineControls && context}
        <div className="composer-left">
          {!inlineControls && addMenu}
          {(activeBudget || chat.budget) && <button type="button" className="composer-config-button budget-trigger" disabled={!!activeBudget || blocked || waveform || !!question}
            onClick={() => setPauseOpen(true)}><Clock3 size={15}/>{pauseLabel((activeBudget ?? chat.budget)!, false)}</button>}
          {pauseOpen && <PauseSettings russian={false} draft={chat.budget} allowRemove onSave={onBudget}
            onClose={() => { setPauseOpen(false); actionTrigger.current?.focus(); }}/>}

        </div>
        <div className="composer-right">
          {home && !chat.design && !code && modelControls}
          {!inlineControls && voiceControls}
          {home && !chat.design && !code && sendButton}
        </div>
        {code && outputControl}
        {code && modelControls}
        {code && permissionControls}
        {chat.design && modelControls}
        {designStart && sendButton}
      </div>
  );
  return <form data-code-input={code || undefined} data-chat-home={home || undefined} ref={form} onSubmit={submit} className="composer-lane" aria-label="Send a task" onKeyDown={event => {
    if (event.key === 'Escape' && waveform) { event.preventDefault(); voice.cancel(); if (!recordingAnswer) editor.current?.focus(); }
  }}>
    {!inlineControls && context}
    {!!chat.queued?.length && <section className="composer-queue" aria-label="Queued messages">
      <header className="composer-queue-heading">
        <span><Clock3 size={14} aria-hidden="true" />{russianBudget ? 'В очереди · ' + chat.queued.length : chat.queued.length + ' queued'}</span>
        <span className="composer-queue-status" role="status">{live.steeringId ? (russianBudget ? 'Отправка на следующем шаге…' : 'Sending at the next step…')
          : question && !live.running ? copy.needed
          : chat.queuePaused ? (russianBudget ? 'Пауза' : 'Paused') : live.running ? (russianBudget ? 'После ответа' : 'After this response') : ''}</span>
        <Button type="button" size="sm" variant="secondary" disabled={blocked || !!question || !!live.steeringId || live.status === 'Stopping' || !!(live.running && chat.queued?.[0]?.budget)} onClick={onSendNow}>
          <ArrowUpRight size={14} aria-hidden="true" />{copy.sendNow}
        </Button>
      </header>
      <ol className="composer-queue-list">
        {chat.queued.map(input => <li key={input.id}>
          <span title={[replyPrompt(input.text, input.replies), ...(input.files?.map(file => file.name) ?? [])].join('\n')}>
            {input.text.trim() || input.replies?.map(r=>r.note).join(' ') || input.files?.map(file => file.name).join(', ')}
            {input.budget && <small> · {pauseLabel(input.budget, russianBudget)}</small>}
            {input.output && <small> · {outputLabels[input.output]}</small>}
            {!!input.text.trim() && !!input.files?.length && <small> · {input.files.length} attached</small>}
          </span>
          {(input.text.trim() || input.replies?.length) && <CopyAction label="Copy queued message" getText={() => replyPrompt(input.text, input.replies)} />}
          <Button type="button" size="sm" variant="ghost" aria-label="Edit queued message" title="Move to composer"
            disabled={live.steeringId === input.id || !!chat.prompt.trim() || !!chat.replies?.length || !!files.length || choosingFiles || waveform}
            onClick={() => { onQueued(input, true); editor.current?.focus(); }}><Pencil size={14} aria-hidden="true" /></Button>
          <Button type="button" size="sm" variant="ghost" aria-label="Remove queued message" title="Remove from queue"
            disabled={live.steeringId === input.id} onClick={() => onQueued(input, false)}><X size={14} aria-hidden="true" /></Button>
        </li>)}
      </ol>
    </section>}
    {storageError && <p className="persistence-error" role="status">Could not save your chats on this device.</p>}
    {question && <DecisionPanel copy={copy} key={question.id} question={question} disabled={blocked || live.running || waveform}
      dictating={recordingAnswer} preview={recordingAnswer ? voice.preview : ''} voiceLabel={voiceLabel}
      onDictate={(draft, commit) => {
        if (recordingAnswer) {
          if (voice.phase === 'listening') void voice.finish();
          else voice.cancel();
        } else if (!waveform) {
          // Capture the destination once. Never submit an answer from a microphone callback.
          answerTarget.current = { id: question.id, insert: text => commit(appendDictation(draft, text)) };
          void voice.start();
        }
      }}
      sending={live.running} onChoose={choice => onAnswer(question.id, choice)} />}
    {pause && latestTrace?.kind === 'trace' && !live.running && !question && <BudgetPauseCard key={latestTrace.id} conditions={conditions ?? (latestTrace.budget ? { requests: latestTrace.budget.limit } : { seconds: 600 })} pause={pause} russian={russianBudget}
      disabled={blocked || waveform || !chat.connection.model.trim()}
      onResume={onBudgetResume && (budget => onBudgetResume(russianBudget
        ? 'Продолжи актуальное поручение с первого незавершённого шага.'
        : 'Continue the current task from its first unfinished step.', budget))}
      onDetails={() => openBudgetDetails(latestTrace.id)} />}
    {choosingDocs && <div className="agent-routing-tip" role="group" aria-label="Docs">
      <span role="status">{routingRu ? 'Выбран Docs. Где показать результат?' : 'Docs selected. Where should the answer go?'}</span>
      {[true, false].map(inChat => <Button key={String(inChat)} type="button" size="sm" variant="ghost" disabled={blocked || capturing}
        onClick={() => {
          setPendingDocs(undefined);
          onSend(pendingDocs.text, pendingDocs.immediate, inChat);
          onStarter();
        }}>{inChat ? (routingRu ? 'В чате' : 'In chat') : (routingRu ? 'Создать Docs' : 'Create Docs')}</Button>)}
    </div>}
    {showRouting && <div className="agent-routing-tip">
      <Button type="button" size="sm" variant="ghost" onClick={event => onSourceSettings('agents', event.currentTarget)}>
        {routingRu ? 'Выбрать модели для сабагентов' : 'Choose models for subagents'}
      </Button>
      <Button type="button" size="sm" variant="ghost" aria-label={routingRu ? 'Скрыть подсказку' : 'Dismiss routing tip'}
        onClick={() => { hideRouting(true); localStorage.setItem('anna.hideRoutingTip', '1'); }}><X size={14} aria-hidden="true" /></Button>
    </div>}
    {live.running && <AgentProgress russian={russianBudget} rows={team} title={chat.title} onOpen={onOpenAgents}
      extensionStatus={teamAction?.extension ? chatStatus(teamAction.live, russianBudget) : undefined}
      fallback={<ComposerActivity code={chat.mode === 'code'} design={chat.design} entries={chat.entries} live={live} transcript={transcript} />} />}
    <div className="composer" data-busy={live.running || undefined} data-file-drop={(draggingFiles && acceptsDrop) || undefined}
      onDragOver={event => {
        if (!event.dataTransfer.types.includes('Files')) return;
        event.preventDefault();
        event.stopPropagation();
        event.dataTransfer.dropEffect = acceptsDrop && remaining > 0 ? 'copy' : 'none';
        setDraggingFiles(true);
      }}
      onDragLeave={event => {
        if (!(event.relatedTarget instanceof Node) || !event.currentTarget.contains(event.relatedTarget)) setDraggingFiles(false);
      }}
      onDrop={dropFiles}>
      {mention && !choosingFiles && <div className="composer-templates composer-project-files">
        <p className="project-files-caption">Project files</p>
        <ul id={projectFilesId} role="listbox" aria-label="Project files">
          {projectFiles.map((path, index) => <li key={path} id={`${projectFilesId}-${index}`} role="option"
            aria-selected={index === activeFile} title={path} onMouseDown={event => event.preventDefault()} onClick={() => chooseProjectFile(path)}>
            <span><Paperclip size={14} aria-hidden="true" />{path.split('/').at(-1)}</span>
            {path.includes('/') && <small>{path}</small>}
          </li>)}
        </ul>
        {!projectFiles.length && <p className="project-files-caption" role="status">{lookup?.error ?? (lookup ? 'No matching project files.' : 'Finding project files…')}</p>}
      </div>}
      {!!templates.length && <ul id={templatesId} className="composer-templates" role="listbox" aria-label="Prompt templates">
        {templates.map((template, index) => <li key={template.name} id={`${templatesId}-${index}`} role="option"
          aria-selected={index === activeTemplate} onMouseDown={event => event.preventDefault()} onClick={() => chooseTemplate(template)}>
          <span>/{template.name}</span><small>{template.description}</small>
        </li>)}
      </ul>}
      {starter && <div className="composer-skill">
        <span className="composer-starter-chip" title={starter.prompt.trim()}><starter.Icon size={14} aria-hidden="true" />{starter.title}</span>
        <Button type="button" size="sm" variant="ghost" aria-label="Clear prompt starter" onClick={() => { onStarter(); editor.current?.focus(); }}><X size={14} aria-hidden="true" /></Button>
      </div>}
      {chat.skill && <div className="composer-skill">
        <ChatContextChip kind={chat.skill.kind ?? 'skill'} name={chat.skill.name} />
        <Button type="button" size="sm" variant="ghost" aria-label={chat.skill.kind === 'agent' ? 'Clear agent' : 'Clear skill'}
          disabled={live.running} onClick={onClearSkill}><X size={14} aria-hidden="true" /></Button>
      </div>}
      {chat.design && <DesignTags />}
      {!chat.design && !question && <SelectionReplies transcript={transcript} editor={editor} ru={copy.lang === 'ru'}
        dictation={dictation} replies={chat.replies} change={onReplies} disabled={waveform || disabled}/>}
      {!!files.length && <ul className="composer-files" aria-label="Files to send">
        {files.map(file => <li key={file.id}>
          <AttachmentTile file={file} sessionId={chat.id}/>
          <Button type="button" size="sm" variant="ghost" disabled={choosingFiles}
            aria-label={`Remove ${file.name}`} onClick={() => onAttachments(files.filter(item => item.id !== file.id))}>
            <X size={14} aria-hidden="true" />
          </Button>
        </li>)}
      </ul>}
      {draggingFiles && acceptsDrop && <div className="composer-drop-hint" aria-hidden="true">
        <Paperclip size={16} />{remaining > 0 ? 'Drop files to attach' : 'Attachment limit reached'}
      </div>}
      {attachmentError && <p className="attachment-error" role="alert">{attachmentError}</p>}
      <div className={inlineControls ? 'composer-line' : undefined}>
        {inlineControls && addMenu}
      <div className={styles.field} data-editor-field="" data-design-field={chat.design || undefined}>
        <Textarea ref={editor} className={`composer-field ${promptPreview ? styles.masked : ''}`} label="Task" value={display}
          aria-controls={mention && !choosingFiles ? projectFilesId : templates.length ? templatesId : undefined}
          aria-activedescendant={mention && !choosingFiles && activeFile >= 0 ? `${projectFilesId}-${activeFile}` : templates.length ? `${templatesId}-${activeTemplate}` : undefined} data-suggested={suggestion ? '' : undefined} readOnly={capturing}
          aria-description={busyHint}
          placeholder={waveform && !recordingAnswer ? 'Your words appear here…' : busyHint ?? suggestion ?? (question ? (russianBudget ? 'Ответьте агенту…' : 'Reply to the agent…') : russianBudget ? (code ? 'Задайте вопрос о коде или опишите изменения…' : 'Введите сообщение…') : chat.mode === 'code' ? 'Ask about your code or describe a change…' : designStart ? 'Describe what you want to create…' : chat.design ? 'Reply' : home ? 'How can I help today?' : 'Ask anything…')}
          autoFocus={focusOnMount && chat.entries.length === 0} rows={1}
          onScroll={event => { if (mirror.current) mirror.current.scrollTop = event.currentTarget.scrollTop; }}
          onFocus={event => setCaret(event.currentTarget.selectionStart)}
          onSelect={event => {
            const { selectionStart, selectionEnd } = event.currentTarget;
            setCaret(selectionStart === selectionEnd ? selectionStart : null);
          }}
          onBlur={() => { setCaret(null); setTemplatesDismissed(true); }}
          onPaste={event => {
            if (capturing || event.clipboardData.files.length) return;
            const text = linksFromClipboard(event.clipboardData);
            if (!text) return;
            event.preventDefault();
            const { selectionStart, selectionEnd, value } = event.currentTarget;
            onDraft(value.slice(0, selectionStart) + text + value.slice(selectionEnd));
            const cursor = selectionStart + text.length;
            setCaret(cursor);
            requestAnimationFrame(() => editor.current?.setSelectionRange(cursor, cursor));
          }}
          onChange={event => {
            setTemplateIndex(0);
            setTemplatesDismissed(false);
            setFileIndex(0);
            setMentionsDismissed(false);
            setCaret(event.currentTarget.selectionStart);
            onDraft(event.currentTarget.value);
          }} onKeyDown={onEditorKey} />
        {chat.design && !designStart && sendButton}
        {promptPreview && <div ref={mirror} className={`${styles.words} chat-font`} aria-hidden="true">
          {chat.prompt}{chat.prompt && !/\s$/u.test(chat.prompt) ? ' ' : ''}
          {(promptPreview.match(/\S+|\s+/gu) ?? []).map((part, index) => /^\s/u.test(part) ? part
            : <span key={`${index}:${part}`} className={styles.word} data-dictated-word>{part}</span>)}
        </div>}
      </div>
        {inlineControls && <div className="code-send">{voiceControls}{sendButton}</div>}
      </div>
      {capturing && <VoiceMound level={voice.level} listening={voice.phase === 'listening'} words={mirror} preview={promptPreview} />}
      {waveform && <div className={styles.voiceLine} aria-label="Voice input">
        <span className={styles.status} role="status">{status}</span>
        {voice.phase === 'listening' && <span className={styles.timer} aria-hidden="true">
          {Math.floor(voice.seconds / 60)}:{String(voice.seconds % 60).padStart(2, '0')}
        </span>}
        {voice.phase === 'downloading' && <progress className={styles.progress} aria-label="Voice model download" max={1} value={voice.progress} />}
      </div>}
      {voice.error && <div className={styles.error} role="alert">{voice.error}</div>}
      {!inlineControls && actions}
    </div>
    {inlineControls && actions}
    {!code && !chat.design && (!home || chat.output) && <div className="composer-config" role="group" aria-label="Session setup">
      {!home && !code && projectButton}
      {outputControl}
      {!home && modelControls}
    </div>}
    {showStarterPrompts && !starter && !display && !files.length && !waveform && !chat.skill && !live.running &&
      <div className="composer-starters" role="group" aria-label="Start with a prompt or skill">
        {starters.map(choice => <Button key={choice.title} type="button" size="sm" variant="ghost"
          disabled={disabled} onClick={() => showStarter(choice)}><choice.Icon size={15} aria-hidden="true" />{choice.title}</Button>)}
        {home && <Button type="button" size="sm" variant="ghost" disabled={disabled}
          onClick={() => showStarter(starters[Math.floor(Math.random() * starters.length)])}>
          <Sparkles size={15} aria-hidden="true" />Anna’s choice
        </Button>}
        {showSkills && skills.slice(0, 2).map(skill => <Button key={`${skill.folder}:${skill.id}`} type="button" size="sm" variant="ghost"
          title={`Use skill: ${skill.name}`} disabled={disabled} onClick={() => { onUseSkill(skill, ''); editor.current?.focus(); }}>
          <Sparkles size={15} aria-hidden="true" />{skill.name}
        </Button>)}
      </div>}
  </form>;
}
