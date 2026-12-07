import { useId, useMemo, useState } from 'react';
import type { ChartCard, DashboardCard } from '../chat-cards';
import { Chart } from './visual-card';

const number = new Intl.NumberFormat(undefined, { maximumSignificantDigits: 10 });
const initialSelection = { active: -1, enabled: [0] };

function aggregate(rows: DashboardCard['rows'], metric: number, method: DashboardCard['metrics'][number]['aggregate']) {
  const total = rows.reduce((sum, row) => sum + row.values[metric], 0);
  return method === 'average' ? total / rows.length : total;
}

function DashboardPlot({ card }: { card: ChartCard }) {
  const [selection, select] = useState(initialSelection);
  return <section aria-label={card.title} className="dashboard-plot">
    <h4>{card.title}</h4>
    <Chart card={card} selection={selection} select={select}/>
  </section>;
}

export function DashboardView({ card }: { card: DashboardCard }) {
  const titleId = useId();
  const [filters, setFilters] = useState<Record<number, string>>({});
  const russian = /[А-Яа-яЁё]/u.test(card.title);
  const choices = useMemo(() => card.dimensions.map((_, dimension) =>
    [...new Set(card.rows.map(row => row.labels[dimension]))]), [card]);
  const rows = card.rows.filter(row => row.labels.every((label, dimension) =>
    filters[dimension] === undefined || filters[dimension] === label));
  const hasFilters = Object.keys(filters).length > 0;
  const filterKey = JSON.stringify(card.dimensions.map((_, index) => filters[index] ?? null));

  return <article className="message agent chat-card visual-card dashboard" data-card="dashboard" aria-labelledby={titleId}>
    <header className="visual-card-head"><h3 id={titleId}>{card.title}</h3></header>
    <div className="dashboard-filters" role="group" aria-label={russian ? 'Общие фильтры' : 'Shared filters'}>
      {card.dimensions.map((dimension, index) => <div key={dimension} className="dashboard-filter">
        <label htmlFor={`${titleId}-filter-${index}`}>{dimension}</label>
        <select id={`${titleId}-filter-${index}`} value={choices[index].indexOf(filters[index])} onChange={event => {
          const selected = choices[index][Number(event.currentTarget.value)];
          setFilters(previous => {
            const next = { ...previous };
            if (selected === undefined) delete next[index];
            else next[index] = selected;
            return next;
          });
        }}>
          <option value="-1">{russian ? 'Все' : 'All'}</option>
          {choices[index].map((choice, position) => <option key={choice} value={position}>{choice}</option>)}
        </select>
      </div>)}
      <button type="button" disabled={!hasFilters} onClick={() => setFilters({})}>{russian ? 'Сбросить фильтры' : 'Reset filters'}</button>
    </div>
    <p className="dashboard-count" role="status">{russian ? 'Строк' : 'Rows'} {rows.length} / {card.rows.length}</p>
    <dl className="dashboard-metrics">
      {card.metrics.map((metric, index) => <div key={index}>
        <dt>{metric.label}</dt>
        <dd>{rows.length ? number.format(aggregate(rows, index, metric.aggregate)) : '—'}
          {rows.length > 0 && metric.unit && <small>{metric.unit}</small>}
        </dd>
        <small>{metric.aggregate === 'sum' ? (russian ? 'Сумма' : 'Sum') : (russian ? 'Среднее по строкам' : 'Mean of rows')}</small>
      </div>)}
    </dl>
    <div className="dashboard-plots">
      {rows.length ? card.charts.map((chart, index) => {
        const metric = card.metrics[chart.metric];
        const groups = new Map<string, DashboardCard['rows']>();
        for (const row of rows) {
          const label = row.labels[chart.dimension];
          const group = groups.get(label);
          if (group) group.push(row);
          else groups.set(label, [row]);
        }
        const labels = choices[chart.dimension].filter(label => groups.has(label));
        return <DashboardPlot key={`${index}:${filterKey}`} card={{
          kind: 'chart', title: chart.title,
          style: labels.length === 1 ? 'bar' : chart.style,
          x_label: card.dimensions[chart.dimension], y_label: metric.unit ?? metric.label,
          labels, series: [{ name: metric.label, x_values: null,
            values: labels.map(label => aggregate(groups.get(label)!, chart.metric, metric.aggregate)) }],
        }}/>;
      }) : <p>{russian ? 'По выбранным фильтрам данных нет.' : 'No data matches these filters.'}</p>}
    </div>
  </article>;
}
