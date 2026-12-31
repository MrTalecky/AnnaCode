import type { ChatCopy } from '../chat-language';
import { ChevronDown, ChevronLeft, ChevronRight, Check, Mic, Square, X } from 'lucide-react';
import { useId, useRef, useState, type KeyboardEvent } from 'react';
import type { AgentDecision, DecisionAnswer } from '../desktop';
import { Button } from './arc/button/button';

export function DecisionPanel({ copy, question, disabled, sending, onChoose, dictating, preview, voiceLabel, onDictate }: {
  copy: ChatCopy; question: AgentDecision; disabled: boolean; sending: boolean;
  onChoose: (choice: DecisionAnswer) => void;
  dictating: boolean; preview: string; voiceLabel: string;
  onDictate: (draft: string, commit: (text: string) => void) => void;
}) {
  const pages = [question, ...(question.followups ?? [])];
  const [expanded, setExpanded] = useState(true);
  const [page, setPage] = useState(0);
  const [answers, setAnswers] = useState<Record<number, number | string>>({});
  const [confirmed, setConfirmed] = useState<Record<number, number | string>>({});
  const [drafts, setDrafts] = useState<Record<number, string>>({});
  const otherInput = useRef<HTMLInputElement>(null);
  const heading = useId();
  const panel = useRef<HTMLElement>(null);
  const current = pages[page];
  const answer = answers[page] ?? current.recommendation;
  const draft = drafts[page] ?? '';
  const {later, reopen, other} = copy;
  const multiple = pages.length > 1;

  const proposal = !multiple && question.can_skip && current.options.length === 2;
  const next = multiple && pages.some((_, i) => i !== page && (confirmed[i] === undefined || answers[i] !== confirmed[i]));
  const shortcut = /Mac/.test(navigator.userAgent) ? '⌘ Return' : 'Ctrl + Enter';

  const letter = (index: number) => String.fromCharCode(65 + index);

  function editDraft(text: string) {
    setDrafts(values => ({ ...values, [page]: text }));
    setAnswers(values => ({ ...values, [page]: text }));
  }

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
    setConfirmed({...confirmed,[page]:value});
    const missing = pages.findIndex((_, i) => i !== page && (confirmed[i] === undefined || updated[i] !== confirmed[i]));
    if (missing !== -1) return move(missing);
    onChoose({ text: pages.map((item, i) => {
      const result = updated[i];
      return (i + 1) + '. ' + (typeof result === 'number' ? item.options[result].label : result.trim());
    }).join('\n') });
  }

  function keys(event: KeyboardEvent<HTMLElement>) {
    if (!expanded || disabled || event.nativeEvent.isComposing || event.altKey || event.repeat) return;
    if (event.ctrlKey || event.metaKey) {
      if (event.key === 'Enter') {
        event.preventDefault();
        event.stopPropagation();
        respond(answer);
      }
      return;
    }
    if (event.key === 'Escape') {
      event.preventDefault();
      setExpanded(false);
      panel.current?.querySelector<HTMLButtonElement>('.decision-close')?.focus();
      return;
    }
    if (event.target instanceof HTMLInputElement || event.shiftKey) return;
    if (proposal) return;
    const rows = Array.from(event.currentTarget.querySelectorAll<HTMLButtonElement>('.decision-row'));
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      const index = rows.indexOf(event.target as HTMLButtonElement);
      const next = event.key === 'ArrowDown' ? index + 1 : index <= 0 ? rows.length - 1 : index - 1;
      rows[next % rows.length]?.focus();
    } else if (/^[1-4a-z]$/i.test(event.key)) {
      const index = Number(event.key) - 1;
      const choice = Number.isNaN(index) ? event.key.toUpperCase().charCodeAt(0) - 65 : index;
      if (choice === rows.length && Number.isNaN(index)) {
        event.preventDefault();
        otherInput.current?.focus();
        return;
      }
      if (choice >= rows.length) return;
      event.preventDefault();
      rows[choice].click();
    }
  }

  return <>
    {!proposal && expanded && <div className="decision-status"><span>{copy.needed}</span></div>}
    <section ref={panel} className="composer-decision" aria-labelledby={heading} data-message-id={question.id}
    data-proposal={proposal || undefined} data-expanded={expanded} aria-busy={sending} tabIndex={0} onKeyDown={keys}>
    {expanded && proposal && <p className="proposal-detail">{current.options[current.recommendation].detail}</p>}
    <header>
      <h2 id={heading} aria-live="polite">{current.prompt}</h2>
      <button type="button" className="decision-close" disabled={dictating} aria-label={expanded ? later : reopen} title={expanded ? later : reopen}
        aria-expanded={expanded} onClick={() => setExpanded(!expanded)}>
        {expanded ? <X size={17}/> : <ChevronDown size={17}/>}
      </button>
    </header>
    {expanded && (proposal ? <footer>
      {[current.recommendation, 1-current.recommendation].map((index,i) =>
        <Button type="button" key={index} variant={i ? 'secondary' : 'primary'} size="sm"
          aria-keyshortcuts={i ? undefined : 'Meta+Enter Control+Enter'}
          title={current.options[index].detail + (i ? '' : ' · ' + shortcut)} disabled={disabled} onClick={() => respond(index)}>
          {current.options[index].label}
        </Button>)}
      <Button type="button" variant="ghost" size="sm" disabled={disabled} onClick={() => onChoose('skip')}>{copy.skip}</Button>
    </footer> : <>
      {current.options.map((option, index) => <button key={page + '-' + index} type="button" className="decision-row"
        aria-keyshortcuts={[index + 1, letter(index)].join(" ")} disabled={disabled} aria-pressed={answer === index}
        aria-label={option.label} aria-describedby={heading + '-' + index}
        onClick={event => {
          event.currentTarget.focus({preventScroll:true});
          setAnswers({...answers,[page]:index});
        }}>
        <span className="decision-number" aria-hidden="true">{letter(index)}</span>
        <span>{option.label}<span id={heading + '-' + index}>
          {index === current.recommendation && <em>{copy.recommended}</em>}
          <span className="decision-detail">{option.detail}</span>
        </span></span>
        {answer === index && <Check size={17} aria-hidden="true" />}
      </button>)}
      <footer>
        <div className="decision-other">
          <span className="decision-number" aria-hidden="true">{letter(current.options.length)}</span>
          <input ref={otherInput} aria-label={other} placeholder={other} disabled={disabled}
            value={preview ? [draft, preview].filter(Boolean).join(' ') : draft}
            onFocus={() => setAnswers({...answers,[page]:draft})}
            onChange={event => editDraft(event.currentTarget.value)}
            onKeyDown={event => {
              if (event.key === 'Enter' && !event.nativeEvent.isComposing) {
                event.preventDefault();
                event.stopPropagation();
                if (!event.repeat) respond(draft);
              }
            }}/>
          <Button type="button" size="sm" variant="ghost" aria-pressed={dictating}
            aria-label={other + ' · ' + voiceLabel} disabled={disabled && !dictating}
            onClick={() => onDictate(draft, editDraft)}>
            {dictating ? <Square size={14} aria-hidden="true"/> : <Mic size={17} aria-hidden="true"/>}
          </Button>
        </div>
      {multiple && <div className="decision-pages">
        <button type="button" disabled={!page || disabled} aria-label={copy.back} onClick={() => move(page - 1)}><ChevronLeft size={14}/></button>
        <span>{page + 1} {copy.of} {pages.length}</span>
        <button type="button" disabled={page === pages.length - 1 || disabled} aria-label={copy.forward} onClick={() => move(page + 1)}><ChevronRight size={14}/></button>
      </div>}
        {!multiple && question.can_skip && <Button type="button" size="sm" variant="secondary" disabled={disabled}
          onClick={() => onChoose('skip')}>{copy.skip}</Button>}
        <Button type="button" size="sm" disabled={disabled || (typeof answer === 'string' && !answer.trim())}
          title={shortcut} aria-keyshortcuts="Control+Enter Meta+Enter" onClick={() => respond(answer)}>
          {next ? (copy.next) : (copy.send)}
        </Button>
      </footer>
    </>)}
  </section></>;
}
