import type { ReactNode } from 'react';
import { Brain, ChevronRight } from 'lucide-react';
import type { Entry } from '../sessions';

export function TurnEntries({ entries, replies, render }: {
  entries: Entry[]; replies: ReadonlyMap<string, unknown>; render: (entry: Entry) => ReactNode;
}) {
  const output: ReactNode[] = [];
  let turn: Entry[] = [];
  function flush() {
    const completed = turn.some(entry => replies.has(entry.id));
    const activities = completed ? turn.filter(entry =>
      ['thought', 'trace', 'tool', 'task-start'].includes(entry.kind)) : [];
    const folded = new Set(activities);
    for (const entry of turn) {
      if (!folded.has(entry)) output.push(render(entry));
      else if (entry === activities[0]) output.push(
        <details className="finished-activity" key={'activity-' + entry.id}>
          <summary><Brain size={15}/>Thinking<ChevronRight size={13}/></summary>
          <div>{activities.map(render)}</div>
        </details>);
    }
    turn = [];
  }
  for (const entry of entries) {
    if (entry.kind === 'user') flush();
    turn.push(entry);
  }
  flush();
  return output;
}
