import { actionSummary, type liveTurnPhase } from './activity-phases';
import type { TraceEntry, TraceStep, ToolActivity } from './activity-trace';
import { chatStatus } from './chat-language';
import type { Entry } from './sessions';

const messages = new Set(['task_start', 'user_message', 'record_task_progress', 'load_tools']);
const edits = new Set(['write_artifact', 'replace_text', 'build_web_artifact']);
export function operational(step: TraceStep) {
  return step.kind === 'tool' ? !messages.has(step.name)
    : ['subagent', 'workspace-inspection', 'browser-scenario', 'preview-draft', 'artifact-check'].includes(step.kind);
}

type Stage = { steps: TraceStep[]; after: Entry[] };

// A narration boundary is recorded in the trace, while its text lives in the transcript.
// Never split a call from its result, or count communication as another operation.
export function groupStages(trace: TraceEntry, entries: Entry[]) {
  const updates = entries.filter(entry => entry.kind === 'agent-message' || entry.kind === 'task-start');
  const stages: Stage[] = [];
  let steps: TraceStep[] = [];
  let cursor = 0;
  let active = false;
  for (const step of trace.steps) {
    steps.push(step);
    active ||= operational(step);
    const update = updates[cursor];
    if (!update || !(step.kind === 'user-message' && update.kind === 'agent-message'
      || step.kind === 'task-start' && update.kind === 'task-start')) continue;
    cursor++;
    if (active) {
      stages.push({ steps, after: [update] });
      active = false;
      steps = [];
    } else if (stages.length) stages.at(-1)!.after.push(update);
    else stages.push({ steps: [], after: [update] });
  }
  // Trailing model/text events belong to the last action, not an empty extra bar.
  const previous = stages.at(-1);
  if (!active && previous?.steps.length) previous.steps = previous.steps.concat(steps);
  else if (steps.length) stages.push({ steps, after: [] });
  if (cursor < updates.length) {
    const tail = stages.at(-1);
    if (tail) tail.after = tail.after.concat(updates.slice(cursor));
    else stages.push({ steps: [], after: updates.slice(cursor) });
  }
  return stages;
}

// Extract just the file identity before traceText truncates large TSX payloads.
export function webDesignTarget(input: string) {
  try {
    const { name, revision } = JSON.parse(input);
    if (typeof name === 'string' && /^[a-zA-Z0-9_-]{1,128}$/.test(name))
      return { path: name + '.webapp.html', refining: !!revision };
  } catch { /* Older traces may end mid-source. */ }
}

function target(tool: ToolActivity) {
  if (tool.name === 'build_web_artifact') return tool.designTarget ?? webDesignTarget(tool.input);
  return { path: tool.fileAction?.path, refining: tool.name === 'replace_text' };
}

export function stageLabel(steps: TraceStep[], design: boolean, ru: boolean) {
  const actions = steps.filter(operational);
  const calls = actions.filter(step => step.kind === 'tool');
  const changes = calls.filter(step => edits.has(step.name));
  const check = actions.at(-1);
  if (design && check?.kind === 'artifact-check' && check.status !== 'passed')
    return ru ? 'Дизайн не проверен' : 'Design not verified';
  const last = calls.at(-1);
  if (last && last.status && last.status !== 'succeeded') {
    if (last.status === 'outcome_unknown') return ru ? 'Результат неизвестен' : 'Outcome unknown';
    if (last.status === 'permission_denied') return ru ? 'Доступ отклонён' : 'Permission denied';
    if (last.status === 'canceled') return ru ? 'Действие отменено' : 'Action canceled';
    return ru ? 'Ошибка инструмента' : 'Tool failed';
  }
  if (design && (changes.length || actions.some(step => step.kind === 'preview-draft'))) {
    const refining = changes.some(step => target(step)?.refining);
    const name = refining ? (ru ? 'Доработка дизайна' : 'Refining design') : (ru ? 'Создание дизайна' : 'Designing');
    const lastEdit = steps.findLastIndex(step => step.kind === 'tool' && edits.has(step.name) || step.kind === 'preview-draft');
    const finishing = steps.slice(lastEdit + 1).some(step => step.kind === 'artifact-check' && step.status === 'passed'
      || step.kind === 'text' && changes.at(-1)?.status === 'succeeded');
    return name + (changes.length > 1 ? ' ×' + changes.length : '') + (finishing ? (ru ? ', Завершение' : ', Finishing up') : '');
  }
  const repeated = calls.length > 1 && calls.length === actions.length && calls.every(step => step.name === calls[0].name && step.status === 'succeeded');
  const summary = actionSummary(actions).label;
  return chatStatus(summary, ru) + (repeated && !summary.includes(', ') ? ' ×' + calls.length : '');
}

export function currentDesignAction(trace: TraceEntry, ru: boolean) {
  const tool = trace.steps.findLast(step => step.kind === 'tool' && !step.status && step.result === undefined && step.finishedAt === undefined);
  if (tool?.kind !== 'tool') return;
  if (tool.name === 'inspect_preview' || tool.name === 'run_preview_scenario')
    return ru ? 'Проверяю дизайн…' : 'Checking the design for issues…';
  if (!edits.has(tool.name)) return;
  const file = target(tool);
  const name = file?.path?.split('/').pop();
  const verb = file?.refining ? (ru ? 'Дорабатываю' : 'Refining') : (ru ? 'Создаю' : 'Designing');
  return name ? verb + ' ' + name : verb + (ru ? ' дизайн…' : '…');
}

export function waitingLabel(ms: number, ru: boolean) {
  if (ms < 5000) return ru ? 'Начинаю…' : 'Sautéing…';
  if (ms < 11000) return ru ? 'Думаю…' : 'Thinking…';
  return ru ? 'Ещё думаю…' : 'Still thinking…';
}

// Only a model wait has an age. An approval, retry, progress note or active tool
// must always win, even if the request has been running for several minutes.
export function stageStatus(phase: ReturnType<typeof liveTurnPhase>, trace: TraceEntry | undefined,
  design: boolean, ru: boolean, now: number) {
  if (trace && phase.thinking) {
    const start = trace.steps.findLast(step => step.kind === 'model' || step.kind === 'reasoning');
    const elapsed = now - trace.startedAt - (start?.at ?? 0);
    if (design && !trace.steps.some(operational)) return waitingLabel(elapsed, ru);
    if (elapsed >= 11000) return waitingLabel(elapsed, ru);
  }
  const action = design && trace && phase.action ? currentDesignAction(trace, ru) : undefined;
  return action ?? chatStatus(phase.label, ru);
}
