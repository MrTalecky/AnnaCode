import type { LiveChat } from './sessions';
import { displayExtension, reusedCheckResult, toolLabel, toolStatus, type ToolActivity, type TraceEntry, type TraceStep } from './activity-trace';

type PhaseKind = 'reasoning' | 'actions' | 'context' | 'response';
type Phase = { id: string; kind: PhaseKind; at: number; end?: number; steps: TraceStep[] };

export function activityPhases(trace: TraceEntry): Phase[] {
  const phases: Phase[] = [];
  let pending: TraceStep[] = [];
  let current: Phase | undefined;
  for (const step of trace.steps) {
    if (step.kind === 'model' || step.kind === 'text') {
      if (current && (step.kind === 'text' || current.kind !== 'actions')) {
        current.end = step.at;
        current = undefined;
      }
      pending.push(step);
      continue;
    }

    const kind = step.kind === 'reasoning' ? 'reasoning' : step.kind === 'context' ? 'context' : 'actions';
    if (current?.kind !== kind || kind === 'context') {
      if (current) current.end = step.at;
      current = { id: step.id, kind, at: step.at, steps: [] };
      phases.push(current);
    }
    current.steps.push(...pending, step);
    pending = [];
  }

  if (pending.length && phases.length) phases[phases.length - 1].steps.push(...pending);
  if (!phases.length && trace.outcome !== 'running') {
    phases.push({ id: trace.id, kind: 'response', at: 0, steps: pending });
  }
  return phases;
}

export function thinkingLabel(_duration: number) {
  return 'Thinking…';
}

type Action = { extension?: ReturnType<typeof displayExtension>; icon: 'docs' | 'read' | 'edit' | 'terminal' | 'browser' | 'search' | 'integration' | 'tool'; live: string; done: string };
const documentation = { icon: 'docs', live: 'Finding project documentation…', done: 'Looked for project documentation' } satisfies Action;
const read = { icon: 'read', live: 'Reading files…', done: 'Read files' } satisfies Action;
const edit = { icon: 'edit', live: 'Editing files…', done: 'Edited files' } satisfies Action;
const terminal = { icon: 'terminal', live: 'Running checks…', done: 'Ran checks' } satisfies Action;
const browser = { icon: 'browser', live: 'Using the browser…', done: 'Used the browser' } satisfies Action;
const search = { icon: 'search', live: 'Searching the web…', done: 'Searched the web' } satisfies Action;
const integration = { icon: 'integration', live: 'Using an integration…', done: 'Used an integration' } satisfies Action;
const browserScenario = { icon: 'browser', live: 'Checking in the browser…', done: 'Checked in the browser' } satisfies Action;
const other = { icon: 'tool', live: 'Using tools…', done: 'Used tools' } satisfies Action;

const toolActions = new Map<string, Action>([
  ['propose_skills', { ...other, live: 'Drafting a skill…', done: 'Proposed a skill' }],
  ['show_quiz', { ...other, live: 'Preparing practice questions…', done: 'Created practice questions' }],
  ['show_translation', { ...other, live: 'Translating…', done: 'Translated a passage' }],
  ['show_chart', { ...other, live: 'Drawing a chart…', done: 'Drew a chart' }],
  ['show_diagram', { ...other, live: 'Drawing a diagram…', done: 'Drew a diagram' }],
  ['read_file', read], ['read_artifact', read], ['read_skill', read], ['read_docx', read],
  ['replace_text', edit], ['write_artifact', edit], ['write_document_section', edit], ['write_docx', edit], ['edit_docx', edit],
  ['run_check', terminal], ['run_preview_scenario', browserScenario], ['inspect_preview', browser],
  ['web_search', search], ['web_read', { ...search, live: 'Reading a web page…', done: 'Read web pages' }],
  ['search_images', { ...search, live: 'Searching for images…', done: 'Searched for images' }],
  ['mcp_call', integration], ['mcp_tools', { ...integration, live: 'Finding integration tools…', done: 'Checked integration tools' }],
]);

function toolAction(step: ToolActivity): Action {
  const extension = displayExtension(step);
  if (extension && step.browserAt === undefined) {
    const { name } = extension;
    if (extension.kind === 'skill') return { ...read, extension, live: `Loading skill ${name}…`, done: `Loaded skill ${name}` };
    if (step.name === 'mcp_tools') return { ...integration, extension, live: `Checking tools in ${name}…`, done: `Checked tools in ${name}` };
    return { ...integration, extension, live: `Using ${name}…`, done: `Used ${name}` };
  }
  if (step.name === 'run_check' && reusedCheckResult(step.result)) {
    return { ...terminal, done: 'Reused check result' };
  }
  if (step.name === 'read_file' && /(?:readme|agents\.md|claude\.md|docs\/)/i.test(step.input)) {
    return { ...documentation, live: 'Reading project documentation…', done: 'Read project documentation' };
  }
  return step.browserAt !== undefined ? browser : toolActions.get(step.name) ?? other;
}

