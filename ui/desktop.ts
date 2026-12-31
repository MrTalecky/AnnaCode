import type { BudgetPause, BudgetUsage } from './budget';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import type { HistoryRequest, HistoryResult } from './chat-history';
import type { DiffLineAnchor } from './diff-review';
import type { ChatCard, SkillProposal, VisualCaption } from './chat-cards';

export function supportsScheduledWakeups() {
  return isTauri() && /Mac/u.test(navigator.platform);
}

export function setScheduledWakeups(times: { day: number; hour: number; minute: number }[]) {
  return invoke<void>('set_scheduled_wakeups', { times });
}

export type OutputChoice = 'chat' | 'docs' | 'design' | 'artifact';

export type UsageTokens = { tokens: number; responses: number };
export type UsageLimits = {
  at: number;
  values: {
    requests: number | null;
    requests_remaining: number | null;
    tokens: number | null;
    tokens_remaining: number | null;
    requests_reset?: string | null;
    tokens_reset?: string | null;
  };
};
export type UsageModel = { key: string; name: string; provider: string };
export type UsageTurn = {
  at: number;
  model: UsageModel;
  attempts: number;
  completed: number;
  input: UsageTokens;
  cache_read?: UsageTokens;
  cache_write?: UsageTokens;
  output: UsageTokens;
  rate_limits: UsageLimits | null;
};
export type UsageSnapshot = { loaded_at: number; sessions: { id: string; turns: UsageTurn[] }[] };

export function listUsage() {
  return invoke<UsageSnapshot>('list_usage');
}

export type ToolStatus = 'succeeded' | 'failed' | 'unavailable' | 'permission_denied' | 'canceled' | 'retryable_error' | 'outcome_unknown';

export type BrowserPage = { url: string; title: string; screenshot: string | null };
export type LiveBrowserStatus = {
  url: string | null; title: string | null; loading: boolean; can_go_back: boolean;
  can_go_forward: boolean; error: string | null; new_tab_url: string | null;
};
type LiveBrowserSurface = {
  id: string; initial_url: string | null; frame: { x: number; y: number; width: number; height: number };
};
export type LiveBrowserAction = { type: 'navigate'; url: string }
  | { type: 'back' | 'forward' | 'reload' | 'stop' | 'close' };

let browserCommand: Promise<void> = Promise.resolve();

export function liveBrowserAvailable() {
  return isTauri() && /Mac/i.test(navigator.userAgent);
}

function invokeBrowser(command: string, args: Record<string, unknown>) {
  const result = browserCommand.then(() => invoke<LiveBrowserStatus | null>(command, args));
  browserCommand = result.then(() => {}, () => {});
  return result;
}

export function updateBrowserSurface(surface: LiveBrowserSurface | null) {
  return invokeBrowser('live_browser_surface', { surface });
}

export function updateInteractiveArtifact(
  surface: { id: string; html?: string; frame: LiveBrowserSurface['frame'] } | null,
  close?: string,
) {
  return invokeBrowser('interactive_artifact_surface', { surface, close });
}

export function actOnBrowser(id: string, action: LiveBrowserAction) {
  return invokeBrowser('live_browser_action', { id, action });
}

export type SourceRoute = {
  source: 'user_data' | 'public_web' | 'project_preview' | 'native_app';
  operation: 'search' | 'read' | 'write' | 'render' | 'sign_in' | 'interact' | 'weather';
  capability: 'connector' | 'web' | 'browser' | 'native_app' | null;
  label: string | null;
  access: 'available' | 'approval_required' | 'permission_pending' | 'permission_denied' | 'unavailable' | 'outcome_unknown';
  reason: string;
};

export type SubagentEvent =
  | { type: 'usage'; tokens: number | null; cost: number | null; context_percent: number | null }
  | { type: 'model_requested'; round: number; model?: string }
  | { type: 'reasoning'; text: string }
  | { type: 'tool_started'; id: string; name: string; input: string }
  | { type: 'tool_finished'; id: string; result: string; status?: ToolStatus };
export type ReviewVerdict = 'passed' | 'failed' | 'blocked';
export type SubagentOutcome = 'complete' | 'failed' | 'canceled';

export type ScenarioStepResult = {
  passed: boolean;
  detail: string;
  duration_ms: number;
  screenshot: string | null;
  screenshot_error?: string;
};

export type ScenarioChange = { path: string; before: string; after: string };

