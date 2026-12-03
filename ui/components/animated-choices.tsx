import { LayoutGroup, motion } from 'motion/react';
import { useId, type ReactNode } from 'react';
import { motionTokens } from './arc/lib/motion-tokens';

type Choice<T extends string> = { value: T; label: string; icon?: ReactNode; hint?: string };

export function AnimatedChoices<T extends string>({ choices, value, label, className = '', onChange }: {
  choices: readonly Choice<T>[];
  value: T;
  label: string;
  className?: string;
  onChange: (value: T, trigger: HTMLButtonElement) => void;
}) {
  const id = useId();
  return <LayoutGroup id={id}>
    <div className={`animated-choices ${className}`} role="group" aria-label={label}>
      {choices.map(choice => <button type="button" key={choice.value} aria-label={choice.label} title={choice.hint ?? choice.label}
        aria-pressed={choice.value === value} onClick={event => onChange(choice.value, event.currentTarget)}>
        {choice.value === value && <motion.span layoutId="selection" className="choice-highlight" transition={motionTokens.spring.morph} aria-hidden="true" />}
        <span className="choice-label">{choice.icon ?? choice.label}</span>
      </button>)}
    </div>
  </LayoutGroup>;
}
