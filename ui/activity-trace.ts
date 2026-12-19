import type { BudgetPause, BudgetUsage, ModelBudget } from './budget';
import type { AgentEvent, ReviewVerdict, ScenarioActivity, ScenarioChange, ScenarioStepResult, SourceRoute, SubagentEvent, SubagentOutcome, ToolStatus, WebSearchAttempt } from './desktop';

export type TraceOutcome = 'running' | 'complete' | 'prepared' | 'paused' | 'waiting' | 'canceled' | 'failed' | 'interrupted';

export type ToolActivity = {
  id: string;
  kind: 'tool';
  callId: string;
  at: number;
  name: string;
  input: string;
  result?: string;
  commandOutput?: string;
  timing?: Extract<AgentEvent, {type: 'check_timing'}>;
  status?: ToolStatus;
  finishedAt?: number;
  browserAt?: number;
  fileAction?: FileAction;
  designTarget?: { path: string; refining: boolean };
  extension?: ReturnType<typeof traceExtension>;
  rejectedDraft?: string;
};

type ReasoningActivity = { id: string; kind: 'reasoning'; at: number; text: string };

type ModelActivity = { id: string; kind: 'model'; at: number; round: number };

export type SubagentActivity = {
  model?: string;
  tokens?: number | null;
  cost?: number | null;
  contextPercent?: number | null;
  id: string;
  kind: 'subagent';
  agentId: string;
  editing?: boolean;
  reviewId?: string;
  verification?: {
    candidate: string;
    evidence: string[];
    historyMessages: number;
    workspaceVersion?: string;
    verdict?: ReviewVerdict;
  };
  callId: string;
  title: string;
  task: string;
  at: number;
  outcome: 'running' | SubagentOutcome;
  result?: string;
  finishedAt?: number;
  steps: (ToolActivity | ModelActivity | ReasoningActivity)[];
};

type ContextActivity = {
  id: string;
  kind: 'context';
  at: number;
  result?: { messages: number; before: number; after: number; summary: string } | { error: string };
};

export type ScenarioAttempt = {
  steps: { label: string; started?: boolean; result?: ScenarioStepResult }[];
  finished?: { passed: boolean; error: string | null };
  visualReview?: string;
  changes?: ScenarioChange[];
};

export type BrowserScenarioActivity = ScenarioAttempt & {
  id: string; kind: 'browser-scenario'; at: number;
  title: string; viewport: 'desktop' | 'mobile'; project: string;
  retries?: ScenarioAttempt[];
  source?: string;
  saved?: boolean;
  recordingError?: string;
};

export function scenarioAttempt(event: Extract<ScenarioActivity, { type: 'started' }>): ScenarioAttempt {
  return { steps: event.steps.map(label => ({ label })), changes: event.changes };
}

function updateAttempt(attempt: ScenarioAttempt, event: Exclude<ScenarioActivity, { type: 'started' | 'run_recorded' | 'recording_failed' }>): ScenarioAttempt {
  if (event.type === 'finished') return { ...attempt, finished: { passed: event.passed, error: event.error } };
  if (event.type === 'visual_reviewed') return { ...attempt, visualReview: traceText(event.summary) };
  return {
    ...attempt,
    steps: attempt.steps.map((step, index) => index !== event.index ? step
      : event.type === 'step_started' ? { ...step, started: true } : { ...step, result: event.step }),
  };
}

export function addScenarioEvent(scenario: BrowserScenarioActivity, number: number, event: ScenarioActivity): BrowserScenarioActivity {
  if (event.type === 'run_recorded') return { ...scenario, source: event.source, saved: event.saved, recordingError: undefined };
  if (event.type === 'recording_failed') return { ...scenario, recordingError: event.error };
  if (number === 1) return event.type === 'started' ? scenario : { ...scenario, ...updateAttempt(scenario, event) };
  const retries = scenario.retries ?? [];
  if (event.type === 'started') return { ...scenario, retries: [...retries, scenarioAttempt(event)] };
  return { ...scenario, retries: retries.map((attempt, index) => index === number - 2 ? updateAttempt(attempt, event) : attempt) };
}

export type TraceStep =
  | ToolActivity
  | ModelActivity
  | ReasoningActivity
  | ContextActivity
  | { id: string; kind: 'workspace-inspection'; at: number; paths: string[] | null; sources?: string[]; incomplete: boolean }
  | SubagentActivity
  | BrowserScenarioActivity
  | ({ id: string; kind: 'output-selected'; at: number } & Omit<Extract<AgentEvent, { type: 'output_selected' }>, 'type'>)
  | { id: string; kind: 'source-route'; at: number; decision: SourceRoute }
  | { id: string; kind: 'web-search-attempt'; at: number; attempt: WebSearchAttempt }
  | ({ id: string; kind: 'web-citations'; at: number } & Omit<Extract<AgentEvent, { type: 'web_citations' }>, 'type'>)
  | { id: string; kind: 'preview-draft'; at: number; source: string; error: string | null }
  | ({ id: string; kind: 'artifact-check'; at: number } & Omit<Extract<AgentEvent, { type: 'artifact_checked' }>, 'type'>)
  | { id: string; kind: 'text'; at: number }
  | { id: string; kind: 'task-start'; at: number; mode: 'start' | 'prepare_only'; reason?: string; assumption?: string; stopBefore?: string }
  | { id: string; kind: 'progress'; at: number; text: string }
  | { id: string; kind: 'user-message'; at: number }
  | { id: string; kind: 'steering'; at: number }
  | { id: string; kind: 'approval'; at: number; title: string; allowed?: boolean }
  | { id: string; kind: 'question'; at: number };

