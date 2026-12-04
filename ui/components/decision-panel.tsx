import { Radio } from '@base-ui/react/radio';
import { RadioGroup } from '@base-ui/react/radio-group';
import { ArrowRight, ChevronDown, Pencil } from 'lucide-react';
import { useId, useState, type KeyboardEvent } from 'react';
import type { AgentDecision } from '../desktop';
import { Badge } from './arc/badge/badge';
import { Button } from './arc/button/button';

export function DecisionPanel({ question, disabled, sending, onChoose, onWrite }: {
  question: AgentDecision; disabled: boolean; sending: boolean;
  onChoose: (choice: number | 'skip') => void; onWrite: () => void;
}) {
  const [expanded, setExpanded] = useState(true);
  const [selected, setSelected] = useState<number | null>(null);
  const heading = useId();
  const choices = useId();

  function chooseByNumber(event: KeyboardEvent<HTMLElement>) {
    if (!expanded || disabled || event.repeat || event.nativeEvent.isComposing || event.altKey || event.shiftKey) return;
    if (event.key === 'Enter' && (event.ctrlKey || event.metaKey) && selected !== null) {
      event.preventDefault();
      onChoose(selected);
      return;
    }
    if (event.ctrlKey || event.metaKey) return;
    const option = Number(event.key) - 1;
    if (!/^[1-4]$/.test(event.key) || option >= question.options.length) return;
    event.preventDefault();
    setSelected(option);
  }

  return <section className="composer-decision" aria-labelledby={heading} data-message-id={question.id} tabIndex={-1} onKeyDown={chooseByNumber}>
    <header className="composer-decision-heading">
      <h2 id={heading}>{question.prompt}</h2>
      <Button type="button" size="sm" variant="ghost" aria-label={expanded ? 'Reply later' : 'Show options'} title={expanded ? 'Reply later' : 'Show options'}
        aria-expanded={expanded} aria-controls={choices}
        onClick={() => setExpanded(current => !current)}>
        <span className="composer-decision-toggle-label">{expanded ? 'Reply later' : 'Show options'}</span><ChevronDown size={14} aria-hidden="true" />
      </Button>
    </header>
    <div id={choices} hidden={!expanded}>
      <RadioGroup className="composer-decision-options" aria-labelledby={heading} disabled={disabled}
        value={selected} onValueChange={setSelected}>
        {question.options.map((option, index) => {
          const label = `${choices}-option-${index}`;
          const recommended = index === question.recommendation;
          return <Radio.Root key={index} value={index} className="composer-decision-option"
            aria-labelledby={recommended ? `${label} ${label}-badge` : label}
            aria-describedby={option.detail ? `${label}-detail` : undefined} aria-keyshortcuts={String(index + 1)}>
            <span className="composer-decision-label">
              <span id={label}>{option.label}</span>
              {recommended && <Badge id={`${label}-badge`} size="sm">Recommended</Badge>}
              {option.detail && <span className="composer-decision-detail" id={`${label}-detail`}>{option.detail}</span>}
            </span>
            <kbd aria-hidden="true">{index + 1}</kbd>
            <span className="composer-decision-radio" aria-hidden="true"><Radio.Indicator /></span>
          </Radio.Root>;
        })}
      </RadioGroup>
      <footer className="composer-decision-actions">
        <Button type="button" size="sm" variant="ghost" onClick={onWrite} disabled={disabled}>
          <Pencil size={14} aria-hidden="true" />Write my own answer
        </Button>
        {question.can_skip && <Button type="button" size="sm" variant="ghost" disabled={disabled} onClick={() => onChoose('skip')}>
          Use a default
        </Button>}
        <Button className="composer-decision-send" type="button" size="sm" loading={sending}
          disabled={disabled || selected === null} onClick={() => { if (selected !== null) onChoose(selected); }}>
          {sending ? 'Sending…' : 'Send choice'}<ArrowRight size={14} aria-hidden="true" />
        </Button>
      </footer>
    </div>
  </section>;
}
