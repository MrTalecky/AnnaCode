import { useId, useState } from 'react';
import { ChevronDown, CircleCheck, CircleHelp, FileSearch, ScanLine, TriangleAlert } from 'lucide-react';
import { auditPlainSummary, auditVerdict } from '../code-audit';
import type { Entry } from '../sessions';
import { Button } from './shadcn/button';
import styles from './code-audit-card.module.css';

type AuditEntry = Extract<Entry, {kind: 'code-audit'}>;

const outcomes = {
  confirmed: { icon: CircleCheck, label: 'Confirmed' },
  issue: { icon: TriangleAlert, label: 'Needs attention' },
  unknown: { icon: CircleHelp, label: 'Unverified' },
  observed: { icon: FileSearch, label: 'Observed' },
};

export function CodeAuditCard({ entry, onChoice }: { entry: AuditEntry; onChoice?: (choice: 'on' | 'off') => void }) {
  const [open, setOpen] = useState(false);
  const evidenceId = useId();
  const report = entry.status === 'complete' ? entry.report : undefined;
  const rows = report?.rows.map(row => {
    // Older reports stored successful read-backs as observations.
    if (row.label === 'Artifact checks' && row.status === 'observed' &&
      row.details.length > 0 && row.details.every(detail => detail.startsWith('passed · '))) {
      return { ...row, status: 'confirmed' as const };
    }
    return row;
  }) ?? [];
  const limited = report && rows.every(row => row.status === 'unknown');
  const verdict = report?.verdict ?? auditVerdict(rows);
  const passed = rows.filter(row => row.status === 'confirmed');
  const tone = entry.status === 'running' ? 'running' : verdict === 'fail' ? 'issue' : verdict === 'pass' ? 'confirmed' : 'neutral';
  const Icon = tone === 'running' ? ScanLine : tone === 'confirmed' ? CircleCheck
    : tone === 'issue' ? TriangleAlert : FileSearch;
  const label = entry.status === 'running' ? 'Checking task result…'
    : entry.status === 'interrupted' ? 'Task check interrupted' : 'Task check';
  const summary = !report ? undefined : verdict === 'fail' ? 'Check failed'
    : passed.length === 1 && passed[0].label === 'Artifact checks' ? 'Artifact checks passed'
    : passed.length ? `${passed.length} check${passed.length === 1 ? '' : 's'} passed`
    : limited ? 'Limited evidence' : 'No checks confirmed';
  const content = <>
    <span className={styles.mark} aria-hidden="true"><Icon key={tone} size={19} /></span>
    <span className={styles.headline}><strong>{label}</strong>
      {summary && <span className={styles.summary}>{summary}</span>}
      {report && <span className={styles.plainSummary}>{auditPlainSummary(rows, report.tasks)}</span>}
    </span>
    {report && <ChevronDown size={16} className={styles.chevron} aria-hidden="true" />}
  </>;

  return <section className={styles.card} data-tone={tone} data-open={open} aria-label={report ? 'Task check result' : undefined}>
    {report ? <button type="button" className={styles.header} aria-expanded={open}
      aria-controls={evidenceId} onClick={() => setOpen(value => !value)}>{content}</button>
      : <div className={styles.header} role="status">{content}</div>}
    {report && <>
      <div id={evidenceId} className={styles.disclosure} inert={!open}>
        <div className={styles.clip}>
          <div className={styles.body}>
            {limited ? <div className={styles.limited}>
              <CircleHelp size={17} aria-hidden="true" />
              <div><strong>Nothing could be verified automatically</strong>
                <ul className={styles.evidence}>{rows.map((row, index) =>
                  <li key={index}>{row.details.join(' ') || row.label}</li>)}</ul>
              </div>
            </div> : <ul className={styles.rows}>{rows.map((row, index) => {
              const { icon: RowIcon, label: status } = outcomes[row.status];
              return <li key={index} data-status={row.status}>
                <span className={styles.rowIcon}><RowIcon size={15} aria-hidden="true" /></span>
                <div className={styles.rowBody}>
                  <div className={styles.row}><strong>{row.label}</strong><small>{status}</small></div>
                  {row.details.length > 0 && <ul className={styles.evidence}>{row.details.map((detail, number) => <li key={number}>{detail}</li>)}</ul>}
                </div>
              </li>;
            })}</ul>}
            {(report.tasks.length > 0 || report.skills.length > 0) && <details className={styles.task}>
              <summary>Task instructions</summary>
              {report.tasks.map((task, index) => <p key={index}>{task}</p>)}
              {report.skills.length > 0 && <p>Skills read · {report.skills.join(', ')}</p>}
            </details>}
            {!limited && <p className={styles.note}>Checks local files and recorded actions. Other requirements may still need review.</p>}
          </div>
        </div>
      </div>
      {onChoice && <div className={styles.choice}><p>Check future Code tasks automatically?</p>
        <div>
          <Button type="button" variant="outline" size="sm" onClick={() => onChoice('on')}>Keep checks on</Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => onChoice('off')}>Turn off</Button>
        </div>
      </div>}
    </>}
  </section>;
}