// A loaded skill stays in context while the next model round runs. MCP calls end with the tool.
export function currentSkill(steps: TraceStep[], selected?: string) {
  for (let i = steps.length - 1; i >= 0; i--) {
    const step = steps[i];
    if (step.kind === 'tool' && step.name === 'read_skill' && step.status === 'succeeded') {
      return displayExtension(step)?.name ?? selected;
    }
  }
  return selected;
}

export function actionInProgress(steps: TraceStep[]): (Action & { detail?: string }) | undefined {
  for (let index = steps.length - 1; index >= 0; index--) {
    const step = steps[index];
    if (step.kind === 'workspace-inspection' && step.paths === null) return documentation;
    if (step.kind === 'tool' && step.finishedAt === undefined && step.result === undefined && step.status === undefined) {
      return { ...toolAction(step), detail: toolLabel(step.name) };
    }
    if (step.kind === 'browser-scenario' && !(step.retries?.at(-1) ?? step).finished) return browserScenario;
    if (step.kind === 'subagent' && step.outcome === 'running') {
      const child = actionInProgress(step.steps);
      if (child?.extension) return child;
      return { ...other, live: step.verification ? 'Verifying result…' : `${step.title} working…` };
    }
  }
}

export function actionSummary(steps: TraceStep[]) {
  const actions = new Map<string, Action>();
  const incoming = actionInProgress(steps);
  for (const step of steps) {
    let action: Action | undefined;
    if (step.kind === 'tool') {
      // Older traces may lack a typed status. A recorded result still identifies a finished call.
      if (step.status === 'succeeded' || step.status === undefined && step.result !== undefined
        && toolStatus(step.result, 'Interrupted') === 'Finished') {
        action = toolAction(step);
      }
    } else if (step.kind === 'workspace-inspection' && step.paths !== null) {
      action = documentation;
    } else if (step.kind === 'browser-scenario' && (step.retries?.at(-1) ?? step).finished) {
      action = browserScenario;
    } else if (step.kind === 'subagent' && step.outcome === 'complete') {
      action = { ...other, done: step.verification ? 'Reviewed result' : 'Used subagents' };
    }
    if (action) actions.set(action.done, action);
  }

  if (actions.size > 1) actions.delete(other.done);
  const completed = [...actions.values()];
  const lead = completed[0] ?? incoming ?? other;
  const label = completed.length
    ? completed.map(({ done }, index) => index ? done[0].toLowerCase() + done.slice(1) : done).join(', ')
    : 'Tool activity';
  return { icon: lead.icon, label };
}

function baseTurnPhase(live: Pick<LiveChat, 'status' | 'permission'>, trace?: TraceEntry, continuing?: string) {
  const action = trace?.outcome === 'running' ? actionInProgress(trace.steps) : undefined;
  const writing = live.status === 'Responding' || trace?.steps.at(-1)?.kind === 'text';
  if (live.status === 'Stopping') return { label: 'Stopping…' };
  if (live.permission) return { label: 'Awaiting approval…', approval: true };
  if (action) return { label: action.live, action };
  if (live.status === 'Receiving tokens' || live.status === 'Retrying request') {
    return { label: live.status + '…' };
  }
  if (live.status === 'Waiting for model' || live.status === 'Compacting context' || live.status === 'Working in background' || live.status === 'Checking for independent tasks') {
    return { label: live.status + '…' };
  }
  const update = trace?.progress ?? continuing;
  if (update) return { label: update };
  if (writing) return { label: 'Writing response…', writing: true };
  return { label: thinkingLabel(0), thinking: true };
}

export function liveTurnPhase(live: Pick<LiveChat, 'status' | 'permission'>, trace?: TraceEntry, continuing?: string) {
  const phase = baseTurnPhase(live, trace, continuing);
  const skill = trace?.outcome === 'running' && live.status !== 'Stopping' && !phase.approval
    && phase.action?.extension?.kind !== 'skill' ? currentSkill(trace.steps, trace.selectedSkill) : undefined;
  return { ...phase, skill };
}