export type ScenarioActivity =
  | { type: 'started'; title: string; viewport: 'desktop' | 'mobile'; project: string; steps: string[]; changes?: ScenarioChange[] }
  | { type: 'step_started'; index: number }
  | { type: 'step_finished'; index: number; step: ScenarioStepResult }
  | { type: 'run_recorded'; source: string; saved: boolean }
  | { type: 'recording_failed'; error: string }
  | { type: 'visual_reviewed'; summary: string }
  | { type: 'finished'; passed: boolean; error: string | null };

export type SavedScenario = {
  id: string; title: string; path: string | null; viewport: 'desktop' | 'mobile';
  steps: number; runnable: boolean;
};

export type SavedScenarioRun = {
  id: string; started_at: number; finished_at: number | null; source: 'agent' | 'manual';
  attempts: { number: number; labels: string[]; passed: boolean; steps: ScenarioStepResult[]; error: string | null }[];
};

export type ScenarioRunPage = { runs: SavedScenarioRun[]; next: string | null };

export function saveProjectScenario(project: string, source: string) {
  return invoke<string>('save_project_scenario', { project, source });
}

export function listProjectScenarios(project: string) {
  return invoke<SavedScenario[]>('list_project_scenarios', { project });
}

export function projectScenarioHistory(project: string, id: string, before?: string) {
  return invoke<ScenarioRunPage>('project_scenario_history', { project, id, before });
}

export function runProjectScenario(project: string, id: string) {
  return invoke<SavedScenarioRun>('run_project_scenario', { project, id });
}

export type CodeAuditEvidence = {
  current_probe?: { head: string; checks: number };
  current_python_test?: string;
  current_checks?: string[];
  current_independent_review?: boolean;
  coverage: 'complete' | 'partial' | 'unavailable';
  files: { path: string; change: 'added' | 'removed' | 'modified' }[];
  file_count: number;
};

export type AgentEvent =
  | { type: 'code_audit_started' }
  | { type: 'code_audit_finished'; evidence: CodeAuditEvidence }
  | { type: 'workspace_selected'; path: string; reassigned?: boolean }
  | { type: 'workspace_inspection'; paths: string[] | null; sources?: string[]; incomplete: boolean }
  | { type: 'context_compaction_started' }
  | { type: 'context_compacted'; messages: number; estimated_before: number; estimated_after: number; summary: string }
  | { type: 'context_compaction_failed'; error: string }
  | { type: 'task_started'; mode: 'start' | 'prepare_only'; text: string; reason?: string; assumption?: string; stop_before?: string }
  | { type: 'progress' | 'model_progress' | 'user_message'; text: string }
  | ({ type: 'model_budget' } & BudgetUsage)
  | ({ type: 'budget_paused' } & BudgetPause)
  | { type: 'chat_card'; card: ChatCard; caption?: VisualCaption }
  | { type: 'response_started' }
  | { type: 'model_phase'; phase: 'receiving' | 'retrying' }
  | { type: 'context_usage'; estimated: number; limit: number }
  | { type: 'turn_estimate'; output_tokens: number }
  | { type: 'turn_usage'; output_tokens: number }
  | { type: 'output_selected'; output: OutputChoice }
  | { type: 'input_steered'; id: string }
  | { type: 'reasoning'; text: string }
  | { type: 'text'; text: string }
  | { type: 'tool_started'; id: string; name: string; input: string }
  | { type: 'check_timing'; id: string; before_ms: number | null; approval_ms: number | null; command_ms: number | null; after_ms: number | null }
  | { type: 'tool_output'; id: string; stream: 'stdout' | 'stderr'; text: string }
  | { type: 'tool_finished'; id: string; name: string; result: string; status?: ToolStatus }
  | { type: 'workspace_switch_suggested'; path: string }
  | { type: 'external_action'; id: string; issue: string | null; url: string | null }
  | { type: 'source_routed'; decision: SourceRoute }
  | { type: 'browser_started'; id: string }
  | ({ type: 'browser_page' } & BrowserPage)
  | { type: 'connector_suggested'; suggestion: ConnectorSuggestion }
  | { type: 'web_search_attempt'; attempt: WebSearchAttempt }
  | { type: 'web_citations'; citations: WebCitation[]; issue: string | null }
  | { type: 'chat_history_requested'; id: number; request: HistoryRequest }
  | { type: 'artifact_available' | 'chat_artifact_available'; path: string }
  | { type: 'document_updated' | 'web_artifact_updated'; path: string }
  | { type: 'artifact_checked'; path: string; method: 'read_back' | 'parse_json' | 'parse_docx' | 'parse_pdf' | 'parse_xlsx' | 'parse_pptx' | 'reopen_document'; status: 'passed' | 'failed' | 'blocked'; error: string | null }
  | { type: 'design_activity'; kind: 'layout' | 'section' | 'field' | 'link' | 'button' | 'navigation' | 'header' | 'footer' | 'form' | 'table'; label: string; refining: boolean }
  | { type: 'preview_draft'; source: string; error: string | null }
  | { type: 'dev_preview_ready'; url: string }
  | { type: 'preview_scenario_activity'; id: string; attempt: number; event: ScenarioActivity }
  | { type: 'approval_requested'; id: number; permission: Omit<Permission, 'id'> }
  | { type: 'approval_resolved'; id: number; allowed: boolean }
  | { type: 'subagent_review_recovered'; review_id: string; task: string; interrupted: boolean }
  | { type: 'subagent_started'; id: string; parent_call_id: string; title: string; task: string; editing?: boolean }
  | { type: 'subagent_review_ready'; id: string; review_id: string }
  | { type: 'independent_review_started'; id: string; task: string; candidate: string; evidence: string[]; history_messages: number }
  | { type: 'independent_review_finished'; id: string; verdict: ReviewVerdict; summary: string; workspace_version?: string }
  | { type: 'subagent_activity'; id: string; event: SubagentEvent }
  | { type: 'subagent_finished'; id: string; outcome: SubagentOutcome; result: string };

