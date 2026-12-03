import type { ElkExtendedEdge, ElkNode } from 'elkjs/lib/elk-api';
import { diagramGraph, type DiagramCard, type DiagramEdge, type DiagramNode } from './chat-cards';

type Point = { x: number; y: number };
export type PositionedNode = DiagramNode & Point & { width: number; height: number };
type PositionedEdge = DiagramEdge & { paths: { points: Point[]; endsAtTarget: boolean }[]; labelAt?: Point };
export type DiagramLayout = { title: string; width: number; height: number; nodes: PositionedNode[]; edges: PositionedEdge[] };

function glyphWidth(char: string) {
  if (/\s/u.test(char)) return 3.9;
  return /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}]/u.test(char) ? 14 : 8;
}

export function textWidth(text: string) {
  return Array.from(text).reduce((sum, char) => sum + glyphWidth(char), 0);
}

export function wrapDiagramText(text: string, width: number) {
  let remaining = Array.from(text.trim());
  const lines: string[] = [];
  while (remaining.length) {
    let end = 0, used = 0, space = -1;
    while (end < remaining.length && (used + glyphWidth(remaining[end]) <= width || end === 0)) {
      if (/\s/u.test(remaining[end])) space = end;
      used += glyphWidth(remaining[end]);
      end++;
    }
    const cut = end < remaining.length && space > 0 ? space : end;
    const line = remaining.slice(0, cut).join('').trimEnd();
    if (line) lines.push(line);
    remaining = Array.from(remaining.slice(cut).join('').trimStart());
  }
  return lines;
}

function nodeSize(node: DiagramNode) {
  if (node.kind === 'junction') return { width: 18, height: 18 };
  const padding = node.kind === 'decision' ? 50 : 34;
  const width = Math.min(228, Math.max(130, Math.max(textWidth(node.label), textWidth(node.subtitle ?? '')) + padding));
  const rows = wrapDiagramText(node.label, width - padding).length;
  const sub = node.subtitle ? wrapDiagramText(node.subtitle, width - padding).length : 0;
  return { width, height: Math.max(node.kind === 'decision' ? 76 : 56, 27 + rows * 17 + sub * 15) };
}

const layouts = new WeakMap<DiagramCard, Promise<DiagramLayout>>();
let engine: Promise<InstanceType<typeof import('elkjs/lib/elk.bundled.js').default>> | undefined;

export function layoutDiagram(card: DiagramCard) {
  const cached = layouts.get(card);
  if (cached) return cached;
  const pending = computeDiagram(card).catch(error => {
    layouts.delete(card);
    throw error;
  });
  layouts.set(card, pending);
  return pending;
}

async function computeDiagram(card: DiagramCard): Promise<DiagramLayout> {
  const graph = diagramGraph(card);
  const model = new Map(graph.nodes.map(node => [node.id, node]));
  const children = new Map<string | undefined, DiagramNode[]>();
  for (const node of graph.nodes) {
    const list = children.get(node.parent);
    if (list) list.push(node);
    else children.set(node.parent, [node]);
  }
  const layoutNode = (node: DiagramNode): ElkNode => {
    const nested = children.get(node.id);
    if (!nested?.length) return { id: node.id, ...nodeSize(node) };
    return {
      id: node.id, children: nested.map(layoutNode),
      layoutOptions: { 'elk.padding': '[top=46,left=18,bottom=18,right=18]' },
    };
  };
  const root: ElkNode = {
    id: '$diagram',
    layoutOptions: {
      'elk.algorithm': 'layered',
      'elk.direction': graph.direction === 'down' ? 'DOWN' : 'RIGHT',
      'elk.hierarchyHandling': 'INCLUDE_CHILDREN',
      'elk.edgeRouting': 'ORTHOGONAL',
      'elk.spacing.nodeNode': '28',
      'elk.layered.spacing.nodeNodeBetweenLayers': '46',
      'elk.layered.spacing.edgeNodeBetweenLayers': '15',
      'elk.layered.spacing.edgeEdgeBetweenLayers': '13',
      'elk.padding': '[top=22,left=22,bottom=22,right=22]',
      'elk.json.shapeCoords': 'ROOT',
      'elk.json.edgeCoords': 'ROOT',
    },
    children: (children.get(undefined) ?? []).map(layoutNode),
    edges: graph.edges.map((edge, index): ElkExtendedEdge => ({
      id: '$edge' + index, sources: [edge.from], targets: [edge.to],
      labels: edge.label ? [{ text: edge.label, width: textWidth(edge.label), height: 16 }] : undefined,
    })),
  };
  engine ??= import('elkjs/lib/elk.bundled.js').then(({ default: Elk }) => new Elk());
  const result = await (await engine).layout(root);
  const nodes: PositionedNode[] = [];
  const edges: PositionedEdge[] = [];
  const edgesById = new Map(graph.edges.map((edge, index) => ['$edge' + index, edge]));
  function collect(container: ElkNode) {
    for (const child of container.children ?? []) {
      const original = model.get(child.id);
      if (original) nodes.push({ ...original, x: child.x ?? 0, y: child.y ?? 0, width: child.width ?? 0, height: child.height ?? 0 });
      collect(child);
    }
    for (const routed of container.edges ?? []) {
      const original = edgesById.get(routed.id);
      const label = routed.labels?.[0];
      if (!original || !routed.sections?.length) continue;
      edges.push({
        ...original,
        paths: routed.sections.map(section => ({
          points: [section.startPoint, ...(section.bendPoints ?? []), section.endPoint],
          endsAtTarget: !section.outgoingSections?.length,
        })),
        labelAt: label?.x != null && label.y != null ? { x: label.x + (label.width ?? 0) / 2, y: label.y + 12 } : undefined,
      });
    }
  }
  collect(result);
  if (nodes.length !== graph.nodes.length || edges.length !== graph.edges.length || !result.width || !result.height) {
    throw Error('Could not lay out every component and connection.');
  }
  return { title: card.title, width: Math.ceil(result.width), height: Math.ceil(result.height), nodes, edges };
}
