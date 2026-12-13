import { useLayoutEffect, useRef, useState } from 'react';

const panels = {
  left: { label: 'Sidebar width', property: '--chosen-sidebar', min: 168, max: 480, initial: 250 },
  right: { label: 'Workspace panel width', property: '--chosen-panel', min: 260, max: 960, initial: 400 },
  'design-home': { label: 'Design dashboard width', property: '--design-width', min: 300, max: 600, initial: 340 },
  design: { label: 'Design chat width', property: '--design-width', min: 300, max: 760, initial: 340 },
};

export function PanelDivider({ side }: { side: keyof typeof panels }) {
  const ref = useRef<HTMLDivElement>(null);
  const grabOffset = useRef(0);
  const key = 'annacode/panel/' + side;
  const { property, min, max, initial, label } = panels[side];
  const nested = side === 'design' || side === 'design-home';
  const [width, setWidth] = useState(() => Number(localStorage.getItem(key)) || 0);
  const [bounds, setBounds] = useState({ max, current: initial });

  useLayoutEffect(() => {
    const parent = ref.current?.parentElement;
    if (!parent || !nested) return;
    const pane = parent.querySelector(':scope > aside')!;
    const measure = () => {
      const current = Math.round(pane.getBoundingClientRect().width);
      const limit = Math.max(min, Math.min(max, parent.clientWidth - 400));
      setBounds({ max: limit, current });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(parent);
    observer.observe(pane);
    return () => observer.disconnect();
  }, [nested, min, max]);

  useLayoutEffect(() => {
    const style = ref.current?.parentElement?.style;
    if (width) style?.setProperty(property, width + 'px');
    else if (nested) style?.removeProperty(property);
  }, [width, property, nested]);

  function set(value: number) {
    const next = Math.min(bounds.max, Math.max(min, Math.round(value)));
    setWidth(next);
    localStorage.setItem(key, String(next));
  }
  function sizeAt(element: HTMLElement, x: number) {
    const container = element.parentElement!.getBoundingClientRect();
    if (side === 'right' && element.parentElement?.dataset.middle && getComputedStyle(element).position === 'relative') {
      const dock = element.parentElement.querySelector(':scope > .workspace-dock')!.getBoundingClientRect();
      const session = element.parentElement.querySelector(':scope > .session-layout')!.getBoundingClientRect();
      const share = (session.right - dock.right) / (session.width - dock.width);
      return dock.width + (x - center(element)) / Math.max(.3, share);
    }
    return side === 'right' ? container.right - x : x - container.left;
  }
  function center(element: HTMLElement) {
    const rect = element.getBoundingClientRect();
    return rect.left + rect.width / 2;
  }
  return <div ref={ref} role="separator" aria-orientation="vertical" aria-label={label}
    tabIndex={0} className={'panel-divider ' + side} aria-valuemin={min} aria-valuemax={bounds.max}
    aria-valuenow={nested ? bounds.current : width || initial}
    title={nested ? 'Drag to resize · Double-click to reset' : undefined}
    onDoubleClick={nested ? () => { localStorage.removeItem(key); setWidth(0); } : undefined}
    onPointerDown={e => {
      if (e.button !== 0) return;
      e.preventDefault();
      grabOffset.current = e.clientX - center(e.currentTarget);
      e.currentTarget.setPointerCapture(e.pointerId);
    }}
    onPointerMove={e => {
      if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
      set(sizeAt(e.currentTarget, e.clientX - grabOffset.current));
    }}
    onKeyDown={e => {
      if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(e.key)) return;
      e.preventDefault();
      if (e.key === 'Home') return set(min);
      if (e.key === 'End') return set(bounds.max);
      set(sizeAt(e.currentTarget, center(e.currentTarget) + (e.key === 'ArrowRight' ? 16 : -16)));
    }}/>;
}
