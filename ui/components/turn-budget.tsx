import { Popover } from '@base-ui/react/popover';
import { ArrowRight, CirclePause, Gauge } from 'lucide-react';
import { useId, useState } from 'react';
import { Button } from './arc/button/button';
import type { BudgetPause, BudgetUsage, ModelBudget } from '../budget';
import './turn-budget.css';

type BudgetPickerProps = {
  draft?: ModelBudget;
  usage?: BudgetUsage;
  russian: boolean;
  disabled?: boolean;
  onSave: (budget?: ModelBudget) => void;
  onResume?: (budget: ModelBudget) => Promise<boolean>;
};

export function BudgetPicker({ draft, usage, russian, disabled, onSave, onResume }: BudgetPickerProps) {
  const [open, setOpen] = useState(false);
  const [requests, setRequests] = useState('');
  const [seconds, setSeconds] = useState('');
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const fieldId = useId();
  const valid = (value: string, maximum: number) => /^\d+$/.test(value) && Number(value) >= 1 && Number(value) <= maximum;
  const validRequests = valid(requests, 96);
  const validTime = seconds === '' || valid(seconds, 86400);
  const usable = validRequests && validTime;
  const name = onResume
    ? (russian ? 'Задать бюджет и продолжить' : 'Set budget and continue')
    : (russian ? 'Бюджет хода' : 'Turn budget');
  const label = usage
    ? russian ? `Осталось ${usage.remaining} из ${usage.limit}` : `${usage.remaining} of ${usage.limit} left`
    : draft ? russian ? `Лимит: ${draft.requests}` : `Limit: ${draft.requests}` : russian ? 'Бюджет' : 'Budget';

  async function save() {
    if (!usable || saving) return;
    const budget = { requests: Number(requests), seconds: seconds ? Number(seconds) : undefined };
    if (!onResume) {
      onSave(budget);
      setOpen(false);
      return;
    }
    setSaving(true);
    setError('');
    try {
      if (await onResume(budget)) setOpen(false);
      else setError(russian ? 'Не удалось продолжить. Попробуйте ещё раз.' : 'Could not continue. Try again.');
    } catch {
      setError(russian ? 'Не удалось продолжить. Попробуйте ещё раз.' : 'Could not continue. Try again.');
    } finally {
      setSaving(false);
    }
  }

  return <Popover.Root open={open} onOpenChange={next => {
    if (saving) return;
    if (next) {
      setRequests(String(draft?.requests ?? 8));
      setSeconds(String(draft?.seconds ?? ''));
      setError('');
    }
    setOpen(next);
  }}>
    {onResume ? <Popover.Trigger render={<Button type="button" size="sm" />} disabled={disabled}>
      {name}<ArrowRight size={14} aria-hidden="true" />
    </Popover.Trigger> : <Popover.Trigger type="button" className="composer-config-button budget-trigger"
      data-limited={!!(draft || usage) || undefined} aria-label={usage ? `${name}. ${label}` : name} title={name} disabled={disabled}>
      <Gauge size={16} aria-hidden="true" /><span>{label}</span>
    </Popover.Trigger>}
    <Popover.Portal>
      <Popover.Positioner side="top" align="start" sideOffset={8} collisionPadding={10} className="budget-positioner">
        <Popover.Popup className="chat-context budget-popover" aria-label={name} onKeyDown={event => {
          if (event.key === 'Enter' && event.target instanceof HTMLInputElement) {
            event.preventDefault();
            void save();
          }
        }}>
          <Popover.Title>{name}</Popover.Title>
          <div className="budget-fields">
            <label htmlFor={fieldId + '-requests'}>
              {russian ? 'Запросы модели' : 'Model requests'}
              <input id={fieldId + '-requests'} inputMode="numeric" value={requests} onChange={event => setRequests(event.target.value)}
                maxLength={3} disabled={saving} aria-invalid={!validRequests || undefined} aria-describedby={fieldId + '-request-help'} />
              <small id={fieldId + '-request-help'}>1–96</small>
            </label>
            <label htmlFor={fieldId + '-time'}>
              {russian ? 'Время на запуск запросов' : 'Time to start requests'}
              <input id={fieldId + '-time'} inputMode="numeric" value={seconds} onChange={event => setSeconds(event.target.value)}
                maxLength={5} disabled={saving} aria-invalid={!validTime || undefined} aria-describedby={fieldId + '-time-help'} />
              <small id={fieldId + '-time-help'}>{russian ? '1–86 400 с, необязательно' : '1–86,400 sec, optional'}</small>
            </label>
          </div>
          {error && <p className="budget-error" role="alert">{error}</p>}
          <div className="budget-popover-actions">
            {draft && !onResume && <Button type="button" size="sm" variant="ghost" onClick={() => { onSave(undefined); setOpen(false); }}>
              {russian ? 'Снять лимит' : 'Remove limit'}
            </Button>}
            <Button type="button" size="sm" disabled={!usable || saving} onClick={() => void save()}>
              {onResume ? saving ? (russian ? 'Продолжаю…' : 'Resuming…') : (russian ? 'Продолжить' : 'Continue')
                : russian ? 'Установить' : 'Set limit'}
            </Button>
          </div>
        </Popover.Popup>
      </Popover.Positioner>
    </Popover.Portal>
  </Popover.Root>;
}

export function BudgetPauseCard({ pause, russian, disabled, onResume, onDetails }: {
  pause: BudgetPause;
  russian: boolean;
  disabled: boolean;
  onResume?: (budget: ModelBudget) => Promise<boolean>;
  onDetails: () => void;
}) {
  const reason = pause.reason === 'requests'
    ? russian ? 'Достигнут лимит запросов модели.' : 'The model request limit was reached.'
    : russian ? 'Истекло время для запуска новых запросов.' : 'The time to start new requests expired.';
  const title = russian ? 'Работа на паузе' : 'Work paused';
  return <section className="budget-pause" aria-label={title}>
    <CirclePause className="budget-pause-icon" size={19} aria-hidden="true" />
    <div className="budget-pause-body">
      <div role="status">
        <strong>{title}</strong>
        <p>{reason}</p>
        <p className="budget-next">{pause.next_step
          ? <>{russian ? 'Следующий шаг' : 'Next step'} · {pause.next_step}</>
          : russian ? 'Прогресс сохранён. Агент сверит его с задачей и продолжит.' : 'Progress is saved. The agent will review it and continue.'}</p>
      </div>
      <div className="budget-pause-actions">
        {onResume && <BudgetPicker russian={russian} disabled={disabled} onSave={() => {}} onResume={onResume} />}
        <Button type="button" size="sm" variant="ghost" onClick={onDetails}>{russian ? 'Детали' : 'Details'}</Button>
      </div>
    </div>
  </section>;
}