export type WebSearchMode = 'automatic' | 'exa' | 'brave' | 'off';
export type WebCitation = { marker: string; claim: string; excerpt: string; url: string; host: string };

export type WebSearchAttempt = { provider: string; status: ToolStatus; detail: string; fallback: boolean; skipped: boolean };
export type ConnectorSuggestion = { id: string; label: string; operation: 'search' | 'read' | 'write'; purpose?: string };

export type Permission = { id: number; title: string; details: string };
export type WorktreeDiff = { summary?: boolean; workspace: string; base: string | null; branch?: string | null; target?: string | null; merged?: boolean | null; status: string; patch: string };
export type DiffSource = { first_line: number; lines: string[] };
export type WorktreeReview = { base: string; files: string[]; patch: string; applied_files: string[] };
export type CloudProvider = 'openai' | 'anthropic';
export type CredentialTarget = { kind: 'cloud'; provider: CloudProvider } | { kind: 'custom'; baseUrl: string } | { kind: 'brave_search' };
export type ContextWindow = { tokens: number; source: 'manual' | 'reported' };
export type ModelPolicy = {
  mode: 'auto' | 'standard' | 'guided';
  connectSecs: number;
  firstSecs: number;
  idleSecs: number;
  summarySecs: number;
};
export type Connection = { policy?: ModelPolicy; baseUrl: string; model: string; chatOnly?: boolean; contextWindow?: ContextWindow; profileId?: string; profileName?: string; reasoningEffort?: string };
export type AgentRoutes = Partial<Record<'explorer' | 'editor' | 'local' | 'verifier',
  { profileId: string; baseUrl: string; model: string }>>;
export type ProviderConnection = Omit<Connection, 'contextWindow' | 'profileName'> & { agentRoutes?: AgentRoutes; provider: CloudProvider | null; contextTokens?: number; catalog: 'ollama' | 'lmstudio' | 'custom' | null };
export type ModelProbe = { streaming: boolean; tools: boolean; detail: string; context_tokens: number | null };
export type DecisionAnswer = number | 'skip' | { text: string };
export type AgentDecision = {
  followups?: Pick<AgentDecision, 'prompt' | 'options' | 'recommendation'>[];
  id: string;
  prompt: string;
  options: { label: string; detail: string }[];
  recommendation: number;
  suggested_reply: string | null;
  can_skip?: boolean;
};

export type ChatAttachment = { id: string; name: string; projectPath?: string };
export const attachmentLimit = 4;

export function pickAttachments(sessionId: string, remaining: number, documents: boolean) {
  return invoke<ChatAttachment[]>('pick_attachments', { sessionId, remaining, documents });
}

