import { useState } from 'react';
import type { ChartCard, NumericAxis } from '../chat-cards';

export type ChartAxes = Pick<ChartCard, 'x_axis' | 'y_axis'>;

export function ChartAxesForm({ card, apply }: { card: ChartCard; apply: (axes: ChartAxes) => void }) {
  const [error, setError] = useState('');
  const axes = card.style === 'scatter' ? ['x_axis', 'y_axis'] as const : ['y_axis'] as const;
  const ru = /[А-Яа-яЁё]/u.test(card.title);
  const field = (axis: typeof axes[number]) => {
    const current = card[axis];
    return <fieldset key={axis}>
      <legend>{axis === 'x_axis' ? 'X' : 'Y'}</legend>
      {card.style !== 'bar' && <label>{ru ? 'Шкала' : 'Scale'}
        <select name={axis + '-scale'} defaultValue={current?.scale ?? 'linear'}>
          <option value="linear">{ru ? 'Линейная' : 'Linear'}</option><option value="log">{ru ? 'Логарифмическая' : 'Logarithmic'}</option>
        </select>
      </label>}
      <label>{ru ? 'Минимум' : 'Minimum'}<input type="number" step="any" name={axis + '-min'} defaultValue={current?.min ?? ''}/></label>
      <label>{ru ? 'Максимум' : 'Maximum'}<input type="number" step="any" name={axis + '-max'} defaultValue={current?.max ?? ''}/></label>
    </fieldset>;
  };
  return <details className="chart-axes">
    <summary>{ru ? 'Настроить оси' : 'Axis settings'}</summary>
    <form onSubmit={event => {
      event.preventDefault();
      const form = new FormData(event.currentTarget);
      const settings: ChartAxes = {};
      for (const axis of axes) {
        const bound = (which: 'min' | 'max') => {
          const value = form.get(`${axis}-${which}`);
          return value ? Number(value) : undefined;
        };
        const min = bound('min');
        const max = bound('max');
        const scale: NumericAxis['scale'] = form.get(axis + '-scale') === 'log' ? 'log' : 'linear';
        const values = axis === 'x_axis' ? card.series.flatMap(series => series.x_values ?? [])
          : [...card.series.flatMap(series => series.values), ...(card.candles ?? []).map(candle => candle.low)];
        if ((min !== undefined && !Number.isFinite(min)) || (max !== undefined && !Number.isFinite(max))
          || (min !== undefined && max !== undefined && min >= max)
          || (scale === 'log' && (values.some(value => value <= 0) || (min ?? 1) <= 0 || (max ?? 1) <= 0))) {
          setError(ru ? 'Минимум должен быть меньше максимума. Для логарифмической шкалы нужны положительные значения.'
            : 'Minimum must be below maximum. A logarithmic scale requires positive values.');
          return;
        }
        settings[axis] = scale === 'linear' && min === undefined && max === undefined ? undefined : { min, max, scale };
      }
      setError('');
      apply(settings);
    }}>
      {axes.map(field)}
      <div className="chart-axes-actions">
        <button type="submit">{ru ? 'Применить' : 'Apply'}</button>
        <button type="button" onClick={event => {
          event.currentTarget.form?.reset();
          setError('');
          apply({ x_axis: undefined, y_axis: undefined });
        }}>{ru ? 'Автоматические оси' : 'Automatic axes'}</button>
      </div>
      {error && <p role="alert">{error}</p>}
    </form>
  </details>;
}
