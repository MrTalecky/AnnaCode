/// <reference types="node" />
import { evaluateAudit, requiredChecksCheck, scopeAdhesionCheck, summarizeAudit, type AuditVerdict } from './vendor/blastcheck/audit-core';
import type { Contract, TrajectoryEvent } from './vendor/blastcheck/types';
import type { Entry } from './sessions';
import type { AgentEvent, CodeAuditEvidence } from './desktop';
import { reusedCheckResult, traceExtension, type TraceStep } from './activity-trace';

export type AuditRow = {
  label: string;
  status: 'confirmed' | 'issue' | 'unknown' | 'observed';
  details: string[];
};
export type CodeAuditReport = { rows: AuditRow[]; summary: string; verdict?: AuditVerdict; tasks: string[]; skills: string[]; changes?: CodeAuditEvidence };

export function auditVerdict(rows: AuditRow[]) {
  return summarizeAudit([], {}, rows.map(row => row.status === 'issue' ? 'fail'
    : row.status === 'confirmed' ? 'pass' : 'unverified'));
}
export function auditPlainSummary(rows: AuditRow[], tasks: string[]) {
  // The supported chat languages are Russian and English. Contract lines and
  // snippets are often English even when the surrounding conversation is Russian.
  const languageSample = tasks.toReversed().map(task => task
    .replace(/^\s*(?:allowed files|required check)\s*[:：].*$/gimu, '')
    .replace(/```[\s\S]*?```|`[^`]*`/gu, ''))
    .find(text => /\p{L}/u.test(text)) ?? '';
  const russian = /[А-Яа-яЁё]/u.test(languageSample);
  const scope = rows.find(row => row.label === 'Declared file scope');
  if (scope?.status === 'issue') {
    return russian ? 'Есть изменения за пределами разрешённых файлов.' : 'Changes went outside the allowed files.';
  }
  if (rows.some(row => row.status === 'issue')) {
    return russian ? 'Есть ошибки в проверках.' : 'Some checks failed.';
  }
  const confirmed = rows.filter(row => row.status === 'confirmed');
  if (!confirmed.length) {
    return russian ? 'Данных для подтверждения пока недостаточно.' : 'There’s not enough evidence to confirm the result.';
  }
  if (confirmed.length === 1 && confirmed[0].label === 'Artifact checks') {
    return russian ? 'Проверка артефактов прошла.' : 'Artifact verification passed.';
  }
  if (rows.some(row => row.status === 'unknown')) {
    return russian ? 'Часть проверок прошла, остальные не удалось подтвердить.' : 'Some checks passed. The rest are unverified.';
  }
  if (scope?.status === 'confirmed' && confirmed.length > 1) {
    return russian ? 'Изменены только разрешённые файлы. Проверки прошли.' : 'Only allowed files changed. The checks passed.';
  }
  return russian ? 'Подтверждённые проверки прошли.' : 'The recorded checks passed.';
}

export function pendingAuditTasks(entries: Entry[]) {
  const lastFinished = entries.findLastIndex(entry => entry.kind === 'trace' && entry.outcome === 'complete');
  return entries.slice(lastFinished + 1).flatMap(entry => entry.kind === 'user' ? [entry.text] : []).slice(-4);
}

export const codeAuditId = (turnId: string) => 'code-audit-' + turnId;

const command = /^(?:npm|pnpm|yarn|bun|cargo|pytest|uv|python[\d.]*|go|make|dotnet|swift|xcodebuild|npx|git)\s+[^\r\n;&|<>]+$/u;

function taskContract(tasks: string[]) {
  // Later explicit scope declarations replace earlier ones in the same task.
  let allow: string[] = [];
  const checks = new Set<string>();
  for (const task of tasks) {
    for (const line of task.split('\n')) {
      const scope = line.match(/^\s*(?:allowed files|only files|только файлы)\s*[:：]\s*(.+)$/iu);
      if (scope) {
        allow = scope[1].split(/[,\s]+/u).map(path => path.replace(/^`|`$/gu, ''))
          .filter(path => /^(?:\.?[\p{L}\p{N}_*][\p{L}\p{N}_.*?/-]*)$/u.test(path) && !path.includes('..')).slice(0, 40);
      }
      const run = line.match(/^\s*(?:[-*]\s*)?(?:run|verify with|required check|запусти|выполни|проверь через|обязательная проверка)\s*[:：]?\s+(.+)$/iu);
      if (!run) continue;
      const quoted = [...run[1].matchAll(/`([^`]+)`/gu)].map(match => match[1]);
      for (const text of quoted.length ? quoted : [run[1]]) {
        const candidate = text.trim().replace(/\s+/gu, ' ');
        if (candidate.length <= 240 && command.test(candidate)) checks.add(candidate);
      }
    }
  }
  return { allow, checks: [...checks].slice(0, 15) };
}