export function listProjectAttachments(sessionId: string, project: string, query: string, exactName?: boolean) {
  return invoke<string[]>('list_project_attachments', { sessionId, project, query, exactName });
}

export async function attachProjectFile(sessionId: string, project: string, path: string, documents: boolean) {
  const attachment = await invoke<ChatAttachment>('attach_project_file', { sessionId, project, path, documents });
  return { ...attachment, name: path.split('/').at(-1) ?? attachment.name, projectPath: path };
}

async function encodeLocalFiles(dropped: File[]) {
  const files = [];
  for (const file of dropped) {
    if (file.size > 4 * 1024 * 1024) throw new Error(`${file.name}: Attachments can be up to 4 MiB each.`);
    const bytes = new Uint8Array(await file.arrayBuffer());
    let binary = '';
    for (let offset = 0; offset < bytes.length; offset += 16384) {
      binary += String.fromCharCode(...bytes.subarray(offset, offset + 16384));
    }
    files.push({ name: file.name, base64: btoa(binary) });
  }
  return files;
}

export async function attachDroppedFiles(sessionId: string, dropped: File[], remaining: number, documents: boolean) {
  if (!remaining || dropped.length > remaining) throw new Error(`You can attach up to four files per message. Slots left: ${remaining}.`);
  const files = await encodeLocalFiles(dropped);
  return invoke<ChatAttachment[]>('store_dropped_attachments', { sessionId, remaining, documents, files });
}

export function generateTitle(connection: ProviderConnection, prompt: string) {
  return invoke<string | null>('generate_title', { connection, prompt });
}

export function openWorkspace(sessionId: string) {
  return invoke<string | null>('open_workspace', { sessionId });
}

export function worktreeDiff(sessionId: string, summary = false) {
  return invoke<WorktreeDiff>('worktree_diff', { sessionId, summary });
}

export function readDiffSource(sessionId: string, anchor: DiffLineAnchor) {
  return invoke<DiffSource>('read_diff_source', { sessionId, anchor });
}


export function readWorktreeReview(sessionId: string, reviewId: string) {
  return invoke<WorktreeReview>('read_worktree_review', { sessionId, reviewId });
}

export function applyWorktreeReview(sessionId: string, reviewId: string, files: string[]) {
  return invoke<WorktreeReview>('apply_worktree_review', { sessionId, reviewId, files });
}

export function openIncognito(sessionId: string) {
  return invoke<void>('open_incognito', { sessionId });
}

export function closeIncognito(sessionId: string) {
  return invoke<void>('close_incognito', { sessionId });
}

export function respondChatHistory(sessionId: string, turnId: string, requestId: number, result: { Ok: HistoryResult } | { Err: string }) {
  return invoke<void>('respond_chat_history', { sessionId, turnId, requestId, result });
}

export async function runTurn(
  sessionId: string,
  connection: ProviderConnection,
  request: { id: string; prompt: string; plan: boolean; auto_workspace?: boolean; code_audit?: boolean; bypass_permissions?: boolean; background?: boolean; continuation?: boolean; design?: boolean; output?: OutputChoice; preview?: boolean; personal_context?: string; withheld_project_topics?: string[][]; web_search_mode?: WebSearchMode; history_reference_off?: boolean; seen_connector_suggestions?: string[]; attachment_ids?: string[]; review_workspace?: string;
    decision?: { id: string; skip: boolean }; selected_agent?: string },
  skillId: string | null,
  onEvent: (event: AgentEvent) => void,
  incognito = false,
) {
  let finish: (() => void) | undefined;
  const finished = new Promise<void>(resolve => { finish = resolve; });
  const events = new Channel<AgentEvent | { type: 'turn_finished' }>(event => {
    if (event.type === 'turn_finished') finish?.();
    else onEvent(event);
  });
  const [completion] = await Promise.all([
    invoke<{ status: 'saved'; question: AgentDecision | null; prepared: boolean; paused: boolean } | { status: 'failed'; error: string } | {status:'detached'; question?: never; prepared?: never}>(
      'run_turn', { sessionId, connection, request: { ...request, incognito }, skillId, events },
    ),
    finished,
  ]);
  if (completion.status === 'failed') throw new Error(completion.error);
  return completion;
}

export type ModelProfile = {
  id: string;
  baseUrl: string;
  model: string;
  name: string;
  apiKeyEnv: string | null;
  contextWindow: number;
  input: ('text' | 'image')[];
  efforts: string[];
  defaultEffort: string | null;
};

