export type ChartCard = {
  kind: 'chart';
  title: string;
  style: 'line' | 'bar' | 'scatter';
  x_label: string | null;
  y_label: string | null;
  labels: string[] | null;
  series: { name: string; values: number[]; x_values: number[] | null }[];
};

export type ItineraryCard = {
  kind: 'itinerary';
  title: string;
  days: { label: string; stops: { name: string; time: string | null; detail: string | null }[] }[];
};

export type WeatherCard = {
  kind: 'weather';
  place: { name: string; country: string | null; admin1: string | null; latitude: number; longitude: number };
  temperature: number;
  feels_like: number | null;
  unit: '°C' | '°F';
  local_time: string;
  timezone: string;
  conditions: string | null;
  forecast: { date: string; low: number | null; high: number | null; precipitation_probability_max: number | null; conditions: string | null }[];
  source: { name: string; url: string };
};

type StepDiagramCard = {
  kind: 'diagram';
  title: string;
  steps: { label: string; detail: string | null }[];
  cycle: boolean;
};

export type DiagramNode = {
  id: string;
  label: string;
  kind?: 'process' | 'group' | 'decision' | 'data' | 'device' | 'terminal' | 'junction';
  parent?: string;
  subtitle?: string;
  detail?: string;
};

export type DiagramEdge = {
  from: string;
  to: string;
  kind?: 'flow' | 'link' | 'signal' | 'feedback' | 'power' | 'neutral' | 'ground';
  label?: string;
};

export type GraphDiagramCard = {
  kind: 'diagram';
  title: string;
  direction?: 'right' | 'down';
  loading_messages?: string[];
  nodes: DiagramNode[];
  edges: DiagramEdge[];
};

export type DiagramCard = GraphDiagramCard | StepDiagramCard;

export function diagramGraph(card: DiagramCard): GraphDiagramCard {
  if ('nodes' in card) return card;
  const nodes = card.steps.map((step, index) => ({
    id: 'step-' + index, label: step.label, detail: step.detail ?? undefined,
  }));
  const edges: DiagramEdge[] = nodes.slice(1).map((node, index) => ({ from: nodes[index].id, to: node.id }));
  if (card.cycle && nodes.length) edges.push({ from: nodes.at(-1)!.id, to: nodes[0].id, kind: 'feedback', label: 'Repeat' });
  return { kind: 'diagram', title: card.title, direction: nodes.length > 4 ? 'down' : 'right', nodes, edges };
}

export type VisualCaption = { lead_in?: string; takeaway?: string };
export type InteractiveCard = {
  kind: 'interactive';
  title: string;
  control: 'choices' | 'slider';
  control_label: string;
  states: { label: string; summary: string | null; metrics: { label: string; value: string }[] }[];
};

export type SourcedImage = {
  title: string;
  source_url: string;
  thumbnail_url: string;
  width: number;
  height: number;
  author?: string;
  license?: string;
};

export type ImageGalleryCard = {
  kind: 'images';
  intro?: string;
  groups: { label: string; items: SourcedImage[] }[];
};

export type DraftCard = {
  kind: 'drafts';
  title: string;
  channel: 'email' | 'slack' | 'sms' | 'other';
  variants: { label?: string | null; subject?: string | null; body: string; tradeoff?: string | null }[];
};

export type VisualCard = ChartCard | DiagramCard | InteractiveCard;
export type InstructionCard = { kind: 'instructions'; title: string; steps: { action: string; detail: string }[] };
export type TranslationCard = {
  kind: 'translation';
  source_language: string;
  target_language: string;
  source_lang?: string | null;
  target_lang: string;
  source_text: string;
  translation: string;
  pronunciation?: string;
  note?: string;
};
export type PracticeMode = 'quiz' | 'flashcards';
export type QuizCard = {
  kind: 'quiz'; title: string; mode: PracticeMode;
  questions: {
    prompt: string; options: string[]; correct_index: number; explanation: string;
    hint?: string; correct_feedback?: string; incorrect_feedback?: string;
  }[];
};
export type QuizProgress = {
  mode: PracticeMode; question: number; answers: number[]; flashcard: number; flipped: boolean;
};
export type SkillProposal = {
  name: string; description: string; instructions: string; target?: string; source_id?: string; base_revision?: string;
};
export type SkillProposalCard = { kind: 'skill_proposals'; proposals: SkillProposal[] };
export function skillMarkdown(draft: SkillProposal) {
  return `---\nname: ${draft.name}\ndescription: ${JSON.stringify(draft.description)}\n---\n\n${draft.instructions.trim()}\n`;
}
export type ChatCard = SkillProposalCard | QuizCard | TranslationCard | InstructionCard | VisualCard | ItineraryCard | WeatherCard | ImageGalleryCard | DraftCard;

export function chartData(card: ChartCard): [string[], (string | number)[][]] {
  if (card.labels) {
    return [[card.x_label || 'Category', ...card.series.map(series => series.name)],
      card.labels.map((label, index) => [label, ...card.series.map(series => series.values[index])])];
  }
  return [['Series', card.x_label || 'X', card.y_label || 'Y'],
    card.series.flatMap(series => series.values.map((value, index) => [series.name, series.x_values![index], value]))];
}

