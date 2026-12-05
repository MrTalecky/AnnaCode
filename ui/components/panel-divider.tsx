import { useLayoutEffect, useRef, useState } from 'react';

export function PanelDivider({ side }: { side: 'left' | 'right' }) {
  const ref = useRef<HTMLDivElement>(null);
  const grabOffset = useRef(0);
  const key = 'annacode/panel/' + side;
  const property = side === 'left' ? '--chosen-sidebar' : '--chosen-panel';
  const min = side === 'left' ? 168 : 260;
  const max = side === 'left' ? 480 : 960;
  const [width, setWidth] = useState(() => Number(localStorage.getItem(key)) || 0);
  useLayoutEffect(() => {
    if (width) ref.current?.parentElement?.style.setProperty(property, width + 'px');
  }, [width, property]);
  function set(value: number) {
    const next = Math.min(max, Math.max(min, Math.round(value)));
    setWidth(next); localStorage.setItem(key, String(next));
  }
  return <div ref={ref} role="separator" aria-orientation="vertical" aria-label={side === 'left' ? 'Sidebar width' : 'Workspace panel width'}
    tabIndex={0} className={'panel-divider ' + side} aria-valuemin={min} aria-valuemax={max} aria-valuenow={width || (side === 'left' ? 250 : 400)}
    onPointerDown={e => {
      if (e.button !== 0) return;
      e.preventDefault();
      grabOffset.current = e.clientX - (e.currentTarget.getBoundingClientRect().left + 3);
      e.currentTarget.setPointerCapture(e.pointerId);
    }}
    onPointerMove={e => {
      if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
      const x = e.clientX - grabOffset.current;
      set(side === 'left' ? x : window.innerWidth - x);
    }}
    onKeyDown={e => { if (!['ArrowLeft','ArrowRight'].includes(e.key)) return; e.preventDefault(); const x = ref.current!.getBoundingClientRect().left + 3;
      set((side === 'left' ? x : window.innerWidth-x) + ((e.key === 'ArrowRight') === (side === 'left') ? 16 : -16)); }}/>;
}
