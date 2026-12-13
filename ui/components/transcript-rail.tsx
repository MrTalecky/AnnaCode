import { flushSync } from 'react-dom';
import { useEffect, useMemo, useState, type RefObject } from 'react';
import type { Entry } from '../sessions';
import { useWorkspaceReducedMotion } from '../workspace-motion';
import LineSidebar from './react-bits/LineSidebar/LineSidebar';

export function TranscriptRail({ entries, transcript }: { entries: Entry[]; transcript: RefObject<HTMLDivElement | null> }) {
  const reduced = useWorkspaceReducedMotion();
  const messages = useMemo(() => {
    const prompts = entries.filter(entry => entry.kind === 'user');
    const count = Math.min(20, prompts.length);
    return Array.from({ length: count }, (_, index) => {
      const entry = prompts[Math.round(index * (prompts.length - 1) / Math.max(1, count - 1))];
      return { id: entry.id, label: entry.text.replace(/\s+/gu, ' ').trim().slice(0, 180) || 'Attached files' };
    });
  }, [entries]);
  const [scrolling, setScrolling] = useState(false);
  useEffect(() => {
    const element = transcript.current;
    if (!element) return;
    let timer: number | undefined;
    let previous = element.scrollTop;
    function onScroll() {
      if (!element || element.scrollTop === previous) return;
      previous = element.scrollTop;
      setScrolling(true);
      window.clearTimeout(timer);
      timer = window.setTimeout(() => setScrolling(false), 850);
    }
    element.addEventListener('scroll', onScroll, { passive: true });
    return () => {
      element.removeEventListener('scroll', onScroll);
      window.clearTimeout(timer);
    };
  }, [transcript, messages.length >= 2]);
  if (messages.length < 2) return null;
  return <LineSidebar className={scrolling ? 'transcript-rail is-scrolling' : 'transcript-rail'} items={messages.map(item => item.label)}
    showIndex={false} showMarker scaleTick={!reduced} maxShift={0} markerLength={7} markerGap={0}
    markerColor="var(--text-secondary)" accentColor="var(--accent-strong)" itemGap={2}
    onItemClick={index => {
      const root = transcript.current;
      if (!root?.querySelector(`[data-message-id="${CSS.escape(messages[index].id)}"]`)) {
        flushSync(() => root?.dispatchEvent(new Event('reveal-history')));
      }
      const target = transcript.current?.querySelector<HTMLElement>(`[data-message-id="${CSS.escape(messages[index].id)}"]`);
      target?.scrollIntoView({ block: 'center', behavior: reduced ? 'instant' : 'smooth' });
    }}/>;
}