export function listModelProfiles() {
  return invoke<ModelProfile[]>('list_model_profiles');
}

export function providerKeyStatus(target: CredentialTarget) {
  return invoke<boolean>('provider_key_status', { target });
}

export function setProviderKey(target: CredentialTarget, key: string | null) {
  return invoke<void>('set_provider_key', { target, key });
}

export function probeModel(connection: ProviderConnection) {
  return invoke<ModelProbe>('probe_model', { connection });
}

export function decide(sessionId: string, id: number, allow: boolean, forSession = false) {
  return invoke<void>('decide', { sessionId, id, allow, forSession });
}

export function steerTurn(sessionId: string, turnId: string, input: { id: string; text: string; files?: ChatAttachment[]; output?: OutputChoice }, incognito: boolean) {
  return invoke<boolean>('steer_turn', { sessionId, request: {
    turn_id: turnId, id: input.id, prompt: input.text, output: input.output, attachment_ids: input.files?.map(file => file.id) ?? [], incognito,
  } });
}

export function stopSubagent(sessionId: string, turnId: string, agentId: string) {
  return invoke<void>('stop_subagent', { sessionId, turnId, agentId });
}

export function cancelTurn(sessionId: string, incognito = false) {
  return invoke<void>('cancel_turn', { sessionId, incognito });
}

export type Artifact = {
  project: string;
  path: string;
  catalog?: {
    origin: 'project' | 'worktree' | 'chat';
    base_project: string | null;
    modified_at: number | null;
  };
};

export type PreviewViewport = {
  device: 'desktop' | 'mobile';
  width: number;
  height: number;
  layout_width: number;
  content_width: number;
  title: string;
  heading: string;
  http_status: number | null;
  overflow_elements: string[];
  errors: string[];
  blocked_requests: number;
  screenshot: string;
};

export type PreviewReport = { url: string; viewports: PreviewViewport[] };
export type PreviewStatus = {
  url: string;
  phase: 'starting' | 'running' | 'stopped' | 'failed';
  logs: string;
  error: string | null;
  report: PreviewReport | null;
};

export type PreviewProfile = {
  workspace: string;
  launch: { executable: string; args: string[]; port: number; path: string };
};

export function devPreviewProfile(sessionId: string) {
  return invoke<PreviewProfile | null>('dev_preview_profile', { sessionId });
}

export function launchDevPreviewProfile(sessionId: string, profile: PreviewProfile) {
  return invoke<{ url: string; port: number }>('launch_dev_preview_profile', { sessionId, profile });
}

export function devPreviewStatus(sessionId: string) {
  return invoke<PreviewStatus | null>('dev_preview_status', { sessionId });
}

export function checkDevPreview(sessionId: string, path: string) {
  return invoke<PreviewReport>('check_dev_preview', { sessionId, path });
}

export function stopDevPreview(sessionId: string) {
  return invoke<void>('stop_dev_preview', { sessionId });
}

export type PreviewRect = { x: number; y: number; width: number; height: number };

export function capturePreviewFeedback(sessionId: string, crop: PreviewRect) {
  return invoke<string>('capture_preview_feedback', { sessionId, crop });
}

export function attachPreviewFeedback(sessionId: string, project: string, png: string) {
  return invoke<ChatAttachment>('attach_preview_feedback', { sessionId, project, png });
}



export function connectService(service: string, token: string, host: string, request: string) {
  return invoke<LocalPlugin>('connect_service', { service, token, host, request });
}

export function cancelService(request: string) {
  return invoke<void>('cancel_service', { request });
}

export type LocalPlugin = {
  service?: string | null;
  inspectedTools?: McpToolMetadata[];
  installed?: boolean;
  folder: string;
  name: string;
  displayName: string | null;
  description: string | null;
  version: string | null;
  enabled: boolean;
  skills: { id: string; name: string; description: string }[];
  agents: { id: string; name: string; description: string; readFiles: boolean }[];
  servers: { id: string; destination?: string | null; transport: 'stdio' | 'http'; disabled_tools?: string[]; label?: string; enabled: boolean;
    profile?: { kind: NonNullable<SourceRoute['capability']>; operations: SourceRoute['operation'][]; aliases: string[] } }[];
  issues: string[];
};

