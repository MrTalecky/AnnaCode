import type { DiagramEdge, DiagramNode } from './chat-cards';
import { textWidth, wrapDiagramText, type DiagramLayout, type PositionedNode } from './diagram-layout';
import type { Snapshot } from './visual-export';

const colors = {
  light: {
    canvas: '#fafbfc', grid: '#dfe3e9', group: '#f1f4f8', groupLine: '#d2dbe4',
    ink: '#1c2736', secondary: '#536170', edge: '#75869a', white: '#ffffff',
    process: '#315f9d', decision: '#aa5a1b', data: '#08788b', device: '#59658c', terminal: '#26704f',
    signal: '#32629f', power: '#a44a27', neutral: '#39659a', ground: '#387957', feedback: '#8160ac',
  },
  dark: {
    canvas: '#1b1c20', grid: '#393c43', group: '#23252b', groupLine: '#40434b',
    ink: '#f1f4f8', secondary: '#bac4d0', edge: '#95a5b8', white: '#25272d',
    process: '#91baf0', decision: '#efb36c', data: '#5fc3d1', device: '#adb5d9', terminal: '#87cc9e',
    signal: '#92b8ed', power: '#eea36c', neutral: '#8ebbef', ground: '#7ec79b', feedback: '#b8a0ed',
  },
};

