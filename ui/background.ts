import type { BackgroundUpdate } from './desktop';
import type { Chat, Entry } from './sessions';
import type { TraceEntry, TraceStep } from './activity-trace';

// Turn and event IDs survive both sides of the native/webview delivery boundary.
export function applyBackground(chat: Chat, job: BackgroundUpdate, visible: boolean): Chat {
  const traceId = 'background-' + job.id;
  const previous = chat.entries.find((entry): entry is TraceEntry => entry.id === traceId && entry.kind === 'trace');
  const at = previous?.startedAt ?? Date.now();
  const entries: Entry[] = [];
  const steps: TraceStep[] = [];
  const files = new Set<string>();
  let outputTokens: number | undefined;
  for (const [index, event] of job.events.entries()) {
    const id = traceId + '-' + index;
    switch (event.type) {
      case 'task_started':
        entries.push({ id, kind: 'task-start', mode: event.mode, text: event.text, assumption: event.assumption });
        steps.push({ id, kind: 'task-start', mode: event.mode, reason: event.reason, assumption: event.assumption, stopBefore: event.stop_before, at: 0 });
        break;
      case 'turn_usage': outputTokens = event.output_tokens; break;
      case 'progress': steps.push({ id, kind: 'progress', text: event.text, at: 0 }); break;
      case 'tool_finished':
        steps.push({ id, kind: 'tool', name: event.name, callId: event.id, input: '', status: event.status, at: 0 });
        break;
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
  const trace: TraceEntry = { id: traceId, kind: 'trace', startedAt: at, duration: Date.now() - at,
    outcome: !job.done ? 'running' : job.error ? 'failed' : job.question ? 'waiting' : 'complete', steps, outputTokens };
  const existing = new Set(chat.entries.map(e => e.id));
  const transcript = chat.entries.map(e => e.id === traceId ? trace : e);
  if (!existing.has(job.id)) transcript.push({ id: job.id, kind: 'user', text: job.prompt, at });
  if (!existing.has(traceId)) transcript.push(trace);
  transcript.push(...entries.filter(e => !existing.has(e.id)));
  return { ...chat, entries: transcript, unreadResult: chat.unreadResult || (job.done && !visible), updatedAt: Date.now() };
}