export type McpToolMetadata = { name: string; description: string; schemaBytes: number };
export function inspectConnectorTools(folder: string, serverId: string) {
  return invoke<McpToolMetadata[]>('inspect_connector_tools', { folder, serverId });
}
export function setConnectorToolEnabled(folder: string, serverId: string, name: string, enabled: boolean) {
  return invoke<void>('set_connector_tool_enabled', { folder, serverId, name, enabled });
}

export function listArtifacts(project?: string) {
  return invoke<{ files: Artifact[]; errors: string[] }>('list_artifacts', { project });
}

export function revealArtifact({ project, path }: Artifact) {
  return invoke<void>('reveal_artifact', { project, path });
}

export async function copyText(text: string, html?: string) {
  try {
    await invoke<void>('copy_text', { text, html });
  } catch {
    if (html && typeof ClipboardItem !== 'undefined' && navigator.clipboard.write) {
      try {
        await navigator.clipboard.write([new ClipboardItem({
          'text/plain': new Blob([text], { type: 'text/plain' }),
          'text/html': new Blob([html], { type: 'text/html' }),
        })]);
        return;
      } catch { /* The browser may only allow copying plain text. */ }
    }
    await navigator.clipboard.writeText(text);
  }
}

export function exportConversation(title: string, markdown: string) {
  return invoke<boolean>('export_conversation', { title, markdown });
}

export function exportVisual(title: string, format: 'svg' | 'html', content: string) {
  return invoke<boolean>('export_visual', { title, format, content });
}

export function saveVisualArtifact(sessionId: string, title: string, content: string) {
  return invoke<Artifact>('save_visual_artifact', { sessionId, title, content });
}

export function copyVisualImage(width: number, height: number, bytes: Uint8ClampedArray) {
  let binary = '';
  for (let offset = 0; offset < bytes.length; offset += 16384) {
    binary += String.fromCharCode(...bytes.subarray(offset, offset + 16384));
  }
  return invoke<void>('copy_visual_image', { width, height, rgba: btoa(binary) });
}

export function loadImageThumbnail(url: string) {
  return invoke<string>('load_image_thumbnail', { url });
}

export function fetchSourceIcon(host: string) {
  return invoke<string | null>('source_icon', { host });
}

export function openMessageLink(url: string) {
  return invoke<void>('open_message_link', { url });
}

export function installPackage(mcp: boolean) {
  return invoke<LocalPlugin | null>('install_package', { mcp });
}

export function importPlugin() {
  return invoke<LocalPlugin | null>('import_plugin');
}

export function saveSkillProposal(draft: SkillProposal) {
  return invoke<void>('save_skill_proposal', { draft });
}

export function listPlugins() {
  return invoke<LocalPlugin[]>('list_plugins');
}

export function setPluginEnabled(folder: string, enabled: boolean) {
  return invoke<void>('set_plugin_enabled', { folder, enabled });
}

export function setConnectorEnabled(folder: string, serverId: string, enabled: boolean) {
  return invoke<void>('set_connector_enabled', { folder, serverId, enabled });
}

export function removePlugin(folder: string) {
  return invoke<void>('remove_plugin', { folder });
}

export type DictationLanguage = 'auto' | 'en' | 'ru';
export type DictationEngine = 'whisper' | 'tiny';
export type DictationOptions = { engine: DictationEngine; language: DictationLanguage; context: string[] };
export type DictationEvent =
  | { type: 'listening' }
  | { type: 'level'; value: number; seconds: number }
  | { type: 'transcribing' }
  | { type: 'transcript'; text: string };

export function voiceModelReady({ engine, language }: DictationOptions) {
  return invoke<boolean>('voice_model_ready', { engine, language });
}

export function downloadVoiceModel(captureId: string, { engine, language }: DictationOptions, onProgress: (progress: number) => void) {
  return invoke<void>('download_voice_model', { captureId, engine, language, progress: new Channel<number>(onProgress) });
}

export function recordDictation(captureId: string, { engine, language, context }: DictationOptions, onEvent: (event: DictationEvent) => void) {
  return invoke<string | null>('record_dictation', { captureId, engine, language, context, events: new Channel<DictationEvent>(onEvent) });
}

export function stopDictation(captureId: string, discard: boolean) {
  return invoke<void>('stop_dictation', { captureId, discard });
}

export function sessionCatalog() {
  return invoke<{ projects: string[]; deleted: string[]; archived?: string[]; questions: Record<string, AgentDecision>; worktrees?: Record<string, string> }>('session_catalog');
}

