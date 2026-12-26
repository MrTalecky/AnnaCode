import { ChartAxesForm, type ChartAxes } from './chart-axes';
import { lazy, Suspense, useEffect, useId, useLayoutEffect, useRef, useState, type CSSProperties } from 'react';
import { Copy, Download, Maximize, MessageSquare } from 'lucide-react';
import * as Menu from '@radix-ui/react-dropdown-menu';
import { chartData, diagramGraph, type ChartCard, type DiagramCard, type VisualCard } from '../chat-cards';
import { copyVisualImage, exportVisual, type Artifact } from '../desktop';
import { plot, seriesInk, visualHtml, visualImageUrl, visualSnapshot } from '../visual-export';
import { layoutDiagram, type DiagramLayout } from '../diagram-layout';
import { diagramSnapshot } from '../diagram-svg';
import { DiagramView, useDiagramTheme } from './diagram-view';
import { LineChart } from './arc/line-chart/line-chart';
import { Slider } from './arc/slider/slider';
import { CardDataTable } from './card-data-table';
import { BarChart } from './arc/bar-chart/bar-chart';
import { Button } from './arc/button/button';
import { Dialog, DialogContent, DialogTrigger } from './arc/dialog/dialog';

const VisualSeriesChart = lazy(() => import('./visual-series-chart'));

type VisualSelection = { active: number; enabled: number[] };

