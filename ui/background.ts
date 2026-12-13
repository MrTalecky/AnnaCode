import { readBudget } from './budget';
import type { BudgetPause, BudgetUsage } from './budget';
import type { BackgroundUpdate } from './desktop';
import type { Chat, Entry } from './sessions';
import { auditToolEvent, codeAuditId, codeAuditReport, pendingAuditTasks, shouldShowCodeAudit } from './code-audit';
import type { CodeAuditEvidence } from './desktop';
import { addSubagentEvent, traceText, type TraceEntry, type TraceStep } from './activity-trace';

// Turn and event IDs survive both sides of the native/webview delivery boundary.
export function applyBackground(chat: Chat, job: BackgroundUpdate, visible: boolean): Chat {
  const traceId = 'background-' + job.id;
  const previous = chat.entries.find((entry): entry is TraceEntry => entry.id === traceId && entry.kind === 'trace');
  const at = previous?.startedAt ?? Date.now();
  const entries: Entry[] = [];
  const steps: TraceStep[] = [];
  const files = new Set<string>();
  let contextUsage: TraceEntry['contextUsage'];
  let outputTokens: number | undefined;
  let workspace: string | undefined;
  let budget: BudgetUsage | undefined;
  let budgetPause: BudgetPause | undefined;
  let progress: string | undefined;
  let auditing = false;
  let evidence: CodeAuditEvidence | undefined;
  const auditTrace: TraceStep[] = [];
  for (const [index, event] of job.events.entries()) {
    const id = traceId + '-' + index;
    auditToolEvent(auditTrace, event);
    switch (event.type) {
      case 'code_audit_started': auditing = true; break;
      case 'code_audit_finished': evidence = event.evidence; break;
      case 'task_started':
        entries.push({ id, kind: 'task-start', mode: event.mode, text: event.text, assumption: event.assumption });
        steps.push({ id, kind: 'task-start', mode: event.mode, reason: event.reason, assumption: event.assumption, stopBefore: event.stop_before, at: 0 });
        break;
      case 'context_usage': contextUsage = { estimated: event.estimated, limit: event.limit }; break;
      case 'turn_usage': outputTokens = event.output_tokens; break;
      case 'model_budget': budget = { limit: event.limit, remaining: event.remaining }; break;
      case 'budget_paused': budgetPause = { reason: event.reason, next_step: event.next_step }; break;
      case 'model_progress':
        progress = event.text;
        steps.push({ id, kind: 'progress', text: event.text, at: 0 });
        break;
      case 'progress': steps.push({ id, kind: 'progress', text: event.text, at: 0 }); break;
      case 'subagent_started':
      case 'subagent_activity':
      case 'subagent_review_ready':
      case 'subagent_finished': {
        const elapsed = 'elapsed_ms' in event && typeof event.elapsed_ms === 'number' ? event.elapsed_ms : 0;
        if (event.type === 'subagent_started') {
          steps.push({ kind: 'subagent', id, agentId: event.id, callId: event.parent_call_id, title: event.title,
            task: traceText(event.task), editing: event.editing, steps: [], outcome: 'running', at: elapsed });
          break;
        }
        const pos = steps.findLastIndex(s => s.kind === 'subagent' && s.agentId === event.id);
        const agent = steps[pos];
        if (agent?.kind !== 'subagent') break;
        if (event.type === 'subagent_activity') steps[pos] = addSubagentEvent(agent, event.event, elapsed - agent.at);
        else if (event.type === 'subagent_review_ready') agent.reviewId = event.review_id;
        else Object.assign(agent, { outcome: event.outcome, result: traceText(event.result), finishedAt: elapsed });
        break;
      }
      case 'tool_finished':
        if (steps.some(s => s.kind === 'subagent' && s.callId === event.id)) break;
        steps.push({ id, kind: 'tool', name: event.name, callId: event.id, input: '', status: event.status, at: 0 });
        break;
      case 'workspace_selected': workspace = event.path; break;
      case 'workspace_switch_suggested': entries.push({ id, kind: 'workspace-switch', path: event.path }); break;
      case 'external_action': entries.push({ id, kind: 'external-action', issue: event.issue, url: event.url }); break;
      case 'user_message': entries.push({ id, kind: 'agent-message', text: event.text, replyTo: job.id }); break;
      case 'chat_card': entries.push({ id, kind: 'chat-card', card: event.card, caption: event.caption }); break;
      case 'chat_artifact_available':
      case 'artifact_available':
        if (!files.has(event.path)) entries.push({ id, kind: 'artifact', turnId: job.id, file: { project: 'chat:' + job.session, path: event.path } });
        files.add(event.path);
        break;
    }
  }
  if (job.error) entries.push({ id: traceId + '-error', kind: 'error', text: job.error });
  if (job.answer) entries.push({ id: traceId + '-answer', kind: 'agent', text: job.answer, complete: true, replyTo: job.id, at });
  if (job.question) entries.push({ ...job.question, kind: 'decision' });
  const trace: TraceEntry = { id: traceId, kind: 'trace', startedAt: at, duration: Date.now() - at, conditions: previous?.conditions ?? readBudget(job.prompt),
    outcome: !job.done ? 'running' : job.error ? 'failed' : job.question ? 'waiting' : job.paused ? 'paused' : 'complete', steps, outputTokens, contextUsage, workspace, budget, budgetPause, progress };
  const auditId = codeAuditId(job.id);
  const oldAudit = chat.entries.find(entry => entry.id === auditId);
  const existing = new Set(chat.entries.map(e => e.id));
  const transcript = chat.entries.filter(entry => entry.id !== auditId).map(e => e.id === traceId ? trace : e);
  if (!existing.has(job.id)) transcript.push({ id: job.id, kind: 'user', text: job.prompt, at });
  if (!existing.has(traceId)) transcript.push(trace);
  transcript.push(...entries.filter(e => !existing.has(e.id)));
  if (auditing && !job.done) transcript.push({ id: auditId, kind: 'code-audit', status: 'running', at: at });
  if (job.done && evidence && !job.error && !job.question && shouldShowCodeAudit(steps, evidence.file_count)) {
    const currentInput = chat.entries.findIndex(entry => entry.id === job.id);
    const prior = pendingAuditTasks(currentInput < 0 ? chat.entries : chat.entries.slice(0, currentInput));
    transcript.push(oldAudit?.kind === 'code-audit' && oldAudit.status === 'complete' ? oldAudit
      : { id: auditId, kind: 'code-audit', status: 'complete', at: Date.now(), report: codeAuditReport(evidence, [...prior, job.prompt], auditTrace) });
  }
  return { ...chat, ...(job.paused ? { queuePaused: true } : {}), entries: transcript, unreadResult: chat.unreadResult || (job.done && !visible), updatedAt: Date.now() };
}