export function createCodeWorktree(sessionId: string) {
  return invoke<string>('create_code_worktree', { sessionId });
}

export function openProjectSession(sessionId: string, path: string, addIfMissing = false) {
  return invoke<string>('open_project', { sessionId, path, addIfMissing });
}

export function setCodeSessionArchived(sessionId: string, archived: boolean) {
  return invoke<void>('set_code_session_archived', { sessionId, archived });
}

export function deleteSession(sessionId: string) {
  return invoke<void>('delete_session', { sessionId });
}

export function createProjectSession(sessionId: string, name: string, chooseLocation: boolean) {
  return invoke<string | null>('create_project', { sessionId, name, chooseLocation });
}

export type ProjectMemoryEntry = {
  id: string;
  kind: 'decision' | 'result' | 'note';
  topic: string;
  text: string;
  chat_id: string;
  source_message_id?: string;
  edited: boolean;
  revision: number;
};

export type ProjectMemory = {
  enabled: boolean;
  entries: ProjectMemoryEntry[];
  proposals?: (ProjectMemoryEntry & {base:number|null})[];
  entry_limit: number;
  pending: boolean;
  error: string | null;
};

export type ProjectContext = {
  folders?: string[];
  instructions: string;
  memory: string;
  learned_memory: ProjectMemory;
  files: { id: string; name: string; pinned?: boolean; bytes?: number; addedAt?: number }[];
};

export type EditableDocument = {
  revision: number;
  title: string;
  sections: { heading: string; body: string }[];
};

export type ArtifactPreview = { revision?: string } & (
  | { kind: 'text'; content: string; format: string }
  | { kind: 'interactive_app'; content: string }
  | { kind: 'table'; sheets: { name: string; rows: string[][] }[]; truncated: boolean }
  | { kind: 'document'; paragraphs: { text: string; heading: number }[] }
  | { kind: 'editable_document'; document: EditableDocument; read_only: boolean }
  | { kind: 'pdf'; data: string; text: string }
  | { kind: 'media'; media_type: string; data: string }
  | { kind: 'unavailable'; message: string });

export function changeProjectFolder(project: string, remove?: string) {
  return invoke<ProjectContext | null>('change_project_folder', { project, remove });
}
export function getProjectContext(project: string) {
  return invoke<ProjectContext>('get_project_context', { project });
}
export function saveProjectContext(project: string, instructions: string, memory: string) {
  return invoke<ProjectContext>('save_project_context', { project, instructions, memory });
}
export function setProjectMemory(project: string, enabled: boolean) {
  return invoke<ProjectContext>('set_project_memory', { project, enabled });
}
export function editProjectMemory(project: string, entryId: string, revision: number, change: { kind: 'review'; text: string|null } | { kind: 'edit'; text: string } | { kind: 'remove' } | { kind: 'merge'; topic: string; text: string; base_topic: string; base_text: string }) {
  return invoke<ProjectContext>('edit_project_memory', { project, entryId, revision, change });
}

export type ChatMemoryChange = { kind: 'remember'; topic: string; text: string; supports: string[] }
  | { kind: 'correct'; topic: string; text: string } | { kind: 'forget'; topic: string };

export function applyChatMemory(project: string, chatId: string, messageId: string, change: ChatMemoryChange) {
  return invoke<ProjectContext>('apply_chat_memory', { project, chatId, messageId, change });
}
export function learnProjectHistory(project: string, sessionIds: string[], connection: ProviderConnection) {
  return invoke<ProjectContext>('learn_project_history', { project, sessionIds, connection });
}
export function addProjectReferences(project: string) {
  return invoke<ProjectContext | null>('add_project_references', { project });
}
export async function importProjectReferences(project: string, files: File[]) {
  if (!files.length || files.length > 12) throw new Error('Choose one to twelve reference files.');
  return invoke<ProjectContext>('import_project_references', { project, files: await encodeLocalFiles(files) });
}
export function pinProjectReference(project: string, id: string, pinned: boolean) {
  return invoke<ProjectContext>('pin_project_reference', { project, id, pinned });
}
export function removeProjectReference(project: string, id: string) {
  return invoke<ProjectContext>('remove_project_reference', { project, id });
}
export function revealProject(project: string) {
  return invoke<void>('reveal_project', { project });
}
export function previewArtifact(file: Artifact) {
  return invoke<ArtifactPreview>('preview_artifact', file);
}
export function saveDocument(file: Artifact, document: EditableDocument) {
  return invoke<EditableDocument>('save_document', { ...file, document });
}
export function exportArtifact(file: Artifact) {
  return invoke<boolean>('export_artifact', file);
}
export function openArtifactInEditor(file: Artifact, editor: string, expectedRevision: string) {
  return invoke<string>('open_artifact_in_editor', { project: file.project, path: file.path, editor, expectedRevision });
}
export function openArtifact(file: Artifact) {
  return invoke<void>('open_artifact', file);
}

