import { Bot, FileText, LayoutTemplate, Package, Plug } from 'lucide-react';
import { SkillGlyph } from './skill-glyph';

const contextKinds = {
  skill: { label: 'Skill', Icon: SkillGlyph, tone: 'skill' },
  agent: { label: 'Agent', Icon: Bot, tone: 'agent' },
  connector: { label: 'Connector', Icon: Plug, tone: 'agent' },
  docs: { label: 'Docs', Icon: FileText, tone: 'neutral' },
  design: { label: 'Design', Icon: LayoutTemplate, tone: 'neutral' },
  artifact: { label: 'Artifact', Icon: Package, tone: 'neutral' },
} as const;

export function ChatContextChip({ kind, name }: { kind: keyof typeof contextKinds; name?: string }) {
  const { label, Icon, tone } = contextKinds[kind];
  const displayName = kind === 'skill' ? name?.replace(/^(?:personal|builtin):/i, '') : name;
  return <span className="chat-context-chip" data-tone={tone} title={name ? label + ': ' + name : undefined}>
    <Icon size={14} aria-hidden="true" />
    <span><span className={name ? 'chat-context-kind' : undefined}>{label}</span>{name && <> <span className="chat-context-name">{displayName}</span></>}</span>
  </span>;
}
