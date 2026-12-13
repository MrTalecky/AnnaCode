import { CirclePause } from 'lucide-react';
import { useState } from 'react';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { pauseLabel, type BudgetPause, type ModelBudget } from '../budget';
import './turn-budget.css';

type PauseOptions = {
  draft?: ModelBudget;
  russian: boolean;
  onClose: () => void;
  onSave: (budget?: ModelBudget) => void;
  allowRemove?: boolean;
};

export function PauseSettings({ draft, russian: ru, onClose, onSave, allowRemove }: PauseOptions) {
  const [custom, setCustom] = useState(false);
  const [seconds, setSeconds] = useState(String(draft?.seconds ?? ''));
  const [requests, setRequests] = useState(String(draft?.requests ?? ''));
  const valid = (value: string, max: number) => !value || (/^\d+$/.test(value) && Number(value) >= 1 && Number(value) <= max);
  const validTime = valid(seconds, 86400);
  const validRequests = valid(requests, Number.MAX_SAFE_INTEGER);
  const apply = (budget?: ModelBudget) => { onSave(budget); onClose(); };
  return <Dialog open onOpenChange={open => { if (!open) onClose(); }}>
    <DialogContent title={ru ? 'Когда сделать паузу?' : 'When should the agent pause?'}
      description={ru ? 'Агент сохранит прогресс и спросит, продолжать ли работу над этой задачей. Начатая операция может завершиться позже.' : 'The agent will save progress and ask before continuing this task. An operation already in progress may finish later.'}>
      <div className="pause-options">
        {[600, 1800].map(time => <Button key={time} type="button" variant="secondary"
          aria-pressed={draft?.seconds === time && !draft.requests} onClick={() => apply({ seconds: time })}>
          {pauseLabel({ seconds: time }, ru)}
        </Button>)}
        <Button type="button" variant="ghost" aria-expanded={custom} onClick={() => setCustom(!custom)}>
          {ru ? 'Свои условия' : 'Custom conditions'}
        </Button>
        {custom && <form className="budget-fields" onSubmit={event => {
          event.preventDefault();
          event.stopPropagation();
          if ((seconds || requests) && validRequests && validTime) apply({ requests: Number(requests) || undefined, seconds: Number(seconds) || undefined });
        }}>
          <label>{ru ? 'Время до паузы, секунды' : 'Time until pause, seconds'}
            <input inputMode="numeric" value={seconds} onChange={event => setSeconds(event.target.value)} aria-invalid={!validTime} />
            <small>{ru ? 'От 1 до 86 400, необязательно' : '1 to 86,400, optional'}</small>
          </label>
          <label>{ru ? 'Запросы к модели' : 'Model requests'}
            <input inputMode="numeric" value={requests} onChange={event => setRequests(event.target.value)} aria-invalid={!validRequests}/>
            <small>{ru ? 'Целое число от 1. Если задать оба условия, сработает первое.' : 'Enter a positive integer. With both conditions set, the first one reached pauses the task.'}</small>
          </label>
          <Button type="submit" disabled={!(seconds || requests) || !validRequests || !validTime}>{ru ? 'Применить' : 'Apply'}</Button>
        </form>}
        {allowRemove && draft && <Button type="button" variant="ghost" onClick={() => apply()}>{ru ? 'Убрать паузу' : 'Remove pause'}</Button>}
      </div>
    </DialogContent>
  </Dialog>;
}

export function BudgetPauseCard({ pause, conditions, russian, disabled, onResume, onDetails }: {
  pause: BudgetPause;
  conditions: ModelBudget;
  russian: boolean;
  disabled: boolean;
  onResume?: (budget: ModelBudget) => Promise<boolean>;
  onDetails: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState(false);
  async function resume(value: ModelBudget) {
    if (busy || disabled || !onResume) return;
    setBusy(true);
    setFailed(false);
    try { setFailed(!await onResume(value)); }
    catch { setFailed(true); }
    finally { setBusy(false); }
  }
  const timeOnly = !conditions.requests && conditions.seconds && conditions.seconds % 60 === 0;
  const again = timeOnly ? russian ? `Продолжить ещё ${conditions.seconds! / 60} мин` : `Continue for ${conditions.seconds! / 60} min` : russian ? 'Продолжить' : 'Continue';
  const reason = pause.reason === 'requests'
    ? russian ? 'Достигнут лимит запросов модели.' : 'The model request limit was reached.'
    : russian ? 'Время работы истекло.' : 'The selected time has elapsed.';
  const title = russian ? 'Работа на паузе' : 'Work paused';
  return <section className="budget-pause" aria-label={title}>
    <CirclePause className="budget-pause-icon" size={19} aria-hidden="true" />
    <div className="budget-pause-body">
      <div role="status"><strong>{title}</strong>
        <p>{reason} {russian ? 'Прогресс сохранён.' : 'Progress saved.'}</p>
        {pause.next_step && <p className="budget-next">{russian ? 'Следующий шаг' : 'Next step'} · {pause.next_step}</p>}
      </div>
      <div className="budget-pause-actions">
        {onResume && <>
          <Button type="button" size="sm" disabled={disabled || busy} onClick={() => void resume(conditions)}>{again}</Button>
          <Button type="button" size="sm" variant="ghost" disabled={disabled || busy} onClick={() => setEditing(true)}>{russian ? 'Изменить условия…' : 'Change conditions…'}</Button>
        </>}
        <Button type="button" size="sm" variant="ghost" onClick={onDetails}>{russian ? 'Детали' : 'Details'}</Button>
      </div>
      {failed && <p role="alert">{russian ? 'Не удалось продолжить. Попробуйте ещё раз.' : 'Could not continue. Try again.'}</p>}
      {editing && <PauseSettings draft={conditions} russian={russian} onClose={() => setEditing(false)} onSave={value => { if (value) void resume(value); }}/>}
    </div>
  </section>;
}
