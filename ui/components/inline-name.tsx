import { useEffect, useRef, useState } from 'react';

export function InlineName({ value, label, onFinish }: { value: string; label: string; onFinish: (value?: string) => void }) {
  const [draft, setDraft] = useState(value);
  const input = useRef<HTMLInputElement>(null);
  const done = useRef(false);

  useEffect(() => {
    let focused = 0;
    const frame = requestAnimationFrame(() => {
      focused = requestAnimationFrame(() => { input.current?.focus(); input.current?.select(); });
    });
    return () => { cancelAnimationFrame(frame); cancelAnimationFrame(focused); };
  }, []);

  function finish(save: boolean) {
    if (done.current) return;
    done.current = true;
    const value = draft.trim();
    onFinish(save && value ? value : undefined);
  }

  return <input ref={input} className="inline-name" aria-label={label} value={draft} maxLength={100}
    onChange={event => setDraft(event.currentTarget.value)}
    onBlur={() => finish(true)}
    onKeyDown={event => {
      if (event.nativeEvent.isComposing || (event.key !== 'Enter' && event.key !== 'Escape')) return;
      event.preventDefault();
      event.stopPropagation();
      finish(event.key === 'Enter');
    }} />;
}