export function weatherPlace(card: WeatherCard) {
  return [...new Set([card.place.name, card.place.admin1, card.place.country].filter(Boolean))].join(', ');
}

export function weatherData(card: WeatherCard): [string[], string[][]] {
  const temperature = (value: number | null) => value === null ? '—' : `${value} ${card.unit}`;
  return [['Date', 'Low', 'High', 'Max. precip. chance', 'Conditions'], card.forecast.map(day => [
    day.date, temperature(day.low), temperature(day.high),
    day.precipitation_probability_max === null ? '—' : `${day.precipitation_probability_max}%`, day.conditions ?? '—',
  ])];
}

export function cardMarkdown(card: ChatCard, caption?: VisualCaption) {
  return [caption?.lead_in, cardBodyMarkdown(card), caption?.takeaway].filter(Boolean).join('\n\n');
}

function cardBodyMarkdown(card: ChatCard) {
  const escape = (text: string | number) => String(text).replace(/[\\|*_<>\[\]`]/gu, '\\$&');
  const table = ([head, rows]: [(string | number)[], (string | number)[][]]) =>
    [head, head.map(() => '---'), ...rows].map(row => '| ' + row.map(escape).join(' | ') + ' |').join('\n');
  if (card.kind === 'images') {
    const groups = card.groups.map(group => [
      `### ${escape(group.label)}`,
      ...group.items.map(image => {
        const credits = [image.author, image.license].filter(Boolean).map(value => escape(value!));
        return `- [${escape(image.title)}](<${image.source_url}>) · Wikimedia Commons`
          + (credits.length ? ' · ' + credits.join(' · ') : '');
      }),
    ].join('\n'));
    return [card.intro, ...groups].filter(Boolean).join('\n\n');
  }
  if (card.kind === 'skill_proposals') return card.proposals.map(skillMarkdown).join('\n\n');
  if (card.kind === 'quiz') return [`## ${escape(card.title)}`, ...card.questions.map((q, i) => [
    `${i + 1}. ${escape(q.prompt)}`, ...q.options.map(option => '   - ' + escape(option)),
    '   **' + escape(q.options[q.correct_index]) + '** — ' + escape(q.explanation),
  ].join('\n'))].join('\n\n');
  if (card.kind === 'translation') return [
    '### ' + escape(card.source_language), escape(card.source_text),
    '### ' + escape(card.target_language), escape(card.translation),
    card.pronunciation && escape(card.pronunciation), card.note && escape(card.note),
  ].filter(Boolean).join('\n\n');
  if (card.kind === 'instructions') return [escape(card.title), ...card.steps.map((s, i) => (i + 1) + '. ' + escape(s.action) + ' — ' + escape(s.detail))].join('\n');
  if (card.kind === 'drafts') {
    return [`## ${escape(card.title)}`, ...card.variants.map(variant =>
      [variant.label && `### ${escape(variant.label)}`, variant.subject && escape(variant.subject),
        escape(variant.body), variant.tradeoff && escape(variant.tradeoff)].filter(Boolean).join('\n\n'))]
      .join('\n\n');
  }
  if (card.kind === 'chart') return `## ${escape(card.title)}\n\n${table(chartData(card))}`;
  if (card.kind === 'diagram') {
    const graph = diagramGraph(card);
    const labels = new Map(graph.nodes.map(node => [node.id, node.label]));
    const nodes = graph.nodes.map(node => {
      const group = node.parent ? labels.get(node.parent) : undefined;
      return '- ' + [node.label, group, node.subtitle, node.detail].filter(Boolean).map(value => escape(value!)).join(' — ');
    });
    const edges = graph.edges.map(edge => {
      const arrow = edge.kind === 'link' || edge.kind === 'power' || edge.kind === 'neutral' || edge.kind === 'ground' ? '—' : '→';
      return '- ' + escape(labels.get(edge.from) ?? edge.from) + ' ' + arrow + ' ' + escape(labels.get(edge.to) ?? edge.to)
        + (edge.label ? ' · ' + escape(edge.label) : '');
    });
    return [`## ${escape(card.title)}`, nodes.join('\n'), edges.join('\n')].filter(Boolean).join('\n\n');
  }
  if (card.kind === 'interactive') {
    return [`## ${escape(card.title)}`, ...card.states.map(state =>
      [`### ${escape(state.label)}`, state.summary && escape(state.summary),
        ...state.metrics.map(metric => `- ${escape(metric.label)} — ${escape(metric.value)}`)]
        .filter(Boolean).join('\n'))].join('\n\n');
  }
  if (card.kind === 'itinerary') {
    const days = card.days.map(day => [`### ${escape(day.label)}`, ...day.stops.map(stop =>
      '- ' + [stop.time, stop.name, stop.detail].filter(Boolean).map(value => escape(value!)).join(' · ')
    )].join('\n'));
    return [`## ${escape(card.title)}`, ...days].join('\n\n');
  }
  const current = [`${card.temperature} ${card.unit}`, card.conditions, card.local_time.replace('T', ' '), card.timezone]
    .filter(Boolean).join(' · ');
  const forecast = card.forecast.length ? '\n\n' + table(weatherData(card)) : '';
  return `## ${escape(weatherPlace(card))}\n\n${escape(current)}${forecast}\n\n[${escape(card.source.name)}](<${card.source.url}>)`;
}
