import { useLayoutEffect, useRef } from 'react';

const layers = ['reply-ink-soft', 'reply-ink-settling'] as const;
const phases = [36, 92] as const;
const visibleTail = 144;

export const supportsStreamInk = typeof Highlight !== 'undefined' && !!globalThis.CSS?.highlights;

type Burst = { start: number; end: number; time: number };

export function useStreamInk(text: string, streaming: boolean) {
  const ref = useRef<HTMLDivElement>(null);
  const state = useRef<{ text: string; bursts: Burst[] }>({ text: '', bursts: [] });

  useLayoutEffect(() => {
    const root = ref.current;
    if (!streaming || !root || !supportsStreamInk
      || matchMedia('(prefers-reduced-motion: reduce)').matches || document.documentElement.dataset.motion === 'reduced') {
      state.current = { text: '', bursts: [] };
      return;
    }

    const nodes: { node: Text; start: number; end: number }[] = [];
    let rendered = '';
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
      acceptNode: node => node.parentElement?.closest('pre, code, table, button, .message-link-error')
        ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
    });
    for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
      const start = rendered.length;
      rendered += node.data;
      if (rendered.length > start) nodes.push({ node, start, end: rendered.length });
    }

    const previous = state.current;
    let shared = 0;
    while (shared < previous.text.length && shared < rendered.length && previous.text[shared] === rendered[shared]) shared++;
    const time = performance.now();
    const bursts = previous.bursts.flatMap(burst => burst.start < shared && time - burst.time < phases[1]
      ? [{ ...burst, end: Math.min(shared, burst.end) }] : []);
    if (rendered.length > shared) bursts.push({ start: Math.max(shared, rendered.length - visibleTail), end: rendered.length, time });
    state.current = { text: rendered, bursts };

    let timer: number | undefined;
    const painted: { ink: Highlight; range: Range }[] = [];
    function clearInk() {
      for (const { ink, range } of painted) ink.delete(range);
      painted.length = 0;
    }

    function paint() {
      clearInk();
      const now = performance.now();
      let next = Infinity;
      for (const burst of bursts) {
        const elapsed = now - burst.time;
        if (elapsed >= phases[1]) continue;
        const stage = elapsed < phases[0] ? 0 : 1;
        next = Math.min(next, phases[stage] - elapsed);
        const key = layers[stage];
        let ink = CSS.highlights.get(key);
        if (!ink) {
          ink = new Highlight();
          CSS.highlights.set(key, ink);
        }
        for (const { node, start, end } of nodes) {
          if (start >= burst.end || end <= burst.start) continue;
          const range = document.createRange();
          range.setStart(node, Math.max(0, burst.start - start));
          range.setEnd(node, Math.min(end, burst.end) - start);
          ink.add(range);
          painted.push({ ink, range });
        }
      }
      if (next < Infinity) timer = window.setTimeout(paint, Math.max(1, next));
    }
    paint();
    return () => { window.clearTimeout(timer); clearInk(); };
  }, [text, streaming]);

  return ref;
}
