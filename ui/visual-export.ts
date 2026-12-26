import { chartData, diagramGraph, type DiagramCard, type ChartCard, type NumericAxis, type VisualCard } from './chat-cards';

// Standalone SVGs cannot resolve CSS variables from the chat.
const lightSeries = ['#315f9d', '#08788b', '#ac5522', '#875286', '#367347', '#646982'];
const darkSeries = ['#91baf0', '#5fc3d1', '#ed9c69', '#e79cdd', '#87cc9e', '#adb5d9'];
const dashes = ['', '6 3', '2 3', '9 3 2 3', '12 4', '3 2 3 6'];
const number = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 2 });

function formatAxis(value: number) {
  const magnitude = Math.abs(value);
  return magnitude >= 1e15 || (magnitude > 0 && magnitude < 1e-3) ? value.toExponential(1) : number.format(value);
}

function escape(text: string | number) {
  return String(text).replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char]!));
}

function label(text: string, x: number, y: number, size = 14, options = '') {
  return `<text x="${x}" y="${y}" font-size="${size}" ${options}>${escape(text)}</text>`;
}

function wrap(text: string, width: number) {
  const count = Math.max(12, Math.floor(width / 8));
  const result: string[] = [];
  let rest = Array.from(text);
  while (rest.length > count) {
    const space = rest.slice(0, count + 1).lastIndexOf(' ');
    const end = space > 0 ? space : count;
    result.push(rest.slice(0, end).join(''));
    rest = Array.from(rest.slice(end).join('').trimStart());
  }
  if (rest.length) result.push(rest.join(''));
  return result;
}

export type Snapshot = { width: number; height: number; svg: string };

