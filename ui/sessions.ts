import type { DiffComment } from './diff-review';
import type { TraceEntry } from './activity-trace';
import type { ChatCard, QuizProgress, VisualCaption } from './chat-cards';
import type { AgentDecision, Artifact, BrowserPage, ChatAttachment, CloudProvider, Connection, ConnectorSuggestion, ModelProfile, OutputChoice, Permission, ProviderConnection, WorktreeDiff } from './desktop';

export type QueuedMessage = { id: string; text: string; files?: ChatAttachment[]; output?: OutputChoice };
export const outputLabels: Record<OutputChoice, string> = { docs: 'Docs', design: 'Design', artifact: 'Artifact' };
export type UserEntry = QueuedMessage & { kind: 'user'; at?: number; model?: string; extension?: Pick<SelectedSkill, 'kind' | 'name'> };
export type ArtifactDelivery = { turnId: string; project: string; keepLinks?: boolean };
export type BrowserPageEntry = BrowserPage & { id: string; kind: 'browser-page' };

export type Entry =
  | UserEntry
  | { id: string; kind: 'agent'; text: string; replyTo?: string; complete?: boolean; at?: number; artifactDelivery?: ArtifactDelivery }
  | { id: string; kind: 'task-start'; text: string; assumption?: string; mode: 'start' | 'prepare_only' }
  | { id: string; kind: 'agent-message'; text: string; replyTo?: string; at?: number }
  | { id: string; kind: 'chat-card'; card: ChatCard; caption?: VisualCaption; quizProgress?: QuizProgress; savedSkills?: string[] }
  | BrowserPageEntry
  | { id: string; kind: 'connector-suggestion'; suggestion: ConnectorSuggestion; dismissed?: boolean }
  | { id: string; kind: 'error'; text: string }
  | (AgentDecision & { kind: 'decision' })
  | { id: string; kind: 'artifact'; file: Artifact; turnId?: string }
  | TraceEntry
  | { id: string; kind: 'thought'; duration: number }
  | { id: string; kind: 'tool'; name: string; input: string; result?: string; callId: string };

export const defaultConnections = {
  ollama: { baseUrl: 'http://127.0.0.1:11434/v1', model: 'qwen3:4b-instruct' },
  lmstudio: { baseUrl: 'http://127.0.0.1:1234/v1', model: '' },
  openai: { baseUrl: 'https://api.openai.com/v1', model: '' },
  anthropic: { baseUrl: 'https://api.anthropic.com/v1', model: '' },
};

export type Preset = keyof typeof defaultConnections | 'custom';
export type ModelSelection = { preset: Preset; connection: Connection };
export const providerNames: Record<Preset, string> = {
  ollama: 'Ollama',
  lmstudio: 'LM Studio',
  openai: 'OpenAI',
  anthropic: 'Anthropic',
  custom: 'OpenAI-compatible',
};

export function cloudProvider(preset: Preset): CloudProvider | null {
  return preset === 'openai' || preset === 'anthropic' ? preset : null;
}

export function modelConnection({ preset, connection }: ModelSelection): ProviderConnection {
  const { baseUrl, model, chatOnly, contextWindow, profileId, reasoningEffort } = connection;
  const catalog = preset === 'ollama' || preset === 'lmstudio' || preset === 'custom' ? preset : null;
  return { baseUrl, model, chatOnly, contextTokens: contextWindow?.tokens, provider: cloudProvider(preset), catalog, profileId, reasoningEffort };
}

export function modelKey({ preset, connection }: ModelSelection): string {
  return connection.profileId ? `profile:${connection.profileId}`
    : JSON.stringify([preset, connection.baseUrl, connection.model]);
}

export function profileModel(profile: ModelProfile, chatOnly?: boolean): ModelSelection {
  return { preset: 'custom', connection: {
    baseUrl: profile.baseUrl, model: profile.model, profileId: profile.id, profileName: profile.name,
    contextWindow: { source: 'manual', tokens: profile.contextWindow },
    reasoningEffort: profile.defaultEffort ?? undefined, chatOnly,
  } };
}

export function profileEffort(profile: ModelProfile, level?: string): string | undefined {
  return level && profile.efforts.includes(level) ? level : profile.defaultEffort ?? undefined;
}

export function selectComposerModel(chat: Chat, next: ModelSelection): Partial<Chat> {
  const key = modelKey(next);
  const previous = { preset: chat.preset, connection: chat.connection };
  const seen = new Set([key]);
  const recentModels = [previous, ...(chat.recentModels ?? [])].filter(model => {
    const identity = modelKey(model);
    if (model.connection.profileId || !model.connection.model.trim() || seen.has(identity)) return false;
    seen.add(identity);
    return true;
  }).slice(0, 5);
  return { preset: next.preset, connection: { ...next.connection, chatOnly: chat.connection.chatOnly }, recentModels };
}

export type Mode = 'chat' | 'code';
export type ModeAttention = 'waiting' | 'unread';
export type View = 'session' | 'projects' | 'artifacts' | 'design' | 'plugins' | 'scheduled' | 'customize';
export type SelectedSkill = { id: string; name: string; folder: string; kind?: 'agent' };

export const greetings = [
  'What would you like to work on?',
  'What’s on your mind?',
  'What should we try today?',
  'Ready when you are.',
  'Where should we start?',
] as const;