export type TraceEntry = {
  id: string;
  kind: 'trace';
  startedAt: number;
  duration: number;
  outcome: TraceOutcome;
  contextUsage?: { estimated: number; limit: number };
  outputTokens?: number;
  conditions?: ModelBudget;
  budget?: BudgetUsage;
  budgetPause?: BudgetPause;
  progress?: string;
  selectedSkill?: string;
  workspace?: string;
  steps: TraceStep[];
};

export function isEmptyReplyError(text: string) {
  return text.startsWith('The model did not return a reply.');
}

type FileAction = { verb: 'Read' | 'Edit' | 'Write'; path: string; lineDelta?: number; lines?: { added: number; removed: number } };

function replacementLines(before: string, after: string) {
  const lines = (text: string) => text.replace(/\r\n/g, '\n').match(/[^\n]*\n|[^\n]+$/g) ?? [];
  const original = lines(before), updated = lines(after);
  if (original.length * updated.length > 250_000) return;
  const common = new Uint32Array(updated.length + 1);
  for (const line of original) {
    let diagonal = 0;
    for (let column = 1; column < common.length; column++) {
      const above = common[column];
      common[column] = line === updated[column - 1] ? diagonal + 1 : Math.max(above, common[column - 1]);
      diagonal = above;
    }
  }
  const unchanged = common[updated.length];
  return { added: updated.length - unchanged, removed: original.length - unchanged };
}

export function fileAction(name: string, input: string): FileAction | undefined {
  if (name !== 'read_file' && name !== 'replace_text' && name !== 'write_artifact') return;
  let args;
  try { args = JSON.parse(input); } catch { return; }
  const path = name === 'write_artifact' ? args?.name : args?.path;
  if (typeof path !== 'string' || !path.trim() || path.length > 1024 || /[\r\n]/u.test(path)) return;
  if (name === 'read_file') return { verb: 'Read', path };
  if (name === 'write_artifact') return { verb: 'Write', path };
  const lineBreaks = (text: string) => text.split('\n').length - 1;
  const lineDelta = typeof args.before === 'string' && typeof args.after === 'string'
    ? lineBreaks(args.after) - lineBreaks(args.before) : undefined;
  return { verb: 'Edit', path, lineDelta, lines: typeof args.before === 'string' && typeof args.after === 'string'
    ? replacementLines(args.before, args.after) : undefined };
}

export function rejectedDestination(result: string) {
  if (!result.startsWith('Tool error: Remote version conflict. The connector rejected the write.')) return;
  const path = result.split('\n')[1];
  if (!path?.startsWith('Destination: ')) return;
  try {
    const value = JSON.parse(path.slice('Destination: '.length));
    if (typeof value === 'string') return value;
  } catch { /* Older traces have no destination. */ }
}

const displayLimit = 12_000;

export function traceText(value: string) {
  return value.length > displayLimit ? `${value.slice(0, displayLimit)}\n\n[Output shortened in the activity trace]` : value;
}

export const toolNames: Record<string, string> = {
  current_weather: 'Get weather',
  load_tools: 'Load tool schemas',
  submit_cited_answer: 'Deliver cited answer',
  propose_skills: 'Propose personal skill',
  show_quiz: 'Show practice questions',
  show_translation: 'Translate passage',
  show_chart: 'Show chart',
  show_diagram: 'Show diagram',
  show_visual: 'Show interactive visual',
  search_images: 'Search for images',
  show_itinerary: 'Show itinerary',
  search_chat_history: 'Search chat history', list_recent_chats: 'Find recent chats', read_chat_history: 'Read original messages',
  catalog_capabilities: 'List source capabilities', route_source: 'Choose source route', web_read: 'Read public page', web_search: 'Search the public web',
  route_result: 'Choose result format and destination',
  build_web_artifact: 'Build interactive app',
  read_web_artifact: 'Read app source',
  create_document: 'Create document outline',
  write_document_section: 'Write document section',
  verify_document: 'Reopen and verify document',
  prepare_skill: 'Prepare source material',
  prepare_document_outline: 'Prepare document outline',
  fill_document_outline: 'Fill and save Word document',
  write_docx: 'Create Word document', edit_docx: 'Save revised Word document', read_docx: 'Read Word attachment',
  run_preview_scenario: 'Run browser scenario', start_preview: 'Start preview', inspect_preview: 'Check preview',
  task_start: 'Task start', user_message: 'Progress or message', read_file: 'Read file', replace_text: 'Change file', run_check: 'Run check', check_project_commands: 'Check available commands',
  inspect_macos: 'Check Mac resources',
  start_project_process: 'Start project command', read_project_process: 'Read command output',
  write_project_process: 'Send command input', stop_project_process: 'Stop project command', list_project_processes: 'Find project commands', write_artifact: 'Save artifact', ask_user: 'Ask a question',
  delegate_explore: 'Delegate to Explorer', delegate_code: 'Delegate to Editor', read_skill: 'Read skill', mcp_tools: 'List MCP tools', mcp_call: 'Call MCP tool',
};

