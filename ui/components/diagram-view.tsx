import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type PointerEvent } from 'react';
import { LocateFixed, Minus, Plus } from 'lucide-react';
import type { DiagramLayout } from '../diagram-layout';
import { diagramSnapshot } from '../diagram-svg';
import { Button } from './arc/button/button';

export function useDiagramTheme(enabled: boolean) {
  const read = () => document.documentElement.dataset.theme === 'dark';
  const [dark, setDark] = useState(read);
  useEffect(() => {
    if (!enabled) return;
    setDark(read());
    const observer = new MutationObserver(() => setDark(read()));
    observer.observe(document.documentElement, { attributes: true, attributeFilter: ['data-theme'] });
    return () => observer.disconnect();
  }, [enabled]);
  return dark;
}

export function DiagramView({ layout, selected, select, dark }: {
  layout: DiagramLayout; selected: string | null; select: (id: string | null) => void; dark: boolean;
}) {
  const viewport = useRef<HTMLDivElement>(null);
  const content = useRef<HTMLDivElement>(null);
  const keyboardNode = useRef<string | null>(null);
  const drag = useRef<{ id: number; x: number; y: number; left: number; top: number } | null>(null);
  const [fit, setFit] = useState(1);
  const [zoom, setZoom] = useState(1);
  const { svg } = useMemo(() => diagramSnapshot(layout, selected, dark, true), [layout, selected, dark]);
  const node = layout.nodes.find(node => node.id === selected);
  const labels = new Map(layout.nodes.map(node => [node.id, node.label]));
  const connections = node ? layout.edges.filter(edge => edge.from === node.id || edge.to === node.id) : [];
  const children = node?.kind === 'group' ? layout.nodes.filter(child => child.parent === node.id) : [];

  useEffect(() => {
    const target = viewport.current;
    if (!target) return;
    const adjust = () => setFit(Math.min(1.12, Math.max(.37, target.clientWidth / layout.width)));
    adjust();
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(adjust);
    });
    observer.observe(target);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
    };
  }, [layout.width]);

  useLayoutEffect(() => {
    const id = keyboardNode.current;
    keyboardNode.current = null;
    if (id) content.current?.querySelector<SVGElement>(`[data-node="${CSS.escape(id)}"]`)?.focus({ preventScroll: true });
  }, [svg]);

  function pick(target: EventTarget | null) {
    const id = target instanceof Element ? target.closest<SVGElement>('[data-node]')?.dataset.node : undefined;
    if (id) select(id === selected ? null : id);
  }

  function keyboard(event: KeyboardEvent<HTMLDivElement>) {
    if (event.key === 'Enter' || event.key === ' ') {
      const target = event.target instanceof Element ? event.target.closest<SVGElement>('[data-node]') : null;
      if (!target?.dataset.node) return;
      keyboardNode.current = target.dataset.node;
      event.preventDefault();
      pick(event.target);
    }
    if (event.key === 'Escape' && selected) {
      event.stopPropagation();
      keyboardNode.current = selected;
      select(null);
    }
  }

  function beginDrag(event: PointerEvent<HTMLDivElement>) {
    const target = viewport.current;
    if (!target || event.button !== 0 || event.pointerType === 'touch' ||
      (event.target instanceof Element && event.target.closest('[data-node]')) ||
      (target.scrollWidth <= target.clientWidth && target.scrollHeight <= target.clientHeight)) return;
    drag.current = { id: event.pointerId, x: event.clientX, y: event.clientY, left: target.scrollLeft, top: target.scrollTop };
    target.setPointerCapture(event.pointerId);
  }
  function pan(event: PointerEvent<HTMLDivElement>) {
    const start = drag.current;
    if (start?.id !== event.pointerId) return;
    event.currentTarget.scrollTo(start.left + start.x - event.clientX, start.top + start.y - event.clientY);
  }
  function endDrag(event: PointerEvent<HTMLDivElement>) {
    if (drag.current?.id === event.pointerId) drag.current = null;
  }

  const scale = fit * zoom;
  return <section className="diagram-editor" aria-label="Interactive diagram">
    <div className="diagram-canvas-tools" role="group" aria-label="Diagram zoom">
      <Button variant="ghost" size="sm" type="button" aria-label="Zoom out" disabled={zoom <= .65}
        onClick={() => setZoom(value => Math.max(.65, value / 1.25))}><Minus size={15} /></Button>
      <Button variant="ghost" size="sm" type="button" aria-label="Fit diagram" onClick={() => {
        setZoom(1);
        viewport.current?.scrollTo(0, 0);
      }}><LocateFixed size={15} /><span>{Math.round(scale * 100)}%</span></Button>
      <Button variant="ghost" size="sm" type="button" aria-label="Zoom in" disabled={zoom >= 3}
        onClick={() => setZoom(value => Math.min(3, value * 1.25))}><Plus size={15} /></Button>
    </div>
    <div ref={viewport} className="diagram-canvas-scroll" tabIndex={0} role="region" aria-label="Diagram canvas"
      onPointerDown={beginDrag} onPointerMove={pan} onPointerUp={endDrag} onPointerCancel={endDrag} onLostPointerCapture={endDrag}>
      <div ref={content} className="diagram-canvas-content" style={{ width: Math.round(layout.width * scale) }}
        onClick={event => pick(event.target)} onKeyDown={keyboard}
        dangerouslySetInnerHTML={{ __html: svg }} />
    </div>
    {node ? <div className="diagram-inspector" aria-live="polite">
      <strong>{node.label}</strong>
      {node.detail && <p>{node.detail}</p>}
      {children.length > 0 && <p>{children.map(child => child.label).join(' · ')}</p>}
      {connections.length > 0 && <ul aria-label="Connections">
        {connections.map((edge, index) => <li key={index}>
          {labels.get(edge.from)} <span aria-hidden="true">{edge.kind === 'link' || edge.kind === 'power' || edge.kind === 'neutral' || edge.kind === 'ground' ? '—' : '→'}</span> {labels.get(edge.to)}
          {edge.label && <span className="diagram-connection-label">{edge.label}</span>}
        </li>)}
      </ul>}
    </div> : <p className="diagram-inspector-hint">Select a node to inspect its connections.</p>}
  </section>;
}
