import { FileDiff } from 'lucide-react';
import { fileAction, type TraceStep } from '../activity-trace';
import type { CodeAuditEvidence } from '../desktop';
import { Button } from './shadcn/button';

export function TurnChanges({ steps, evidence, onOpenFile, onChanges }: {
  steps: TraceStep[];
  evidence?: CodeAuditEvidence;
  onOpenFile: (path: string) => void;
  onChanges?: () => void;
}) {
  const edits = new Map<string, { added: number; removed: number } | undefined>();
  for (const step of steps) {
    if (step.kind !== 'tool' || step.name !== 'replace_text' || step.status !== 'succeeded') continue;
    const file = step.fileAction ?? fileAction(step.name, step.input);
    if (!file) continue;
    const previous = edits.has(file.path) ? edits.get(file.path) : { added: 0, removed: 0 };
    const lines = file.lines ?? fileAction(step.name, step.input)?.lines;
    edits.set(file.path, previous && lines ? { added: previous.added + lines.added, removed: previous.removed + lines.removed } : undefined);
  }
  const files = new Map((evidence?.files ?? []).map(file => [file.path, file.change] as const));
  if (evidence?.coverage !== 'complete') {
    for (const path of edits.keys()) if (!files.has(path)) files.set(path, 'modified');
  }
  const count = Math.max(files.size, evidence?.file_count ?? 0);
  if (!count) return null;
  return <section className="turn-changes" aria-label="Files changed in this turn">
    <div className="turn-changes-header">
      <span className="turn-changes-mark"><FileDiff size={17} aria-hidden="true" /></span>
      <strong>{count} {count === 1 ? 'file' : 'files'} changed</strong>
      {onChanges && <Button type="button" size="sm" variant="outline" onClick={onChanges}>View changes</Button>}
    </div>
    <ul className="turn-changes-files">
      {[...files].slice(0, 5).map(([path, change]) => {
        const delimiter = path.lastIndexOf('/') + 1;
        const lines = change === 'modified' ? edits.get(path) : undefined;
        const label = change === 'added' ? 'Added' : change === 'removed' ? 'Removed'
          : lines ? `+${lines.added} −${lines.removed}` : 'Modified';
        return <li key={path}><Button type="button" variant="ghost" title={path}
          aria-label={`${change === 'removed' ? 'View changes for' : 'Open'} ${path} · ${label}`} disabled={change === 'removed' && !onChanges} onClick={change === 'removed' ? onChanges : () => onOpenFile(path)}>
          <span className="turn-changes-path"><span>{path.slice(0, delimiter)}</span>{path.slice(delimiter)}</span>
          <span className="turn-changes-detail" data-change={change}
            title={lines ? 'Lines added and removed in recorded edits' : undefined}>
            {lines ? <><span data-lines="added">+{lines.added}</span>{' '}<span data-lines="removed">−{lines.removed}</span></> : label}
          </span>
        </Button></li>;
      })}
      {count > 5 && <li className="turn-changes-more">+{count - 5} more</li>}
    </ul>
  </section>;
}