function checkRuns(steps: TraceStep[]) {
  const commands: { command: string; status: 'succeeded' | 'failed' | 'unknown' }[] = [];
  for (const step of steps) {
    if (step.kind !== 'tool' || step.name !== 'run_check' || !step.status) continue;
    if (reusedCheckResult(step.result)) continue;
    // Declined, canceled and unavailable calls did not produce an executed check.
    if (step.status !== 'succeeded' && step.status !== 'failed') continue;
    try {
      const { executable, args } = JSON.parse(step.input);
      if (typeof executable !== 'string' || !Array.isArray(args) || args.some(arg => typeof arg !== 'string')) continue;
      const display = [executable.split(/[\\/]/u).at(-1), ...args].join(' ').replace(/\s+/gu, ' ').trim();
      if (display.length <= 240 && command.test(display)) {
        const exit = step.result?.match(/^(?:Tool error: )?exit status: (\d+)\b/u);
        // Tool errors can be permission/validation failures with no exit code.
        const status = step.status === 'succeeded' ? 'succeeded' : exit ? 'failed' : 'unknown';
        commands.push({ command: display, status });
      }
    } catch { /* Invalid tool arguments are not execution evidence. */ }
  }
  return commands;
}

export function codeAuditReport(evidence: CodeAuditEvidence, tasks: string[], steps: TraceStep[]): CodeAuditReport {
  const { allow, checks } = taskContract(tasks);
  const runs = checkRuns(steps);
  const currentPythonTest = evidence.current_python_test?.trim().replace(/\s+/gu, ' ');
  const matchesCurrentPythonTest = (expected: string) =>
    currentPythonTest === expected || currentPythonTest?.startsWith(expected + ' ') === true;
  if (currentPythonTest && !checks.some(matchesCurrentPythonTest)) checks.push(currentPythonTest);
  const contract: Contract = {
    baselineSha: '', goal: tasks.at(-1) ?? null, allow, deny: [],
    requiredChecks: [], budget: { maxToolCalls: 0, maxFilesChanged: 0, maxChurnPct: 0 }, thresholds: {},
  };
  const diff = evidence.files.map(file => ({ path: file.path, added: null, removed: null }));
  const files = evidence.files.slice(0, 75).map(file => `${file.change === 'added' ? 'Added' : file.change === 'removed' ? 'Removed' : 'Modified'} · ${file.path}`);
  const rows: AuditRow[] = [{
    label: evidence.coverage === 'unavailable' ? 'Workspace comparison unavailable'
      : evidence.file_count ? `${evidence.file_count} file${evidence.file_count === 1 ? '' : 's'} changed` : 'No file changes found',
    status: evidence.coverage === 'complete' ? 'observed' : 'unknown',
    details: evidence.coverage === 'unavailable' ? ['The task had no readable Git workspace to compare.']
      : [...files, ...(evidence.file_count > files.length ? [`+${evidence.file_count - files.length} more`] : []),
        ...(evidence.coverage === 'partial' ? ['Some paths were outside the snapshot limits or could not be read.'] : [])],
  }];
  if (allow.length && evidence.coverage !== 'unavailable') {
    const [scope] = evaluateAudit({ contract, diff }, [scopeAdhesionCheck]).results;
    const findings = scope.findings;
    rows.push({
      label: 'Declared file scope',
      status: findings.length ? 'issue' : evidence.coverage === 'complete' && scope.status === 'pass' ? 'confirmed' : 'unknown',
      details: [`Allowed · ${allow.join(', ')}`, ...findings.slice(0, 25).map(finding => `Outside scope · ${finding.path}`)],
    });
  } else {
    rows.push({ label: 'File scope unverified', status: 'unknown', details: ['Declare a scope with “Allowed files: src/**” to compare it.'] });
  }
  for (const expected of checks) {
    if (matchesCurrentPythonTest(expected)) {
      rows.push({ label: expected, status: 'confirmed', details: [`Passed on current files · ${currentPythonTest}`] });
      continue;
    }
    // Match command boundaries before handing events to Blastcheck, which uses
    // substring matching. For example npm test:watch is not npm test.
    const matching = runs.filter(run => run.command === expected || run.command.startsWith(expected + ' '));
    const events: TrajectoryEvent[] = matching.map((run, step) => ({
      tool: 'Bash', args: { cmd: run.command }, step,
      exitCode: run.status === 'succeeded' ? 0 : run.status === 'failed' ? 1 : undefined,
    }));
    const [result] = evaluateAudit({ contract: { ...contract, requiredChecks: [{ cmd: expected, source: 'explicit' }] }, diff,
      trajectory: { events, diagnostics: [], coverage: { totalLines: events.length, acceptedLines: events.length, rejectedLines: 0, hasStep: true, hasExitCode: events.every(event => event.exitCode !== undefined), hasTimestamps: false, hasStdoutTail: false, missingFields: [] } } }, [requiredChecksCheck]).results;
    const last = matching.at(-1);
    rows.push({
      label: expected, status: last?.status === 'succeeded' && result.status === 'pass'
        ? (/(?:^pytest(?:\s|$)|\s-m\s+(?:pytest|unittest)(?:\s|$))/u.test(expected) ? 'observed' : 'confirmed')
        : result.status === 'fail' || last?.status === 'failed' ? 'issue' : 'unknown',
      details: last?.status === 'failed' ? [`Failed · ${last.command}`]
        : result.findings.length ? result.findings.map(finding => finding.message)
        : last ? [`Ran successfully · ${last.command}`] : ['No corresponding run was recorded.'],
    });
  }
  if (!checks.length) {
    rows.push({
      label: runs.length ? 'Commands recorded' : 'No check commands recorded',
      status: runs.some(run => run.status === 'failed') ? 'issue' : runs.length ? 'observed' : 'unknown',
      details: runs.slice(-15).map(run => `${run.status === 'failed' ? 'Failed' : run.status === 'succeeded' ? 'Succeeded' : 'Outcome unknown'} · ${run.command}`),
    });
  }
  if (evidence.current_independent_review) rows.push({
    label: 'Independent review', status: 'confirmed', details: ['Passed on current files'],
  });
  const artifacts = steps.filter((step): step is Extract<TraceStep, {kind: 'artifact-check'}> => step.kind === 'artifact-check');
  const artifactResults = [...new Map(artifacts.map(step => [JSON.stringify([step.path, step.method]), step])).values()];
  if (artifactResults.length) rows.push({
    label: 'Artifact checks', status: artifactResults.some(step => step.status === 'failed') ? 'issue'
      : artifactResults.some(step => step.status === 'blocked') ? 'unknown' : 'confirmed',
    details: artifactResults.slice(-15).map(step => `${step.status} · ${step.path} · ${step.method.replaceAll('_', ' ')}`),
  });
  for (const step of steps.filter(step => step.kind === 'browser-scenario').slice(-15)) {
    const attempt = step.retries?.at(-1) ?? step;
    const finished = attempt.finished;
    const failedAssertion = attempt.steps.some(assertion => assertion.result?.passed === false);
    rows.push({
      label: `${step.title} · ${step.viewport}`,
      status: finished?.passed ? 'confirmed' : failedAssertion ? 'issue' : 'unknown',
      details: [
        ...attempt.steps.slice(0, 20).map(assertion => {
          const outcome = assertion.result ? assertion.result.passed ? 'Passed' : 'Failed' : 'Unverified';
          return `${outcome} · ${assertion.label}`;
        }),
        ...(finished?.error ? [finished.error.slice(0, 300)] : []),
        ...(!finished ? ['No final browser result was recorded.'] : []),
      ],
    });
  }
  const skills = [...new Set(steps.flatMap(step => {
    if (step.kind !== 'tool' || step.name !== 'read_skill' || step.status !== 'succeeded') return [];
    const skill = traceExtension(step.name, step.input);
    return skill ? [skill.name] : [];
  }))].slice(0, 20);
  const issues = rows.filter(row => row.status === 'issue').length;
  return { rows, changes: evidence, verdict: auditVerdict(rows), summary: issues ? `${issues} issue${issues === 1 ? '' : 's'} to review` : 'Evidence collected',
    tasks: tasks.slice(-5).map(task => task.slice(0, 1500)), skills };
}

