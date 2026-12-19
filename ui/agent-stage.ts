import { actionSummary, type liveTurnPhase } from './activity-phases';
import type { TraceEntry, TraceStep, ToolActivity } from './activity-trace';
import { chatStatus } from './chat-language';
import type { Entry, LiveChat } from './sessions';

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

export function designTitle(refining: boolean, ru: boolean) {
  return refining ? (ru ? 'Доработка дизайна' : 'Polishing layout') : (ru ? 'Сборка макета' : 'Building layout');
}

export function designLine({ kind, label }: NonNullable<LiveChat['designActivity']>, ru: boolean) {
  const phrases = {
    layout: ['Выстраиваю сетку макета', 'Structuring the page'],
    section: ['Собираю раздел', 'Composing section'], field: ['Оформляю поле', 'Styling field'],
    button: ['Оформляю кнопку', 'Styling button'], link: ['Оформляю ссылку', 'Styling link'],
    navigation: ['Настраиваю навигацию', 'Arranging navigation'], header: ['Собираю шапку', 'Composing the header'],
    footer: ['Собираю подвал', 'Composing the footer'], form: ['Оформляю форму', 'Styling the form'],
    table: ['Верстаю таблицу', 'Structuring the table'],
  };
  return phrases[kind][ru ? 0 : 1] + (label ? (ru ? ' «' + label + '»' : ' “' + label + '”') : '');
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
    const name = designTitle(refining, ru);
    const lastEdit = steps.findLastIndex(step => step.kind === 'tool' && edits.has(step.name) || step.kind === 'preview-draft');
    const finishing = steps.slice(lastEdit + 1).some(step => step.kind === 'artifact-check' && step.status === 'passed'
      || step.kind === 'text' && changes.at(-1)?.status === 'succeeded');
    return name + (changes.length > 1 ? ' ×' + changes.length : '') + (finishing ? (ru ? ' · Завершение' : ' · Final touches') : '');
  }
  const repeated = calls.length > 1 && calls.length === actions.length && calls.every(step => step.name === calls[0].name && step.status === 'succeeded');
  const summary = actionSummary(actions).label;
  return chatStatus(summary, ru) + (repeated && !summary.includes(', ') ? ' ×' + calls.length : '');
}

export function currentDesignAction(trace: TraceEntry, ru: boolean) {
  const tool = trace.steps.findLast(step => step.kind === 'tool' && !step.status && step.result === undefined && step.finishedAt === undefined);
  if (tool?.kind !== 'tool') return;
  if (tool.name === 'inspect_preview' || tool.name === 'run_preview_scenario')
    return ru ? 'Проверяю дизайн…' : 'Reviewing the layout…';
  if (!edits.has(tool.name)) return;
  const file = target(tool);
  const name = file?.path?.split('/').pop();
  const verb = file?.refining ? (ru ? 'Дорабатываю' : 'Polishing') : (ru ? 'Собираю' : 'Building');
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
    if (design && !trace.steps.some(operational)) {
      if (elapsed < 5000) return ru ? 'Изучаю задачу…' : 'Reading the brief…';
      if (elapsed < 11000) return ru ? 'Продумываю макет…' : 'Planning the layout…';
      return ru ? 'Уточняю детали…' : 'Considering the details…';
    }
    if (elapsed >= 11000) return waitingLabel(elapsed, ru);
  }
  const action = design && trace && phase.action ? currentDesignAction(trace, ru) : undefined;
  return action ?? chatStatus(phase.label, ru);
}

// Prefer the real target over a generic action for single-operation Code stages.
// Never display arbitrary argv, results, paths outside the project or model reasoning.
export function codeDetails(steps: TraceStep[], ru: boolean, running: boolean) {
  const actions = steps.filter(operational);
  const check = running && actions.findLast(s => s.kind === 'tool' && s.name === 'run_check'
    && s.status === undefined && s.result === undefined && s.finishedAt === undefined);
  const command = check && check.kind === 'tool' ? check : undefined;
  const one = actions.length === 1 ? actions[0] : undefined;
  if (one?.kind === 'subagent' && !one.verification && one.outcome === 'complete') {
    return { title: ru ? 'Получен ответ от агента' : 'Received a reply from', agent: one.title };
  }
  if (one?.kind === 'tool' && one.status === 'succeeded' && one.fileAction) {
    const file = one.fileAction.path.split('/').pop();
    const verb = { Read: ru?'Прочитан файл':'Read', Edit: ru?'Изменён файл':'Edited', Write: ru?'Записан файл':'Wrote' }[one.fileAction.verb];
    if (file) return { title: verb + ' ' + file };
  }
  if (command) {
    let name = '';
    try {
      const exe = JSON.parse(command.input)?.executable;
      if (typeof exe === 'string' && /^[a-z0-9._+-]{1,48}$/i.test(exe)) name = exe;
    } catch { /* Older traces can omit the input. */ }
    const title = name ? (ru ? 'Выполняется ' : 'Running ') + name : (ru ? 'Идёт проверка' : 'Running checks');
    return { title, output: command.commandOutput };
  }
  return {};
}
