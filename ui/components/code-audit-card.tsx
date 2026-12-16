import { useId, useState } from 'react';
import { ChevronDown, CircleCheck, CircleHelp, FileSearch, ScanLine, TriangleAlert } from 'lucide-react';
import { auditPlainSummary, auditRussian, auditVerdict } from '../code-audit';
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

const translations: Record<string, string> = {
  'Docker probe': 'Проверка в Docker',
  'No ACK during the write error. Control ACK received after recovery.': 'При ошибке записи ACK не было. После восстановления получен контрольный ACK.',
  'Declared file scope': 'Разрешённые файлы', 'File scope unverified': 'Область изменений не задана',
  'Artifact checks': 'Проверки артефактов', 'Independent review': 'Независимая проверка',
  'Commands recorded': 'Команды', 'No check commands recorded': 'Нет записанных команд проверки',
  'No file changes found': 'Изменений файлов нет', 'Workspace comparison unavailable': 'Сравнение недоступно',
  'The task had no readable Git workspace to compare.': 'Не удалось прочитать рабочую папку Git.',
  'Some paths were outside the snapshot limits or could not be read.': 'Часть файлов не удалось прочитать или они превысили лимит снимка.',
  'Declare a scope with “Allowed files: src/**” to compare it.': 'Укажите в задаче «Только файлы: src/**».',
  'Files changed after this check.': 'После проверки файлы изменились.',
  'Local tests cannot confirm a remote pipeline. Check the pipeline for the requested commit.': 'Проверьте статус пайплайна для нужного коммита отдельно от локальных тестов.',
  'No completed run with an exit code was recorded.': 'Нет завершённого запуска с кодом выхода.',
  'No matching verification result.': 'Нет подтверждения результата.',
  'Current Python files could not be verified.': 'Не удалось подтвердить результат на текущих файлах Python.',
  'Unrecognized requirement': 'Не удалось распознать требование',
  'List each command on a separate line using “Required check: npm test”.': 'Укажите каждую команду отдельно, например «Обязательная проверка: npm test».',
  'CI pipeline': 'Пайплайн CI', Confirmed: 'Подтверждено', 'Needs attention': 'Ошибка', Unverified: 'Нет данных', Observed: 'Наблюдение',
  Added: 'Добавлено', Removed: 'Удалено', Modified: 'Изменено', 'Outside scope': 'Вне области', Allowed: 'Разрешено',
  'Ran successfully': 'Успешно', Failed: 'Ошибка', Passed: 'Пройдено', Succeeded: 'Успешно', Outdated: 'Устарело',
  'Passed on current files': 'Пройдено на текущих файлах', 'Outcome unknown': 'Результат неизвестен',
};
export function CodeAuditCard({ entry, onChoice, onFile, onDraft }: { entry: AuditEntry;
  onFile?: (path: string) => void; onDraft?: (text: string) => void; onChoice?: (choice: 'on' | 'off') => void }) {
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
  const ru = auditRussian(report?.tasks ?? []);
  const t = (en: string, local: string) => ru ? local : en;
  function translate(text: string) {
    if (!ru) return text;
    const [prefix, ...rest] = text.split(' · ');
    return [translations[prefix] ?? prefix.replace(/^(\d+) files? changed$/, 'Изменено файлов: $1'), ...rest].join(' · ');
  }
  const verdict = auditVerdict(rows);
  const retry = rows.filter(row => row.status === 'issue' || row.status === 'unknown');
  const draft = t('Review the unresolved items from the previous task on the current files. Report CI separately. Do not edit files.',
    'Проверь нерешённые пункты предыдущей задачи на текущих файлах. CI укажи отдельно. Не меняй файлы.') +
    '\n' + retry.map(row => '• ' + translate(row.label)).join('\n');
  const [added, setAdded] = useState(false);
  const passed = rows.filter(row => row.status === 'confirmed');
  const tone = entry.status === 'running' ? 'running' : verdict === 'fail' ? 'issue' : verdict === 'pass' ? 'confirmed' : 'neutral';
  const Icon = tone === 'running' ? ScanLine : tone === 'confirmed' ? CircleCheck
    : tone === 'issue' ? TriangleAlert : FileSearch;
  const label = entry.status === 'running' ? 'Checking task result…'
    : entry.status === 'interrupted' ? 'Task check interrupted' : t('Task check', 'Проверка задачи');
  const summary = !report ? undefined : verdict === 'fail' ? t('Check failed', 'Есть ошибки')
    : retry.length ? t(passed.length ? 'Partially verified' : 'Limited evidence', passed.length ? 'Частично' : 'Мало данных')
    : passed.length === 1 && passed[0].label === 'Artifact checks' ? t('Artifact checks passed', 'Артефакты проверены')
    : ru && passed.length ? 'Пройдено: ' + passed.length : passed.length ? `${passed.length} check${passed.length === 1 ? '' : 's'} passed`
    : t('No checks confirmed', 'Нет подтверждений');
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
            <ul className={styles.rows}>{rows.map((row, index) => {
              const { icon: RowIcon, label: status } = outcomes[row.status];
              return <li key={index} data-status={row.status}>
                <span className={styles.rowIcon}><RowIcon size={15} aria-hidden="true" /></span>
                <div className={styles.rowBody}>
                  <div className={styles.row}><strong>{translate(row.label)}</strong><small>{translate(status)}</small></div>
                  {row.details.length > 0 && <ul className={styles.evidence}>{row.details.map((detail, number) => {
                    const path = report.changes?.files.find(file => file.change !== 'removed'
                      && detail.replace(/^(Added|Modified|Outside scope) · /, '') === file.path)?.path;
                    return <li key={number}>{path && onFile
                      ? <button className={styles.file} onClick={() => onFile(path)}>{translate(detail)}</button>
                      : translate(detail)}</li>;
                  })}</ul>}
                </div>
              </li>;
            })}</ul>
            {(report.tasks.length > 0 || report.skills.length > 0) && <details className={styles.task}>
              <summary>{t('Task instructions','Условия задачи')}</summary>
              {report.tasks.map((task, index) => <p key={index}>{task}</p>)}
              {report.skills.length > 0 && <p>Skills read · {report.skills.join(', ')}</p>}
            </details>}
            <p className={styles.note}>Blastcheck · {t('Local files and recorded actions at the end of this turn.', 'Локальные файлы и действия на момент завершения задачи.')}</p>
            {onDraft && retry.length > 0 && <Button className={styles.retry} variant="outline" size="sm" disabled={added}
              onClick={() => { onDraft(draft); setAdded(true); }}>
              {added ? t('Added to draft', 'Добавлено в черновик') : t('Draft follow-up', 'Подготовить запрос на проверку')}
            </Button>}
          </div>
        </div>
      </div>
      {onChoice && <div className={styles.choice}><p>{t('Check future Code tasks automatically?','Проверять следующие задачи Code автоматически?')}</p>
        <div>
          <Button type="button" variant="outline" size="sm" onClick={() => onChoice('on')}>{t('Keep checks on','Оставить включёнными')}</Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => onChoice('off')}>{t('Turn off','Отключить')}</Button>
        </div>
      </div>}
    </>}
  </section>;
}
