import { useId } from 'react';
import { Bar, BarChart, CartesianGrid, ReferenceLine, ResponsiveContainer, Scatter, ScatterChart, Tooltip, XAxis, YAxis } from 'recharts';
import type { ChartCard } from '../chat-cards';
import { seriesInk } from '../visual-export';

const compact = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 2 });
const precise = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 12 });
const axis = { axisLine: false, tickLine: false, tickMargin: 8, tick: { fill: 'var(--text-secondary)', fontSize: 11 } };
const margin = { top: 16, right: 16, bottom: 4, left: 0 };
const tooltip = { contentStyle: { background: 'var(--surface-raised)', border: '1px solid var(--border)', borderRadius: 10 },
  labelStyle: { color: 'var(--foreground)' }, itemStyle: { color: 'var(--foreground)' } };
const symbols = ['circle', 'diamond', 'triangle', 'square', 'star', 'cross'] as const;

export default function VisualSeriesChart({ card, enabled, inspect }: {
  card: ChartCard; enabled: number[]; inspect: (index: number) => void;
}) {
  const gradientId = 'chart-' + useId().replace(/[^a-zA-Z0-9_-]/g, '-');
  const format = (value: unknown) => typeof value === 'number' ? precise.format(value) : String(value ?? '');
  const grid = <CartesianGrid vertical={false} stroke="var(--border)" strokeDasharray="2 4"/>;
  const tickFormatter = (value: number) => compact.format(value);

  return <div className="visual-series-chart">
    <ResponsiveContainer width="100%" height="100%" minWidth={0}>
      {card.style === 'scatter' ? <ScatterChart accessibilityLayer margin={margin}>
        {grid}
        <XAxis {...axis} type="number" dataKey="x" name={card.x_label ?? 'X'} domain={['auto', 'auto']} tickFormatter={tickFormatter}/>
        <YAxis {...axis} type="number" dataKey="y" name={card.y_label ?? 'Y'} domain={['auto', 'auto']} tickFormatter={tickFormatter} width="auto"/>
        <Tooltip {...tooltip} formatter={format} cursor={{ stroke: 'var(--border-strong)', strokeDasharray: '3 3' }}/>
        {enabled.map(index => {
          const series = card.series[index];
          return <Scatter key={index} name={series.name} fill={seriesInk(index)} shape={symbols[index]} isAnimationActive={false}
            data={series.values.map((y, point) => ({ x: series.x_values?.[point] ?? point, y, point }))}
            onClick={point => { if (typeof point.payload?.point === 'number') inspect(point.payload.point); }}/>;
        })}
      </ScatterChart> : <BarChart accessibilityLayer margin={margin} barGap={3}
        data={card.labels?.map((label, point) => ({ label, ...Object.fromEntries(card.series.map((series, index) => [`series${index}`, series.values[point]])) })) ?? []}
        onClick={({ activeTooltipIndex }) => {
          if (activeTooltipIndex != null && Number.isInteger(Number(activeTooltipIndex))) inspect(Number(activeTooltipIndex));
        }}>
        <defs>{card.series.map((_, index) => <linearGradient key={index} id={`${gradientId}-${index}`} x2="0" y2="1">
          <stop stopColor={`color-mix(in oklab, ${seriesInk(index)} 80%, white)`}/>
          <stop offset="1" stopColor={seriesInk(index)}/>
        </linearGradient>)}</defs>
        {grid}
        <XAxis {...axis} dataKey="label" minTickGap={22}/>
        <YAxis {...axis} domain={['auto', 'auto']} tickFormatter={tickFormatter} width="auto"/>
        <ReferenceLine y={0} ifOverflow="extendDomain" stroke="var(--border-strong)"/>
        <Tooltip {...tooltip} formatter={format} cursor={{ fill: 'var(--surface-muted)', fillOpacity: .45 }}/>
        {card.series.map((series, index) => <Bar key={index} dataKey={`series${index}`} name={series.name} fill={`url(#${gradientId}-${index})`} hide={!enabled.includes(index)}
          radius={3} maxBarSize={34} isAnimationActive={false}/>)}
      </BarChart>}
    </ResponsiveContainer>
  </div>;
}