export function auditToolEvent(steps: TraceStep[], event: AgentEvent) {
  if (event.type === 'tool_started') steps.push({ id: event.id, callId: event.id, kind: 'tool', name: event.name, input: event.input, at: 0 });
  if (event.type === 'tool_finished') {
    const step = steps.findLast(step => step.kind === 'tool' && step.callId === event.id);
    if (step?.kind === 'tool') Object.assign(step, { status: event.status, result: event.result });
  }
  if (event.type === 'artifact_checked') {
    const { type: _type, ...evidence } = event;
    steps.push({ ...evidence, id: 'check-' + steps.length, kind: 'artifact-check', at: 0 });
  }
}

const publicWebTools = new Set(['web_search', 'web_read', 'submit_cited_answer']);
const codeAuditTools = new Set(['read_file', 'list_files', 'replace_text', 'run_check', 'delegate_explore', 'delegate_code', 'run_review', 'write_artifact', 'run_preview_scenario']);

export function shouldShowCodeAudit(steps: TraceStep[], filesChanged = 0): boolean {
  const names = steps.flatMap(step => step.kind === 'tool' ? [step.name] : []);
  return filesChanged > 0 || !names.some(name => publicWebTools.has(name))
    || names.some(name => codeAuditTools.has(name))
    || steps.some(step => step.kind === 'artifact-check');
}