export function toolLabel(name: string) {
  return Object.hasOwn(toolNames, name) ? toolNames[name] : name;
}

export function reusedCheckResult(result?: string) {
  return result?.startsWith('[Reused a successful pytest run') === true || result?.startsWith('[Reused a successful unittest run') === true;
}

export function traceExtension(name: string, input: string): { kind: 'skill' | 'connector'; name: string } | undefined {
  const skill = name === 'read_skill';
  if (!skill && name !== 'mcp_tools' && name !== 'mcp_call') return;
  try {
    const args = JSON.parse(input);
    const label = skill ? args?.id : args?.server;
    if (typeof label !== 'string' || !label.trim()) return;
    return { kind: skill ? 'skill' : 'connector', name: label.trim() };
  } catch {
    return;
  }
}

// Preserve the original identifier for audits. Only the final, public name belongs in status UI.
const connectorNames = new Map(Object.entries({
  context7: 'Context7', github: 'GitHub', gitlab: 'GitLab', deepwiki: 'DeepWiki',
  'openai-docs': 'OpenAI Docs', 'cloudflare-docs': 'Cloudflare Docs', youtrack: 'YouTrack',
  notion: 'Notion', linear: 'Linear', figma: 'Figma', canva: 'Canva', slack: 'Slack',
}));

export function displayExtension(step: ToolActivity) {
  const source = step.extension ?? traceExtension(step.name, step.input);
  if (!source || !/^[\w.-]+(?::[\w.-]+)*$/u.test(source.name)) return;
  const id = source.name.split(':').at(-1)!;
  const name = source.kind === 'connector' ? connectorNames.get(id.toLowerCase()) ?? id : id;
  return { kind: source.kind, name };
}

const toolStatusLabels: Record<ToolStatus, string> = {
  succeeded: 'Finished',
  failed: 'Error',
  unavailable: 'Unavailable',
  permission_denied: 'Declined',
  canceled: 'Canceled',
  retryable_error: 'Retryable',
  outcome_unknown: 'Outcome unknown',
};

export function loadedSchemaNames(result: string | undefined): string[] {
  if (!result) return [];
  try {
    const { loaded } = JSON.parse(result);
    return Array.isArray(loaded) ? loaded.flatMap(entry =>
      typeof entry?.name === 'string' ? [toolLabel(entry.name)] : []) : [];
  } catch {
    return [];
  }
}

export function toolStatus(result: string | undefined, unfinished: string, status?: ToolStatus) {
  if (status && Object.hasOwn(toolStatusLabels, status)) return toolStatusLabels[status];
  if (result === undefined) return unfinished;
  if (/^(?:Tool error: Approval was declined|(?:Change not applied|Artifact not saved|Command not run)\. Approval was declined)/u.test(result)) return 'Declined';
  if (result.startsWith('Tool error:')) return 'Error';
  return 'Finished';
}

export function addSubagentEvent(agent: SubagentActivity, event: SubagentEvent, at: number): SubagentActivity {
  const id = `${agent.id}-${agent.steps.length}`;
  switch (event.type) {
    case 'usage': {
      const sum = (prior: number | null | undefined, value: number | null) =>
        prior === null || value == null ? null : (prior ?? 0) + value;
      return { ...agent, tokens: sum(agent.tokens, event.tokens), cost: sum(agent.cost, event.cost), contextPercent: event.context_percent };
    }
    case 'model_requested':
      return { ...agent, model: event.model || agent.model, steps: [...agent.steps, { id, kind: 'model', at, round: event.round }] };
    case 'reasoning':
      return { ...agent, steps: recordReasoning(agent.steps, id, event.text, at) };
    case 'tool_started':
      return { ...agent, steps: [...agent.steps, { id, kind: 'tool', callId: event.id, at, name: event.name, input: traceText(event.input), extension: traceExtension(event.name, event.input), fileAction: fileAction(event.name, event.input) }] };
    case 'tool_finished': {
      const index = agent.steps.findLastIndex(step => step.kind === 'tool' && step.callId === event.id && step.finishedAt === undefined);
      return { ...agent, steps: agent.steps.map((step, position) => position === index
        ? { ...step, result: traceText(event.result), status: event.status, finishedAt: at } : step) };
    }
  }
}


export function recordReasoning<T extends Exclude<TraceStep, ReasoningActivity>>(steps: (T | ReasoningActivity)[], id: string, text: string, at: number) {
  const last = steps.at(-1);
  if (last?.kind === 'reasoning') {
    return [...steps.slice(0, -1), { ...last, text: last.text + text }];
  }
  return [...steps, { id, kind: 'reasoning' as const, text, at }];
}