export function Chart({ card, selection, select }: {
  card: ChartCard; selection: VisualSelection; select: (next: VisualSelection) => void;
}) {
  const panel = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(640);
  const { active, enabled } = selection;
  const dark = useDiagramTheme(true);
  const candles = card.style === 'candlestick' ? card.candles ?? [] : [];
  const labels = candles.length ? candles.map(candle => candle.label) : card.labels;
  const pointCount = labels?.length ?? Math.max(...enabled.map(index => card.series[index].values.length));
  const selected = Math.min(active, pointCount - 1);
  const customAxes = card.x_axis || card.y_axis;
  const arcBars = !customAxes && card.style === 'bar' && card.series.length === 1 && card.labels?.length === card.series[0].values.length &&
      pointCount > 0 && pointCount <= 48 && card.series[0].values.every(value => Number.isSafeInteger(value) && value >= 0);
  const arcLines = !customAxes && card.style === 'line' && labels && labels.length >= 2 &&
    card.series.every(series => series.values.length === labels.length);
  // The responsive chart components measure themselves. Only SVG plots need a pixel width.
  const measurePlot = candles.length > 0 || !!customAxes || (!arcLines && card.style === 'line');
  useLayoutEffect(() => {
    const node = panel.current;
    if (!node || !measurePlot) return;
    const measure = (value: number) => setWidth(Math.max(280, Math.round(value)));
    measure(node.getBoundingClientRect().width);
    const observer = new ResizeObserver(([entry]) => measure(entry.contentRect.width));
    observer.observe(node);
    return () => observer.disconnect();
  }, [measurePlot]);
  if (candles.length) {
    const index = Math.max(0, selected);
    const candle = candles[index];
    const fields = (['open', 'high', 'low', 'close'] as const).map(field => ({
      label: field.toUpperCase(),
      value: candle[field].toLocaleString(undefined, { maximumSignificantDigits: 12 }),
    }));
    const move = candle.close > candle.open ? 'up' : candle.close < candle.open ? 'down' : 'flat';
    const inspect = (next: number) => {
      const active = Math.max(0, Math.min(candles.length - 1, next));
      if (active !== selection.active) select({ ...selection, active });
    };
    const inspectAt = (clientX: number, image: HTMLImageElement) => {
      const bounds = image.getBoundingClientRect();
      const x = (clientX - bounds.left) * width / bounds.width;
      inspect(Math.floor((x - 57) / (width - 75) * candles.length));
    };
    return <div ref={panel} className="visual-chart">
      <div className="visual-chart-stage candle-stage">
        <div className="visual-value candle-values">
          <strong>{candle.label}</strong>
          {fields.map(({ label, value }) => <span key={label} data-field={label} data-move={move}>
            <small>{label} · </small><b>{value}</b>
          </span>)}
          {card.y_label && <span className="candle-unit">{card.y_label}</span>}
        </div>
        <div className="candle-inspector" role="slider" aria-label="Inspect point" tabIndex={0}
          aria-valuemin={1} aria-valuemax={candles.length} aria-valuenow={index + 1}
          aria-valuetext={[candle.label, ...fields.map(({ label, value }) => `${label} ${value}`)].join(', ')}
          onKeyDown={event => {
            const steps: Record<string, number> = {
              ArrowLeft: index - 1, ArrowDown: index - 1, ArrowRight: index + 1, ArrowUp: index + 1,
              Home: 0, End: candles.length - 1,
            };
            const next = steps[event.key];
            if (typeof next !== 'number') return;
            event.preventDefault();
            inspect(next);
          }}>
          <img className="visual-plot" src={visualImageUrl(plot(card, width, enabled, index, false, dark))}
            alt="" draggable={false}
            onPointerMove={event => { if (event.pointerType === 'mouse') inspectAt(event.clientX, event.currentTarget); }}
            onClick={event => inspectAt(event.clientX, event.currentTarget)}/>
        </div>
        {card.x_label && <div className="visual-axis-unit chart-x-label">{card.x_label}</div>}
      </div>
      <details className="chart-values"><summary>Data</summary>
        <CardDataTable data={chartData(card)} label="Chart data"/>
      </details>
    </div>;
  }
  return <div ref={panel} className="visual-chart">
    {card.y_label && <div className="visual-axis-unit">{card.y_label}</div>}
    <div className="visual-chart-stage">
    {arcBars
      ? <BarChart label={card.series[0].name} onInspect={active => select({ ...selection, active })} formatValue={value => value.toLocaleString(undefined, { maximumFractionDigits: 3 })}
          period={card.x_label ?? card.title} averageLabel="Average"
          categoryLabel={card.x_label ?? 'Category'} valueLabel={card.y_label ?? 'Value'} data={card.series[0].values.map((value, i) => ({
            key: String(i), value, label: card.labels![i], axisLabel: card.labels![i],
          }))}/>
      : arcLines ? <LineChart label={card.title} curve="linear" legend={false}
          categoryLabel={card.x_label ?? 'Point'} inspectedIndex={selected < 0 ? null : selected}
          onActiveChange={index => { if (index !== null && index !== active) select({ ...selection, active: index }); }}
          series={card.series.map((series, index) => ({ key: String(index), label: series.name, color: seriesInk(index) }))}
          hiddenSeries={card.series.flatMap((_, index) => enabled.includes(index) ? [] : [String(index)])}
          data={labels.map((label, index) => ({ key: String(index), label, axisLabel: label,
            values: Object.fromEntries(card.series.map((series, key) => [String(key), series.values[index]])) }))}/>
      : !customAxes && (card.style === 'scatter' || card.style === 'bar') ? <Suspense fallback={<div className="visual-series-chart" aria-busy="true"/>}>
        <VisualSeriesChart card={card} enabled={enabled} inspect={active => select({ ...selection, active })}/>
      </Suspense>
      : <img className="visual-plot" src={visualImageUrl(plot(card, width, enabled, selected < 0 ? null : selected, false, dark))}
      alt={`${card.title} · ${card.style} chart`}
      onClick={labels ? event => {
        const { left, width } = event.currentTarget.getBoundingClientRect();
        const fraction = (event.clientX - left - 57) / Math.max(1, width - 75);
        select({ ...selection, active: Math.max(0, Math.min(pointCount - 1, Math.floor(fraction * pointCount))) });
      } : undefined} />}
    {card.x_label && <div className="visual-axis-unit chart-x-label">{card.x_label}</div>}
    </div>
    <div className="visual-chart-controls">
      {!arcBars && pointCount > 1 && <Slider className="point-inspector" label="Inspect point" min={0} max={pointCount - 1}
        value={Math.max(0, selected)} format={index => labels?.[index] ?? String(index + 1)} showValue={false}
        onValueChange={active => select({ ...selection, active })}/>}
      {selected >= 0 && <output className="visual-value">
        {labels && <strong>{labels[selected]}</strong>}
        {enabled.map(index => {
          const series = card.series[index];
          return series.values[selected] === undefined ? null : <span key={index}>
            {series.name} · {series.x_values ? `${series.x_values[selected]}, ` : ''}{series.values[selected]}
          </span>;
        })}
      </output>}
    </div>
    {card.series.length > 1 && <div className="visual-series" role="group" aria-label="Chart series">
      {card.series.map((series, index) => <button key={index} type="button" aria-pressed={enabled.includes(index)}
        disabled={enabled.length === 1 && enabled[0] === index}
        onClick={() => select({ ...selection, enabled: enabled.includes(index) ? enabled.filter(item => item !== index) : [...enabled, index].sort((a, b) => a - b) })}
        style={{ '--series-color': seriesInk(index) } as CSSProperties}>{series.name}</button>)}
    </div>}
    <details className="chart-values"><summary>Data</summary>
      <CardDataTable data={chartData(card)} label="Chart data"/>
    </details>
  </div>;
}

