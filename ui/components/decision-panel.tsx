import { ArrowRight, ChevronDown, Pencil } from 'lucide-react';
import { useId, useState, type KeyboardEvent } from 'react';
import type { AgentDecision } from '../desktop';
import { Button } from './arc/button/button';

export function DecisionPanel({ question, disabled, sending, onChoose, onWrite }: {
  question: AgentDecision; disabled: boolean; sending: boolean;
  onChoose: (choice: number | 'skip') => void; onWrite: () => void;
}) {
  const [expanded, setExpanded] = useState(true);
  const heading = useId();
  const choices = useId();

  function chooseByNumber(event: KeyboardEvent<HTMLElement>) {
    if (!expanded || disabled || event.repeat || event.nativeEvent.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const option = Number(event.key) - 1;
    if (!/^[1-4]$/.test(event.key) || option >= question.options.length) return;
    event.preventDefault();
    onChoose(option);
  }

  return <section className="composer-decision" aria-labelledby={heading} data-message-id={question.id} tabIndex={-1} onKeyDown={chooseByNumber}>
    <header className="composer-decision-heading">
      <h2 id={heading}>{question.prompt}</h2>
      <Button type="button" size="sm" variant="ghost" aria-expanded={expanded} aria-controls={choices}
        onClick={() => setExpanded(current => !current)}>
        {expanded ? 'Reply later' : 'Show options'}<ChevronDown size={14} aria-hidden="true" />
      </Button>
    </header>
    <div id={choices} hidden={!expanded}>
      <ol className="composer-decision-options">
        {question.options.map((option, index) => <li key={index}>
          <button type="button" className="composer-decision-option" aria-keyshortcuts={String(index + 1)}
            data-recommended={index === question.recommendation || undefined} disabled={disabled} onClick={() => onChoose(index)}>
            <kbd aria-hidden="true">{index + 1}</kbd>
            <span className="composer-decision-copy">
              <span className="composer-decision-label"><strong>{option.label}</strong>
                {index === question.recommendation && <span className="composer-decision-recommendation">Recommended</span>}
              </span>
              <small>{option.detail}</small>
            </span>
            <ArrowRight size={15} aria-hidden="true" />
          </button>
        </li>)}
      </ol>
      <footer className="composer-decision-actions">
        <Button type="button" size="sm" variant="ghost" onClick={onWrite} disabled={disabled}>
          <Pencil size={14} aria-hidden="true" />Write my own answer
        </Button>
        {question.can_skip && <Button type="button" size="sm" variant="ghost" disabled={disabled} onClick={() => onChoose('skip')}>
          Use a default
        </Button>}
        {sending && <span role="status">Sending answer…</span>}
      </footer>
    </div>
  </section>;
}