function svg(title: string, width: number, height: number, body: string, dark = false, transparent = false): Snapshot {
  return { width, height, svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img"><title>${escape(title)}</title>${transparent ? '' : `<rect width="100%" height="100%" rx="12" fill="${dark ? '#1d1d21' : '#fff'}"/>`}<g fill="${dark ? '#eef2f6' : '#1c2736'}" font-family="system-ui, sans-serif" style="font-variant-numeric:tabular-nums">${body}</g></svg>` };
}

function numericScale(axis: NumericAxis | undefined, lower: number, upper: number, dataLow: number, dataHigh: number) {
  const log = axis?.scale === 'log';
  const transform = log ? Math.log10 : (value: number) => value;
  const inverse = log ? (value: number) => Math.pow(10, value) : (value: number) => value;
  let min = axis?.min != null ? transform(axis.min) : log ? Math.floor(transform(dataLow)) : lower;
  let max = axis?.max != null ? transform(axis.max) : log ? Math.ceil(transform(dataHigh)) : upper;
  if (max <= min && (log || axis)) {
    const span = log ? 1 : Math.abs(min) * .1 || 1;
    if (axis?.max != null) min = max - span;
    else max = min + span;
  }
  const whole = Math.floor(max) - Math.ceil(min) + 1;
  const slots = log && whole >= 2 && whole <= 7
    ? Array.from({ length: whole }, (_, index) => Math.ceil(min) + index)
    : Array.from({ length: min === max ? 1 : 5 }, (_, index) => min + (max - min) * index / 4);
  return {
    low: inverse(min), high: inverse(max),
    ticks: slots.map(inverse),
    position: (value: number) => min === max ? .5 : (transform(value) - min) / (max - min),
  };
}

export function plot(card: ChartCard, width: number, enabled: number[], selected: number | null, withTitle = false, dark = false) {
  const height = withTitle ? 342 : 246;
  const series = enabled.map(index => ({
    index, points: card.series[index].values.map((y, i) => ({ x: card.series[index].x_values?.[i] ?? i, y })),
  }));
  const candles = card.style === 'candlestick' ? card.candles ?? [] : [];
  const labels = candles.length ? candles.map(candle => candle.label) : card.labels;
  const points = series.flatMap(item => item.points);
  const ys = candles.length ? candles.flatMap(candle => [candle.low, candle.high]) : points.map(point => point.y);
  if (card.style === 'bar') ys.push(0);
  const high = Math.max(...ys);
  const low = Math.min(...ys);
  const pad = (high - low) * 0.06 || Math.abs(high) * 0.1 || 1;
  let min = card.style === 'bar' && low === 0 ? 0 : low - pad;
  let max = high + pad;
  let ticks = Array.from({ length: 5 }, (_, i) => min + (max - min) * i / 4);
  if (candles.length) {
    const target = (max - min) / 4;
    const magnitude = 10 ** Math.floor(Math.log10(target));
    const step = ([1, 2, 2.5, 5, 10].find(value => value >= target / magnitude) ?? 10) * magnitude;
    if (Number.isFinite(step) && step > 0) {
      const first = Math.floor(min / step);
      const last = Math.ceil(max / step);
      min = first * step;
      max = last * step;
      ticks = Array.from({ length: last - first + 1 }, (_, i) => (first + i) * step);
    }
  }
  const ysScale = numericScale(card.y_axis, min, max, low, high);
  if (card.y_axis) ticks = ysScale.ticks;
  const xs = points.map(point => point.x);
  const xMin = Math.min(...xs);
  const xMax = Math.max(...xs);
  const left = 57, right = width - 18, top = withTitle ? 72 : 17, bottom = height - (withTitle ? 89 : 39);
  const slot = (right - left) / (labels?.length ?? 1);
  const xsScale = numericScale(card.x_axis, xMin, xMax, xMin, xMax);
  const x = (n: number) => labels ? left + slot * (n + 0.5)
    : left + 5 + (right - left - 10) * xsScale.position(n);
  const y = (n: number) => bottom - (bottom - top) * ysScale.position(n);
  const line = (x1: number, y1: number, x2: number, y2: number, stroke: string) =>
    `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${stroke}"/>`;
  const axisText = dark ? '#bac4d0' : '#596575';
  const content: string[] = [];
  if (withTitle) {
    wrap(card.title, width - 36).slice(0, 2).forEach((text, i) => content.push(label(text, 18, 30 + i * 19, 17, 'font-weight="700"')));
    if (card.y_label) content.push(label(card.y_label, left, top - 8, 11));
    if (card.x_label) content.push(label(card.x_label, (left + right) / 2, bottom + 45, 11, 'text-anchor="middle"'));
  }
  for (const tick of ticks) {
    content.push(line(left, y(tick), right, y(tick), dark ? '#3d444e' : '#e3e8ee'), label(formatAxis(tick), left - 7, y(tick) + 4, 11, `text-anchor="end" fill="${axisText}"`));
  }
  const numericLabels = card.x_axis ? xsScale.ticks : xMin === xMax ? [xMin] : [xMin, xMax];
  const categories = labels ?? numericLabels.map(formatAxis);
  const every = Math.ceil(categories.length / Math.max(2, Math.floor((right - left) / 67)));
  for (const [index, category] of categories.entries()) {
    if (index % every) continue;
    const at = x(labels ? index : numericLabels[index]);
    const chars = Array.from(category);
    const visible = chars.length > 10 ? chars.slice(0, 9).join('') + '…' : category;
    content.push(label(visible, Math.max(28, Math.min(width - 28, at)), bottom + 20, 11, `text-anchor="middle" fill="${axisText}"`));
  }
  const limited = card.x_axis?.min != null || card.x_axis?.max != null || card.y_axis?.min != null || card.y_axis?.max != null;
  if (limited) content.push(`<defs><clipPath id="plot-region"><rect x="${left}" y="${top}" width="${right - left}" height="${bottom - top}"/></clipPath></defs><g clip-path="url(#plot-region)">`);
  const legend: string[] = [];
  if (selected !== null && labels?.[selected]) {
    const at = x(selected);
    if (candles.length) {
      const close = y(candles[selected].close);
      content.push(`<path d="M${at},${top}V${bottom} M${left},${close}H${right}" fill="none" stroke="${axisText}" stroke-opacity=".55" stroke-dasharray="3 4"/>`);
    } else content.push(`<rect x="${at - slot / 2}" y="${top - 4}" width="${slot}" height="${bottom - top + 8}" fill="${dark ? '#2b394b' : '#e4eef9'}" opacity=".8"/>`);
  }
  for (const [index, candle] of candles.entries()) {
    const ink = candle.close >= candle.open ? (dark ? '#68d7b1' : '#167a5b') : (dark ? '#ff899c' : '#b83251');
    const center = x(index);
    const bar = Math.min(20, slot * .58);
    content.push(line(center, y(candle.high), center, y(candle.low), ink));
    content.push(`<rect x="${center - bar / 2}" y="${Math.min(y(candle.open), y(candle.close))}" width="${bar}" height="${Math.max(1.5, Math.abs(y(candle.open) - y(candle.close)))}" rx="2" fill="${candle.close < candle.open ? ink : 'none'}" stroke="${ink}" stroke-width="1.5"/>`);
  }
  for (const [{ index, points }, order] of series.map((item, index) => [item, index] as const)) {
    const color = (dark ? darkSeries : lightSeries)[index];
    if (card.style === 'line') {
      const pairs = points.map(point => `${x(point.x)},${y(point.y)}`).join(' ');
      content.push(`<polyline points="${pairs}" fill="none" stroke="${color}" stroke-width="2.25" stroke-linecap="round" stroke-linejoin="round" stroke-dasharray="${dashes[index]}"/>`);
    }
    for (const [pointIndex, point] of points.entries()) {
      if (card.style === 'bar') {
        const bar = slot * 0.76 / series.length;
        const baseline = y(Math.max(ysScale.low, Math.min(ysScale.high, 0)));
        content.push(`<rect x="${x(point.x) + bar * (order - series.length / 2)}" y="${Math.min(y(point.y), baseline)}" width="${Math.max(1, bar - 1)}" height="${Math.abs(y(point.y) - baseline)}" rx="${Math.min(4, bar / 5)}" fill="${color}"/>`);
      } else {
        const radius = selected === pointIndex ? 5 : card.style === 'line' ? 2.8 : 4;
        content.push(`<circle cx="${x(point.x)}" cy="${y(point.y)}" r="${radius}" fill="${color}" stroke="${dark ? '#1d1d21' : '#fff'}" stroke-width="1.2"/>`);
      }
    }
    if (withTitle) {
      const cell = (width - 36) / Math.min(3, series.length);
      const xLabel = 18 + cell * (order % 3);
      const yLabel = height - 23 + Math.floor(order / 3) * 15;
      const name = wrap(card.series[index].name, cell - 14)[0] ?? '';
      legend.push(`<circle cx="${xLabel + 4}" cy="${yLabel - 4}" r="3" fill="${color}"/>`, label(name, xLabel + 12, yLabel, 11));
    }
  }
  if (limited) content.push('</g>');
  return svg(card.title, width, height, content.concat(legend).join(''), dark, candles.length > 0 && !withTitle);
}

export function visualSnapshot(card: Exclude<VisualCard, DiagramCard>, active: number, enabled?: number[], dark = false) {
  if (card.kind === 'chart') {
    return plot(card, 740, enabled ?? card.series.map((_, index) => index), active < 0 ? null : active, true, dark);
  }
  if (card.kind === 'interactive' && card.control === 'choices') {
    const perRow = Math.min(3, card.states.length);
    const cell = 275, gap = 12;
    const width = cell * perRow + gap * (perRow + 1);
    let top = 72;
    const elements = wrap(card.title, width - 36).slice(0, 2).map((text, index) =>
      label(text, 18, 30 + index * 23, 21, 'font-weight="700"'));
    for (let start = 0; start < card.states.length; start += perRow) {
      const row = card.states.slice(start, start + perRow).map((state, index) => {
        const x = gap + index * (cell + gap);
        let cursor = top + 25;
        const text = (value: string, size: number, style = '') =>
          wrap(value, cell - 30).map(line => {
            const row = label(line, x + 13, cursor, size, style);
            cursor += size + 8;
            return row;
          }).join('');
        const content = text(state.label, 16, 'font-weight="650"') + (state.summary ? text(state.summary, 12) : '')
          + state.metrics.map(metric => text(metric.label, 11, 'fill="#66647b"') + text(metric.value, 16, 'font-weight="650"')).join('');
        return { x, content, height: cursor - top - 4, selected: start + index === active };
      });
      const height = Math.max(...row.map(item => item.height));
      for (const { x, content, selected } of row) {
        elements.push(`<rect x="${x}" y="${top}" width="${cell}" height="${height}" rx="9" stroke="${selected ? lightSeries[0] : '#e3e8ee'}" fill="${selected ? '#eef4fc' : '#fff'}"/>`, content);
      }
      top += height + gap;
    }
    return svg(card.title, width, top, elements.join(''));
  }
  const width = 660;
  let y = 30;
  const elements: string[] = [];
  const text = (value: string, x: number, size = 14, options = '') => {
    for (const row of wrap(value, width - x - 24)) {
      elements.push(label(row, x, y, size, options));
      y += size + 8;
    }
  };
  text(card.title, 24, 21, 'font-weight="700"');
  y += 14;
  const state = card.states[active] ?? card.states[0];
  text(`${card.control_label} · ${state.label}`, 24, 17, 'fill="#6450bd" font-weight="650"');
  if (state.summary) text(state.summary, 24);
  y += 9;
  for (const metric of state.metrics) {
    text(metric.label, 24, 12, 'fill="#66647b"');
    text(metric.value, 24, 21, 'font-weight="650"');
    y += 6;
  }
  return svg(card.title, width, y + 6, elements.join(''));
}

export function visualHtml(card: VisualCard, active: number, diagram?: Snapshot, enabled?: number[]) {
  if (card.kind === 'diagram') {
    if (!diagram) throw Error('Diagram layout is unavailable.');
    const graph = diagramGraph(card);
    const details = graph.nodes.filter(node => node.detail).map(node =>
      `<details><summary>${escape(node.label)}</summary><p>${escape(node.detail!)}</p></details>`).join('');
    return visualDocument(card.title, diagram.svg + details);
  }
  const states = card.kind === 'interactive' && card.control === 'slider' ? card.states : [];
  const controls = states.map((state, index) =>
    `<input type="radio" name="visual-state" id="s${index}"${index === Math.max(0, active) ? ' checked' : ''}><label for="s${index}">${escape(state.label)}</label>`).join('');
  const visibility = states.map((_, index) => `#s${index}:checked~#f${index}{display:block}`).join('');
  const figures = states.length
    ? states.map((_, index) => `<figure id="f${index}">${visualSnapshot(card, index).svg}</figure>`).join('')
    : visualSnapshot(card, active, enabled).svg;
  const data = card.kind === 'chart' ? chartData(card) : null;
  const table = data ? `<details><summary>Data</summary><table><thead><tr>${data[0].map(cell => `<th scope="col">${escape(cell)}</th>`).join('')}</tr></thead><tbody>${data[1].map(row => `<tr>${row.map(cell => `<td>${escape(cell)}</td>`).join('')}</tr>`).join('')}</tbody></table></details>` : '';
  return visualDocument(card.title, controls + figures + table, visibility);
}

function visualDocument(title: string, body: string, visibility = '') {
  return `<!doctype html><html><head><meta charset="utf-8"><meta name="agent-harness-inline-visual" content="1"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'"><title>${escape(title)}</title><style>body{font:16px system-ui;color:#24233a;margin:24px auto;padding:0 12px;max-width:760px}svg{display:block;width:100%;height:auto}figure{display:none;margin:12px 0}label{display:inline-block;margin:4px 14px 4px 3px}td,th{padding:7px;text-align:left;border-bottom:1px solid #e2e1ec}details{margin-top:12px}${visibility}</style></head><body><main aria-label="${escape(title)}">${body}</main></body></html>`;
}

export function visualImageUrl(image: Snapshot) {
  return 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(image.svg);
}

export function seriesInk(index: number) {
  return index === 0 ? 'var(--accent-strong)' : `var(--chart-${index + 1})`;
}