export type Chat = {
  id: string;
  mode: Mode;
  greeting: number;
  title: string;
  updatedAt?: number;
  unreadResult?: boolean;
  renamed?: boolean;
  titlePending?: boolean;
  pinned?: boolean;
  group?: string;
  plan?: boolean;
  bypassPermissions?: boolean;
  design?: boolean;
  output?: OutputChoice;
  skill?: SelectedSkill;
  folder: string | null;
  worktree?: string;
  diffComments?: DiffComment[];
  archived?: boolean;
  prompt: string;
  attachments?: ChatAttachment[];
  queued?: QueuedMessage[];
  queuePaused?: boolean;
  preset: Preset;
  connection: Connection;
  recentModels?: ModelSelection[];
  entries: Entry[];
};

export type LiveChat = {
  running: boolean;
  status: string;
  permission: Permission | null;
  diff: WorktreeDiff | null;
  diffError: string | null;
  previewRevision?: string;
  previewActive?: boolean;
  steeringId?: string;
  streamingReply?: string;
};

export const ready: LiveChat = {
  running: false, status: 'Ready', permission: null, diff: null, diffError: null,
};

export type SessionWait = { kind: 'approval' | 'question'; text: string; questionId?: string };

export function sessionWait(question?: AgentDecision | null, live?: LiveChat): SessionWait | undefined {
  if (live?.permission) return { kind: 'approval', text: live.permission.title };
  if (question && !live?.running) return { kind: 'question', text: question.prompt, questionId: question.id };
}

export function chatActivityAt(chat: Chat): number {
  const valid = (value?: number): value is number => typeof value === 'number' && value > 0 && value <= 8.64e15;
  if (valid(chat.updatedAt)) return chat.updatedAt;
  for (let index = chat.entries.length - 1; index >= 0; index--) {
    const entry = chat.entries[index];
    const at = entry.kind === 'trace' ? entry.startedAt : 'at' in entry ? entry.at : undefined;
    if (valid(at)) return at;
  }
  return 0;
}

const key = 'agent-harness/workbench/v1';

export function id() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), value => value.toString(16).padStart(2, '0')).join('');
}

export function newChat(source?: Chat, mode: Mode = source?.mode ?? 'chat', previousGreeting = source?.greeting): Chat {
  const choices = greetings.map((_, index) => index).filter(index => index !== previousGreeting);
  const greeting = choices[Math.floor(Math.random() * choices.length)];
  return {
    id: id(), mode, greeting, updatedAt: Date.now(), title: mode === 'code' ? 'Untitled session' : 'Untitled chat', folder: null, prompt: '', entries: [],
    preset: source?.preset ?? 'ollama',
    connection: source?.connection ?? defaultConnections.ollama,
  };
}

export function restoreChats(): { chats: Chat[]; active: string } {
  try {
    const saved = JSON.parse(localStorage.getItem(key) ?? 'null');
    if (Array.isArray(saved?.chats) && saved.chats.length) {
      const chats: Chat[] = saved.chats.map((chat: Chat, index: number) => ({
        ...chat,
        mode: chat.mode === 'code' ? 'code' : 'chat',
        queuePaused: !!chat.queued?.length,
        entries: chat.entries.map(entry => entry.kind === 'trace' && entry.outcome === 'running'
          ? { ...entry, outcome: 'interrupted' as const } : entry),
        group: typeof chat.group === 'string' ? chat.group.trim().slice(0, 60) || undefined : undefined,
        greeting: Number.isInteger(chat.greeting) && chat.greeting >= 0 && chat.greeting < greetings.length
          ? chat.greeting : (parseInt(chat.id.slice(0, 8), 16) || index) % greetings.length,
      }));
      return { chats, active: chats.some(chat => chat.id === saved.active) ? saved.active : chats[0].id };
    }
  } catch {
    // Invalid local state can be replaced by a fresh session.
  }
  const chat = newChat();
  return { chats: [chat], active: chat.id };
}

export function storeChats(chats: Chat[], active: string) {
  localStorage.setItem(key, JSON.stringify({ chats, active }));
}

export function completedReplies(entries: Entry[]) {
  const replies = new Map<string, UserEntry | null>();
  const prompts = new Map<string, UserEntry>();
  let previous: UserEntry | null = null;
  let legacyReply: string | undefined;
  function flush() {
    if (legacyReply) replies.set(legacyReply, previous);
    legacyReply = undefined;
  }
  for (const entry of entries) {
    if (entry.kind === 'user') {
      flush();
      previous = entry;
      prompts.set(entry.id, entry);
    } else if (entry.kind === 'agent') {
      if (entry.complete) replies.set(entry.id, (entry.replyTo ? prompts.get(entry.replyTo) : previous) ?? null);
      else if (entry.complete === undefined) legacyReply = entry.id;
    } else if (entry.kind === 'decision' || entry.kind === 'error') {
      legacyReply = undefined;
    }
  }
  flush();
  return replies;
}

export function folderName(path: string) {
  return path.replace(/[\\/]+$/, '').split(/[\\/]/).at(-1) || path;
}

type MessageActivity = { session: string; date: string | null; model?: string };

export function localDate(date: Date) {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, '0')}-${String(date.getDate()).padStart(2, '0')}`;
}

export function messageActivity(chats: Chat[]): MessageActivity[] {
  return chats.flatMap(chat => chat.entries.flatMap((entry, index) => {
    if (entry.kind !== 'user') return [];
    const next = chat.entries[index + 1];
    const time = entry.at ?? (next?.kind === 'trace' ? next.startedAt : undefined);
    const date = time && Number.isFinite(new Date(time).getTime()) ? localDate(new Date(time)) : null;
    return [{ session: chat.id, date, model: entry.model }];
  }));
}
