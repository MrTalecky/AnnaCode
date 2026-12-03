import { chartData, diagramGraph, type DiagramCard, type ChartCard, type VisualCard } from './chat-cards';

const columns = ['#6445cc', '#08788b', '#a65322', '#875286', '#367347', '#5e6686'];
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

function svg(title: string, width: number, height: number, body: string, dark = false): Snapshot {
  return { width, height, svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="img"><title>${escape(title)}</title><rect width="100%" height="100%" rx="12" fill="${dark ? '#1d1d21' : '#fff'}"/><g fill="${dark ? '#dedce6' : '#24233a'}" font-family="system-ui, sans-serif">${body}</g></svg>` };
}

export function plot(card: ChartCard, width: number, enabled: number[], selected: number | null, withTitle = false, dark = false) {
  const height = withTitle ? 342 : 246;
  const series = enabled.map(index => ({
    index, points: card.series[index].values.map((y, i) => ({ x: card.series[index].x_values?.[i] ?? i, y })),
  }));
  const points = series.flatMap(item => item.points);
  const ys = points.map(point => point.y);
  if (card.style === 'bar') ys.push(0);
  const high = Math.max(...ys);
  const low = Math.min(...ys);
  const pad = (high - low) * 0.06 || Math.abs(high) * 0.1 || 1;
  const min = card.style === 'bar' && low === 0 ? 0 : low - pad;
  const max = high + pad;
  const xs = points.map(point => point.x);
  const xMin = Math.min(...xs);
  const xMax = Math.max(...xs);
  const left = 57, right = width - 18, top = withTitle ? 72 : 17, bottom = height - (withTitle ? 89 : 39);
  const slot = (right - left) / (card.labels?.length ?? 1);
  const x = (n: number) => card.labels ? left + slot * (n + 0.5)
    : xMin === xMax ? (left + right) / 2 : left + 5 + (right - left - 10) * (n - xMin) / (xMax - xMin);
  const y = (n: number) => bottom - (bottom - top) * (n - min) / (max - min);
  const line = (x1: number, y1: number, x2: number, y2: number, stroke: string) =>
    `<line x1="${x1}" y1="${y1}" x2="${x2}" y2="${y2}" stroke="${stroke}"/>`;
  const axisText = dark ? '#b7b3c7' : '#66647b';
  const content: string[] = [];
  if (withTitle) {
    wrap(card.title, width - 36).slice(0, 2).forEach((text, i) => content.push(label(text, 18, 30 + i * 19, 17, 'font-weight="700"')));
    if (card.y_label) content.push(label(card.y_label, left, top - 8, 11));
    if (card.x_label) content.push(label(card.x_label, (left + right) / 2, bottom + 45, 11, 'text-anchor="middle"'));
  }
  for (let i = 0; i < 5; i++) {
    const tick = min + (max - min) * i / 4;
    content.push(line(left, y(tick), right, y(tick), dark ? '#45434e' : '#e2e1ec'), label(formatAxis(tick), left - 7, y(tick) + 4, 11, `text-anchor="end" fill="${axisText}"`));
  }
  const categories = card.labels ?? (xMin === xMax ? [formatAxis(xMin)] : [formatAxis(xMin), formatAxis(xMax)]);
  const every = Math.ceil(categories.length / Math.max(2, Math.floor((right - left) / 67)));
  for (const [index, category] of categories.entries()) {
    if (index % every) continue;
    const at = x(card.labels ? index : index === 0 ? xMin : xMax);
    const chars = Array.from(category);
    const visible = chars.length > 10 ? chars.slice(0, 9).join('') + '…' : category;
    content.push(label(visible, Math.max(28, Math.min(width - 28, at)), bottom + 20, 11, `text-anchor="middle" fill="${axisText}"`));
  }
  if (selected !== null && card.labels?.[selected]) {
    const at = x(selected);
    content.push(`<rect x="${at - slot / 2}" y="${top - 4}" width="${slot}" height="${bottom - top + 8}" fill="${dark ? '#383049' : '#ebe5ff'}" opacity=".8"/>`);
  }
  for (const [{ index, points }, order] of series.map((item, index) => [item, index] as const)) {
    const color = columns[index];
    if (card.style === 'line') {
      const pairs = points.map(point => `${x(point.x)},${y(point.y)}`).join(' ');
      content.push(`<polyline points="${pairs}" fill="none" stroke="${color}" stroke-width="2.4" stroke-dasharray="${dashes[index]}"/>`);
    }
    for (const [pointIndex, point] of points.entries()) {
      if (card.style === 'bar') {
        const bar = slot * 0.76 / series.length;
        content.push(`<rect x="${x(point.x) + bar * (order - series.length / 2)}" y="${Math.min(y(point.y), y(0))}" width="${Math.max(1, bar - 1)}" height="${Math.abs(y(point.y) - y(0))}" rx="1" fill="${color}"/>`);
      } else {
        const radius = selected === pointIndex ? 5 : card.style === 'line' ? 2.8 : 4;
        content.push(`<circle cx="${x(point.x)}" cy="${y(point.y)}" r="${radius}" fill="${color}" stroke="#fff" stroke-width=".7"/>`);
      }
    }
    if (withTitle) {
      const cell = (width - 36) / Math.min(3, series.length);
      const xLabel = 18 + cell * (order % 3);
      const yLabel = height - 23 + Math.floor(order / 3) * 15;
      const name = wrap(card.series[index].name, cell - 14)[0] ?? '';
      content.push(`<circle cx="${xLabel + 4}" cy="${yLabel - 4}" r="3" fill="${color}"/>`, label(name, xLabel + 12, yLabel, 11));
    }
  }
  return svg(card.title, width, height, content.join(''), dark);
}

export function visualSnapshot(card: Exclude<VisualCard, DiagramCard>, active: number, enabled?: number[]) {
  if (card.kind === 'chart') {
    return plot(card, 740, enabled ?? card.series.map((_, index) => index), active < 0 ? null : active, true);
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
        elements.push(`<rect x="${x}" y="${top}" width="${cell}" height="${height}" rx="9" stroke="${selected ? '#6445cc' : '#e2e1ec'}" fill="${selected ? '#f5f2ff' : '#fff'}"/>`, content);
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

export function visualHtml(card: VisualCard, active: number, diagram?: Snapshot) {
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
    : visualSnapshot(card, active).svg;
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

export const visualSeriesColors = columns;