export type BackgroundUpdate = {
  session: string; id: string; prompt: string; events: AgentEvent[];
  done: boolean; paused?: boolean; answer: string | null; error: string | null; question: AgentDecision | null;
};
export const backgroundUpdates = () => invoke<BackgroundUpdate[]>('background_updates');
export const acknowledgeBackground = (sessionId: string, turnId: string) =>
  invoke<void>('ack_background', { sessionId, turnId });

export function planProjectThreads(connection: ProviderConnection, prompt: string) {
  return invoke<string[]>('plan_project_threads', { connection, prompt });
}

export function importProjectSource(project: string, url: string, name: string) {
  return invoke<ProjectContext>('import_project_source', { project, url, name });
}

export function importProjectArtifact(project: string, artifact: Artifact) {
  return invoke<ProjectContext>('import_project_artifact', { project, source: artifact.project, path: artifact.path });
}

export type PilotAnswer = { revision: string; criterion: string; status: string; next: string };
export type OptimizationReport = {
  schema_version: number;
  model: string;
  run_id?: string | null;
  completed_at?: number; requests?: number; cost_usd?: number | null;
  halo: { chat_events?: number; synthetic_traces: number; confirmed_issues?: number | null; cost_usd?: string | null; analysis?: string | null };
  gepa: {
    seed_policy: string;
    candidate_policy: string;
    cases: { id: string; expected: PilotAnswer; baseline: PilotAnswer | null; candidate: PilotAnswer | null }[];
  };
};

export function loadOptimizationPilot() {
  return invoke<OptimizationReport>('optimization_pilot_report');
}

export type PilotStatus = { available: boolean; active?: string; previous?: string; history: OptimizationReport[] };
export function optimizationStatus(sessionId: string) {
  return invoke<PilotStatus>('optimization_status', {sessionId});
}
export function revertOptimization(sessionId: string, expected: string, reset: boolean) {
  return invoke<void>('revert_optimization', {sessionId, expected, reset});
}
export function runOptimizationPilot(events: string[]) {
  return invoke<OptimizationReport>('run_optimization_pilot', { confirmed: true, events });
}

export function applyOptimizationPilot(sessionId: string, runId: string) {
  return invoke<void>('apply_optimization_pilot', { sessionId, runId });
}

export function installArtifactApp(file: Artifact) {
  return invoke<{ path: string; launch_error: string | null }>('install_artifact_app', {
    project: file.project,
    path: file.path,
  });
}

export function readPluginSkill(folder: string, id: string) {
  return invoke<{ instructions: string; description: string; source: string; revision: string | null }>('read_plugin_skill', { folder, id });
}

export function designSnapshot(html: string) {
  return invoke<string>('design_snapshot', { html });
}

export type ProductCounts = {
  remote: boolean;
  counts: { enabled: boolean; modes: Record<string, number>; outcomes: Record<string, number> };
};

export function productCounts(enabled?: boolean) {
  return invoke<ProductCounts>('product_counts', { enabled: enabled ?? null });
}

export type GitHubSource = { repo: string; sha: string; path: string };
export type GitHubResult = { repo: string; description: string | null; stars: number };
export type GitHubReview = {
  kind: 'server' | 'config' | 'skill' | 'plugin'; title: string; target: string | null; files: number; hash: string;
};
export const githubSearch = (query: string) => invoke<GitHubResult[]>('github_search', { query });
export const githubCatalog = (repo: string, revision: string) =>
  invoke<{ sha: string; paths: string[] }>('github_catalog', { repo, revision });
export const githubReview = (source: GitHubSource) => invoke<GitHubReview>('github_review', { source });
export const githubInstall = (source: GitHubSource, hash: string) => invoke<LocalPlugin>('github_install', { source, hash });