function VisualBody({ card, selection, select }: {
  card: Exclude<VisualCard, DiagramCard>; selection: VisualSelection; select: (next: VisualSelection) => void;
}) {
  const { active } = selection;
  if (card.kind === 'chart') return <Chart card={card} selection={selection} select={select} />;
  const slider = card.control === 'slider';
  const selected = Math.max(0, active);
  return <>
    {slider && card.states.length > 1 && <Slider label={card.control_label} value={selected} max={card.states.length - 1}
      format={index => card.states[index].label} onValueChange={active => select({ ...selection, active })}/>}
    <div className="visual-options" data-slider={slider || undefined}>
      {card.states.map((state, index) => slider && index !== selected ? null :
        <section key={index} className="visual-option" data-selected={active === index || undefined}>
          {slider && <h4>{state.label}</h4>}
          {!slider && <button type="button" aria-pressed={active === index}
            onClick={() => select({ ...selection, active: index })}>{state.label}</button>}
          {state.summary && <p>{state.summary}</p>}
          <dl>{state.metrics.map(({ label, value }, i) => <div key={i}><dt>{label}</dt><dd>{value}</dd></div>)}</dl>
        </section>)}
    </div>
  </>;
}

function DiagramLoading({ card }: { card: DiagramCard }) {
  const messages = 'nodes' in card ? card.loading_messages : undefined;
  const count = messages?.length ?? 0;
  const [index, setIndex] = useState(0);
  useEffect(() => {
    if (count < 2) return;
    const interval = window.setInterval(() => setIndex(value => (value + 1) % count), 2500);
    return () => window.clearInterval(interval);
  }, [count]);
  const defaultMessage = /[А-Яа-яЁё]/u.test(card.title) ? 'Строим схему…' : 'Laying out the diagram…';
  return <p className="diagram-inspector-hint" role="status">{messages?.[index] ?? defaultMessage}</p>;
}

type VisualActions = {
  onFollowUp?: (text: string) => void;
  onSave?: (title: string, html: string) => Promise<Artifact>;
};