type Palette = typeof colors.light;
const point = (value: number) => Number(value.toFixed(2));
const xml = (value: string) => value.replace(/[&<>"']/g, char => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[char] ?? char));

function text(label: string, x: number, y: number, size: number, fill: string, weight = 450, anchor = 'start') {
  return `<text x="${point(x)}" y="${point(y)}" fill="${fill}" font-size="${size}" font-weight="${weight}" text-anchor="${anchor}">${xml(label)}</text>`;
}

function accent(node: DiagramNode, palette: Palette) {
  switch (node.kind) {
    case 'data': return palette.data;
    case 'device': return palette.device;
    case 'decision': return palette.decision;
    case 'terminal': return palette.terminal;
    default: return palette.process;
  }
}

function edgeAccent(edge: DiagramEdge, palette: Palette) {
  switch (edge.kind) {
    case 'signal': return palette.signal;
    case 'feedback': return palette.feedback;
    case 'power': return palette.power;
    case 'neutral': return palette.neutral;
    case 'ground': return palette.ground;
    default: return palette.edge;
  }
}

function blend(background: string, accent: string, opacity: number) {
  const values = [1, 3, 5].map(start => {
    const from = parseInt(background.slice(start, start + 2), 16);
    const to = parseInt(accent.slice(start, start + 2), 16);
    return Math.round(from + (to - from) * opacity).toString(16).padStart(2, '0');
  });
  return '#' + values.join('');
}

function diagramNode(node: PositionedNode, palette: Palette, active: boolean, muted: boolean, interactive: boolean, gradientId: string) {
  const x = point(node.x), y = point(node.y), w = point(node.width), h = point(node.height);
  const a = accent(node, palette);
  const color = blend(palette.groupLine, a, active ? 1 : node.kind === 'group' ? .06 : .42);
  const role = node.kind === 'data' || node.kind === 'device' || node.kind === 'decision' || node.kind === 'terminal' ? node.kind : 'process';
  const surface = `url(#${gradientId}-${role}${active ? '-active' : ''})`;
  const strokeWidth = active ? 2 : 1;
  const interactiveAttributes = interactive
    ? ` data-node="${xml(node.id)}" tabindex="0" role="button" aria-pressed="${active}" aria-label="${xml(node.label)}"`
    : '';
  let body: string;
  if (node.kind === 'group') {
    const groupLabel = wrapDiagramText(node.label, Math.max(w - 26, 72)).slice(0, 2);
    body = `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="14" fill="${palette.group}" stroke="${color}" stroke-width="${strokeWidth}"/>`;
    body += groupLabel.map((label, index) => text(label, x + 13, y + 22 + index * 15, 13, palette.ink, 620)).join('');
  } else if (node.kind === 'junction') {
    body = `<circle cx="${x + w / 2}" cy="${y + h / 2}" r="5" fill="${a}" stroke="${palette.canvas}" stroke-width="1.5"/>`;
    body += `<rect x="${x}" y="${y}" width="${w}" height="${h}" fill="transparent"/>`;
  } else {
    const decision = node.kind === 'decision';
    const radius = node.kind === 'terminal' ? h / 2 : 10;
    body = decision
      ? `<polygon points="${x + 14},${y} ${x + w - 14},${y} ${x + w},${y + h / 2} ${x + w - 14},${y + h} ${x + 14},${y + h} ${x},${y + h / 2}" fill="${surface}" stroke="${color}" stroke-width="${strokeWidth}"/>`
      : `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="${radius}" fill="${surface}" stroke="${color}" stroke-width="${strokeWidth}"/>`;
    const labels = wrapDiagramText(node.label, w - (decision ? 50 : 34));
    const subtitle = node.subtitle ? wrapDiagramText(node.subtitle, w - (decision ? 50 : 34)) : [];
    const gap = subtitle.length ? 3 : 0;
    const baseline = y + (h - labels.length * 17 - subtitle.length * 15 - gap) / 2 + 13;
    const centered = decision || node.kind === 'terminal';
    if (!centered) {
      body += `<rect x="${x + 7}" y="${point(baseline - 10)}" width="3" height="10" rx="1.5" fill="${a}"/>`;
    }
    const labelX = centered ? x + w / 2 : x + 17;
    const anchor = centered ? 'middle' : 'start';
    body += labels.map((label, index) => text(label, labelX, baseline + index * 17, 14, palette.ink, 600, anchor)).join('');
    body += subtitle.map((label, index) => text(label, labelX, baseline + labels.length * 17 + gap + index * 15, 12, palette.secondary, 420, anchor)).join('');
  }
  return `<g${interactiveAttributes} opacity="${muted ? '.85' : '1'}"><title>${xml(node.label)}</title>${body}</g>`;
}

// Round only orthogonal elbows. Keep ELK endpoints and the final arrow tangent intact.
function connector(points: DiagramLayout['edges'][number]['paths'][number]['points']) {
  return points.map(({ x, y }, i) => {
    const prev = points[i - 1], next = points[i + 1];
    if (!prev) return `M${point(x)} ${point(y)}`;
    if (next && ((prev.x === x && next.y === y) || (prev.y === y && next.x === x))) {
      const r = Math.min(7, Math.hypot(prev.x - x, prev.y - y) / 2, Math.hypot(next.x - x, next.y - y) / 2);
      const toward = (p: typeof prev) => `${point(x + r * Math.sign(p.x - x))} ${point(y + r * Math.sign(p.y - y))}`;
      if (r > 0) return `L${toward(prev)}Q${point(x)} ${point(y)} ${toward(next)}`;
    }
    return `L${point(x)} ${point(y)}`;
  }).join('');
}

function diagramEdge(edge: DiagramLayout['edges'][number], palette: Palette, active: boolean, muted: boolean) {
  const primary = edge.primary === true;
  const color = (active || primary) && (!edge.kind || edge.kind === 'flow') ? palette.process : edgeAccent(edge, palette);
  const dashed = edge.kind === 'feedback' || edge.kind === 'signal';
  const directed = edge.kind !== 'link' && edge.kind !== 'power' && edge.kind !== 'neutral' && edge.kind !== 'ground';
  const opacity = muted ? '.65' : '1';
  const paths = edge.paths.map(({ points: path, endsAtTarget }) => {
    const d = connector(path);
    const glow = active ? `<path d="${d}" fill="none" stroke="${color}" stroke-width="7" stroke-opacity=".14" stroke-linecap="round" stroke-linejoin="round"/>` : '';
    const line = glow + `<path d="${d}" fill="none" stroke="${color}" stroke-width="${active ? 2.5 : primary ? 2 : 1.5}" stroke-linejoin="round" stroke-linecap="round"${dashed ? ' stroke-dasharray="5 4"' : ''}/>`;
    if (!directed || !endsAtTarget) return line;
    const end = path.at(-1)!;
    const prev = path.findLast(p => p.x !== end.x || p.y !== end.y);
    if (!prev) return line;
    const length = Math.hypot(end.x - prev.x, end.y - prev.y);
    const dx = (end.x - prev.x) / length, dy = (end.y - prev.y) / length;
    const x = end.x - dx * 8, y = end.y - dy * 8;
    const tip = `${point(end.x)},${point(end.y)} ${point(x - dy * 3.8)},${point(y + dx * 3.8)} ${point(x + dy * 3.8)},${point(y - dx * 3.8)}`;
    return line + `<polygon points="${tip}" fill="${color}"/>`;
  }).join('');
  if (!edge.label || !edge.labelAt) return `<g opacity="${opacity}">${paths}</g>`;
  const width = textWidth(edge.label) + 10;
  const at = edge.labelAt;
  return `<g opacity="${opacity}">${paths}<rect x="${point(at.x - width / 2)}" y="${point(at.y - 13)}" width="${width}" height="19" rx="6" fill="${palette.white}" stroke="${palette.groupLine}"/>${text(edge.label, at.x, at.y, 11, palette.secondary, 590, 'middle')}</g>`;
}

export function diagramSnapshot(layout: DiagramLayout, selected: string | null, dark = false, instanceId?: string): Snapshot {
  const interactive = instanceId !== undefined;
  const gradientId = 'diagram-' + (instanceId ?? 'export').replace(/[^a-zA-Z0-9_-]/g, '-');
  const palette = dark ? colors.dark : colors.light;
  const { width, height } = layout;
  const gradients = (['process', 'data', 'device', 'decision', 'terminal'] as const).flatMap(role =>
    [false, true].map(active => {
      const color = palette[role];
      return `<linearGradient id="${gradientId}-${role}${active ? '-active' : ''}" x2="1" y2="1" gradientUnits="objectBoundingBox"><stop stop-color="${blend(palette.white, color, active ? .22 : .08)}"/><stop offset="1" stop-color="${blend(palette.white, color, active ? .12 : .02)}"/></linearGradient>`;
    })).join('');
  const focus = new Set<string>();
  if (selected) {
    focus.add(selected);
    for (const node of layout.nodes) {
      let parent = node.parent;
      while (parent) {
        if (parent === selected) { focus.add(node.id); break; }
        parent = layout.nodes.find(candidate => candidate.id === parent)?.parent;
      }
    }
  }
  const visible = new Set(focus);
  for (const edge of layout.edges) {
    if (focus.has(edge.from)) visible.add(edge.to);
    if (focus.has(edge.to)) visible.add(edge.from);
  }
  const groups = layout.nodes.filter(node => node.kind === 'group').map(node => diagramNode(node, palette, node.id === selected, false, interactive, gradientId)).join('');
  const connections = layout.edges.map(edge => {
    const related = focus.has(edge.from) || focus.has(edge.to);
    return diagramEdge(edge, palette, related, !!selected && !related);
  }).join('');
  const components = layout.nodes.filter(node => node.kind !== 'group').map(node =>
    diagramNode(node, palette, node.id === selected, !!selected && !visible.has(node.id), interactive, gradientId)).join('');
  return {
    width, height,
    svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${height}" viewBox="0 0 ${width} ${height}" role="${interactive ? 'group' : 'img'}" aria-label="${xml(layout.title)}">
      <title>${xml(layout.title)}</title>
      <rect width="${width}" height="${height}" rx="12" fill="${interactive ? 'transparent' : palette.canvas}"/>
      <defs>${gradients}${interactive ? '' : `<pattern id="${gradientId}-grid" width="16" height="16" patternUnits="userSpaceOnUse"><circle cx="8" cy="8" r=".75" fill="${palette.grid}"/></pattern>`}</defs>
      ${interactive ? '' : `<rect width="${width}" height="${height}" rx="12" fill="url(#${gradientId}-grid)"/>`}
      <g font-family="system-ui, sans-serif">${groups}${connections}${components}</g></svg>`,
  };
}
