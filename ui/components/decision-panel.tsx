import { ArrowRight, ChevronDown, ChevronLeft, ChevronRight, Pencil, X } from 'lucide-react';
import { useId, useRef, useState, type KeyboardEvent } from 'react';
import type { AgentDecision, DecisionAnswer } from '../desktop';
import { Button } from './arc/button/button';

export function DecisionPanel({ question, disabled, sending, onChoose }: {
  question: AgentDecision; disabled: boolean; sending: boolean;
  onChoose: (choice: DecisionAnswer) => void;
}) {
  const pages = [question, ...(question.followups ?? [])];
  const [expanded, setExpanded] = useState(true);
  const [page, setPage] = useState(0);
  const [answers, setAnswers] = useState<Record<number, number | string>>({});
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const heading = useId();
  const panel = useRef<HTMLElement>(null);
  const current = pages[page];
  const answer = answers[page];
  const draft = drafts[page] ?? '';
  const ru = /[а-яё]/i.test(current.prompt);
  const later = ru ? 'Ответить позже' : 'Reply later';
  const reopen = ru ? 'Показать варианты' : 'Show options';
  const other = ru ? 'Свой вариант' : 'Something else';
  const multiple = pages.length > 1;

  function move(index: number) {
    setPage(index);
    panel.current?.focus();
    if (panel.current) panel.current.scrollTop = 0;
  }

  function respond(value: number | string) {
    if (disabled || (typeof value === 'string' && !value.trim())) return;
    if (!multiple) return onChoose(typeof value === 'number' ? value : { text: value });
    const updated = { ...answers, [page]: value };
    setAnswers(updated);
    if (typeof value === 'number') setDrafts({ ...drafts, [page]: '' });
    const missing = pages.findIndex((_, i) => !String(updated[i] ?? '').trim());
    if (missing !== -1) return move(missing);
    onChoose({ text: pages.map((item, i) => {
      const result = updated[i];
      return (i + 1) + '. ' + (typeof result === 'number' ? item.options[result].label : result.trim());
    }).join('\n') });
  }

  function keys(event: KeyboardEvent<HTMLElement>) {
    if (!expanded || disabled || event.nativeEvent.isComposing || event.altKey || event.metaKey || event.ctrlKey) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      setExpanded(false);
      panel.current?.querySelector<HTMLButtonElement>('.decision-close')?.focus();
      return;
    }
    if (event.target instanceof HTMLInputElement || event.shiftKey) return;
    const rows = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('.decision-row'));
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const index = rows.indexOf(event.target as HTMLButtonElement);
      const next = event.key === 'ArrowDown' ? index + 1 : index <= 0 ? rows.length - 1 : index - 1;
      rows[next % rows.length]?.focus();
    } else if (/^[1-4]$/.test(event.key) && !event.repeat) {
      event.preventDefault();
      rows[Number(event.key) - 1]?.click();
    }
  }

  return <section ref={panel} className="composer-decision" aria-labelledby={heading} data-message-id={question.id}
    data-expanded={expanded} aria-busy={sending} tabIndex={0} onKeyDown={keys}>
    <header>
      <h2 id={heading} aria-live="polite">{current.prompt}</h2>
      {expanded && multiple && <div className="decision-pages">
        <button type="button" disabled={!page || disabled} aria-label={ru ? 'Назад' : 'Previous question'} onClick={() => move(page - 1)}><ChevronLeft size={14}/></button>
        <span>{page + 1} {ru ? 'из' : 'of'} {pages.length}</span>
        <button type="button" disabled={page === pages.length - 1 || disabled} aria-label={ru ? 'Далее' : 'Next question'} onClick={() => move(page + 1)}><ChevronRight size={14}/></button>
      </div>}
      <button type="button" className="decision-close" aria-label={expanded ? later : reopen} title={expanded ? later : reopen}
        aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        {expanded ? <X size={17}/> : <ChevronDown size={17}/>}
      </button>
    </header>
    {expanded && <>
      {current.options.map((option, index) => <button key={page + '-' + index} type="button" className="decision-row"
        aria-keyshortcuts={String(index + 1)} disabled={disabled} data-selected={answer === index || undefined}
        title={option.detail} aria-describedby={option.detail ? heading + '-' + index : undefined} onClick={() => respond(index)}>
        <kbd aria-hidden="true">{index + 1}</kbd>
        <span>{option.label}</span>
        <ArrowRight size={16} aria-hidden="true"/>
        {option.detail && <span hidden id={heading + '-' + index}>{option.detail}</span>}
      </button>)}
      <footer>
        <label><span><Pencil size={14} aria-hidden="true"/></span>
          <input aria-label={other} placeholder={other} disabled={disabled} value={draft}
            onChange={event => {
              setDrafts({ ...drafts, [page]: event.currentTarget.value });
              const updated = { ...answers };
              delete updated[page];
              setAnswers(updated);
            }}
            onKeyDown={event => {
              if (event.key === 'Enter') {
                event.preventDefault();
                if (!event.nativeEvent.isComposing && !event.repeat) respond(draft);
              }
            }}/>
        </label>
        {draft.trim() ? <Button type="button" size="sm" disabled={disabled} onClick={() => respond(draft)}>
          {multiple && pages.some((_, i) => i !== page && answers[i] === undefined) ? (ru ? 'Далее' : 'Continue') : (ru ? 'Отправить' : 'Send')} <ArrowRight size={14}/>
        </Button> : !multiple && question.can_skip && <Button type="button" size="sm" variant="secondary" disabled={disabled}
          title={ru ? 'Использовать обратимый вариант по умолчанию' : 'Use a reversible default'}
          onClick={() => onChoose('skip')}>{ru ? 'Пропустить' : 'Skip'}</Button>}
      </footer>
    </>}
  </section>;
}