export function VisualCardView({ card: originalCard, onFollowUp, onSave }: { card: VisualCard } & VisualActions) {
  const [axes, setAxes] = useState<ChartAxes>();
  const card = originalCard.kind === 'chart' && axes ? { ...originalCard, ...axes } : originalCard;
  const titleId = useId();
  const [selection, select] = useState<VisualSelection>(() => ({ active: (card.kind === 'interactive' && card.control === 'slider') || (card.kind === 'chart' && card.style === 'candlestick') ? 0 : -1,
    enabled: card.kind === 'chart' ? card.series.map((_, i) => i) : [] }));
  const [expanded, setExpanded] = useState(false);
  const [status, setStatus] = useState('');
  const [busy, setBusy] = useState(false);
  const { active, enabled } = selection;

  const [diagram, setDiagram] = useState<{ card: DiagramCard; layout?: DiagramLayout; vertical?: boolean; error?: string }>();
  const article = useRef<HTMLElement>(null);
  const [diagramDirection, setDiagramDirection] = useState<'right' | 'down'>();
  const [selectedNode, selectNode] = useState<string | null>(null);
  const dark = useDiagramTheme(true);
  const currentDiagram = diagram?.card === card ? diagram : undefined;
  const layout = currentDiagram?.layout;
  useEffect(() => {
    if (card.kind !== 'diagram') return;
    let active = true;
    const graph = diagramGraph(card);
    const direction = diagramDirection ?? graph.direction;
    const availableWidth = article.current?.clientWidth;
    void layoutDiagram({ ...graph, direction }).then(async layout => {
      const needsVertical = !diagramDirection && direction !== 'down' && availableWidth &&
        graph.nodes.length > 4 && !graph.nodes.some(node => node.kind === 'group') &&
        layout.width > layout.height * 2 && availableWidth / layout.width < .58;
      if (needsVertical) {
        const vertical = await layoutDiagram({ ...graph, direction: 'down' });
        if (active) setDiagram({ card, layout: vertical, vertical: true });
      } else if (active) setDiagram({ card, layout, vertical: direction === 'down' });
    }).catch(
      () => { if (active) setDiagram({ card, error: 'Could not lay out this diagram.' }); },
    );
    return () => { active = false; };
  }, [card, diagramDirection]);

  function snapshot() {
    if (card.kind !== 'diagram') return visualSnapshot(card, active, enabled, dark);
    if (!layout) throw Error('Diagram layout is unavailable.');
    return diagramSnapshot(layout, selectedNode, dark);
  }
  const html = () => visualHtml(card, active, card.kind === 'diagram' ? snapshot() : undefined, enabled);
  const unavailable = busy || (card.kind === 'diagram' && !layout);
  async function perform(action: () => Promise<string>) {
    setBusy(true);
    setStatus('');
    try { setStatus(await action()); }
    catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }
  async function copy() {
    const rendered = snapshot();
    const image = new Image();
    image.src = visualImageUrl(rendered);
    await image.decode();
    const canvas = document.createElement('canvas');
    const density = Math.min(2, 2048 / rendered.width, 4096 / rendered.height);
    canvas.width = Math.round(rendered.width * density);
    canvas.height = Math.round(rendered.height * density);
    const context = canvas.getContext('2d');
    if (!context) throw Error('Image copying is unavailable.');
    context.drawImage(image, 0, 0, canvas.width, canvas.height);
    await copyVisualImage(canvas.width, canvas.height, context.getImageData(0, 0, canvas.width, canvas.height).data);
    return 'Image copied';
  }
  function followUp() {
    const node = layout?.nodes.find(item => item.id === selectedNode);
    const detail = card.kind === 'diagram' ? [node?.label, node?.detail].filter(Boolean).join(' · ')
      : card.kind === 'interactive' ? (() => {
        const state = card.states[active];
        return state && `${card.control_label} = ${state.label}. ${state.metrics.map(metric => `${metric.label} = ${metric.value}`).join(', ')}`;
      })()
      : card.style === 'candlestick' && card.candles?.[active] ? (() => {
        const { label, open, high, low, close } = card.candles[active];
        return `${label}: O ${open}, H ${high}, L ${low}, C ${close}`;
      })()
      : active < 0 ? enabled.map(index => card.series[index].name).join(', ')
        : [card.labels?.[active], ...enabled.map(index => {
          const series = card.series[index];
          return series.values[active] === undefined ? '' : `${series.name} = ${series.x_values ? `(${series.x_values[active]}, ${series.values[active]})` : series.values[active]}`;
        })].filter(Boolean).join(' · ');
    const ru = /[А-Яа-яЁё]/u.test(card.title);
    const prompt = ru ? `Давай разберём визуал «${card.title}».` : `Let's look closer at “${card.title}”.`;
    setExpanded(false);
    onFollowUp?.(detail ? prompt + '\n' + detail : prompt);
  }
  const actions = (canExpand: boolean) => <div className="visual-actions">
    {onFollowUp && <Button variant="ghost" size="sm" type="button" title="Follow up on visual" aria-label="Follow up on visual" onClick={followUp}><MessageSquare size={15} /></Button>}
    <Button variant="ghost" size="sm" type="button" title="Copy as image" aria-label="Copy as image" disabled={unavailable}
      onClick={() => void perform(copy)}><Copy size={15} /></Button>
    <Menu.Root><Menu.Trigger asChild><Button variant="ghost" size="sm" type="button" title="Save or download" aria-label="Save or download" disabled={unavailable}><Download size={15} /></Button></Menu.Trigger>
      <Menu.Portal><Menu.Content align="end" sideOffset={5} className="chat-context visual-menu">
        <Menu.Item className="chat-context-item" onSelect={() => void perform(async () => await exportVisual(card.title, 'svg', snapshot().svg) ? 'SVG saved' : '')}>Download SVG</Menu.Item>
        <Menu.Item className="chat-context-item" onSelect={() => void perform(async () => await exportVisual(card.title, 'html', html()) ? 'HTML saved' : '')}>Download HTML</Menu.Item>
        {onSave && <Menu.Item className="chat-context-item" onSelect={() => void perform(async () => {
          await onSave(card.title, html());
          setExpanded(false);
          return 'Artifact saved';
        })}>Save as artifact</Menu.Item>}
      </Menu.Content></Menu.Portal>
    </Menu.Root>
    {canExpand && <DialogTrigger asChild><Button variant="ghost" size="sm" type="button" title="Expand visual" aria-label="Expand visual"><Maximize size={15} /></Button></DialogTrigger>}
  </div>;
  const content = card.kind === 'diagram'
    ? layout ? <DiagramView layout={layout} selected={selectedNode} select={selectNode} dark={dark}
      vertical={Boolean(currentDiagram?.vertical)}
      toggleDirection={() => setDiagramDirection(currentDiagram?.vertical ? 'right' : 'down')} />
      : currentDiagram?.error ? <p className="diagram-inspector-hint" role="status">{currentDiagram.error}</p>
        : <DiagramLoading card={card} />
    : <>
        <VisualBody card={card} selection={selection} select={select} />
        {card.kind === 'chart' && <ChartAxesForm key={JSON.stringify([card.x_axis, card.y_axis])} card={card} apply={setAxes}/>}
      </>;
  return <Dialog open={expanded} onOpenChange={setExpanded}>
    <article ref={article} className="message agent chat-card visual-card" data-card={card.kind} aria-labelledby={titleId}>
      <header className="visual-card-head"><h3 id={titleId}>{card.title}</h3>{actions(true)}</header>
      {content}
      {!expanded && status && <p className="visual-status" role="status">{status}</p>}
    </article>
    <DialogContent title={card.title} className="visual-dialog" aria-describedby={undefined}>
      <div className="visual-expanded" data-card={card.kind}>
        {actions(false)}
        {content}
        {expanded && status && <p className="visual-status" role="status">{status}</p>}
      </div>
    </DialogContent>
  </Dialog>;
}
