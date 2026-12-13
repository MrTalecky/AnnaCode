import { selectWorkspaceNotes } from './workspace-memory';
import type { WebSearchMode } from './desktop';
import { writingContext, writingPreferenceLimit, writingScopes, type WritingPreferences, type WritingScope } from './writing-preferences';

export const preferenceChoices = {
  agentSize: [{ value: 'compact', label: 'Compact (default)' }, { value: 'standard', label: 'Standard' }, { value: 'large', label: 'Large' }],
  fontSize: [{ value: 'extra-small', label: 'Extra small' }, { value: 'small', label: 'Compact (default)' }, { value: 'normal', label: 'Standard' }, { value: 'large', label: 'Large' }, { value: 'extra-large', label: 'Extra large' }],
  interfaceFont: [{ value: 'system', label: 'System' }, { value: 'geist', label: 'Geist' }],
  responseFont: [{ value: 'system', label: 'System' }, { value: 'match', label: 'Match interface' }, { value: 'geist', label: 'Geist' }, { value: 'serif', label: 'Serif' }, { value: 'mono', label: 'Monospace' }],
  transcriptWidth: [{ value: 'comfortable', label: 'Comfortable' }, { value: 'narrow', label: 'Narrow' }, { value: 'wide', label: 'Wide' }],
  motion: [{ value: 'system', label: 'Follow system' }, { value: 'reduced', label: 'Reduce motion' }],
  contrast: [{ value: 'system', label: 'Follow system' }, { value: 'high', label: 'Higher contrast' }],
} as const;

type Choice = keyof typeof preferenceChoices;
type Choices = { [K in Choice]: typeof preferenceChoices[K][number]['value'] };
export const colorSchemes = { anna: 'Anna', paper: 'Paper', slate: 'Slate' } as const;
type ColorScheme = keyof typeof colorSchemes;
export const paletteRoles = { action: 'Actions', links: 'Links', messages: 'Your messages' } as const;
export type PaletteRole = keyof typeof paletteRoles;
export const palettes = {
  aqua: { label: 'Blue', action: '#588ce0', links: '#447dce', messages: '#3e70af' },
  jade: { label: 'Jade', action: '#36a580', links: '#249472', messages: '#388571' },
  iris: { label: 'Iris', action: '#8a6ee2', links: '#a080e8', messages: '#7861b4' },
  ember: { label: 'Ember', action: '#d78544', links: '#d38f4f', messages: '#ac6346' },
} as const;
type ColorPalette = Record<PaletteRole, string>;
type Palette = keyof typeof palettes | 'scheme' | 'custom';

export type WorkspacePreferences = Choices & {
  scheme: ColorScheme;
  palette: Palette;
  customPalette: ColorPalette;
  profileName: string;
  preferredName: string;
  instructions: string;
  writingProfile: string;
  writingPreferences: WritingPreferences;
  memory: string;
  suppressedTopics: string[];
  useMemory: boolean;
  referenceHistory: boolean;
  webSearchMode?: WebSearchMode;
  codeAudit?: 'on' | 'off';
  sessionInsights?: boolean;
};

const defaults: WorkspacePreferences = {
  agentSize: 'compact', fontSize: 'small', interfaceFont: 'system', responseFont: 'system', transcriptWidth: 'comfortable', motion: 'system', contrast: 'system',
  profileName: '', preferredName: '', instructions: '', writingProfile: '', writingPreferences: {}, memory: '', suppressedTopics: [], useMemory: false, referenceHistory: true,
  scheme: 'anna', palette: 'scheme', customPalette: { action: palettes.aqua.action, links: palettes.aqua.links, messages: palettes.aqua.messages },
};
export const preferencesKey = 'agent-harness/workspace-preferences/v1';
export const contextLimit = 4000;
export const writingProfileLimit = 1000;

export function readWorkspacePreferences(): WorkspacePreferences {
  try {
    const saved = JSON.parse(localStorage.getItem(preferencesKey) ?? '{}') ?? {};
    function choice<K extends Choice>(name: K): Choices[K] {
      return preferenceChoices[name].some(option => option.value === saved[name]) ? saved[name] : defaults[name];
    }
    function copy(name: 'profileName' | 'preferredName' | 'instructions' | 'writingProfile' | 'memory', length: number) {
      return typeof saved[name] === 'string' ? saved[name].slice(0, length) : '';
    }
    const search = saved.webSearchMode;
    const webSearchMode = search === 'automatic' || search === 'exa' || search === 'brave' || search === 'off' ? search : undefined;
    const writingPreferences: WritingPreferences = {};
    for (const scope of Object.keys(writingScopes) as WritingScope[]) {
      const value = saved.writingPreferences?.[scope];
      if (typeof value === 'string') writingPreferences[scope] = value.slice(0, writingPreferenceLimit);
    }
    return {
      scheme: typeof saved.scheme === 'string' && Object.hasOwn(colorSchemes, saved.scheme) ? saved.scheme : defaults.scheme,
      // Before schemes, Aqua was saved even when the user hadn't chosen an accent.
      palette: saved.palette === 'aqua' && !saved.scheme ? defaults.palette
        : typeof saved.palette === 'string' && (saved.palette === 'custom' || Object.hasOwn(palettes, saved.palette)) ? saved.palette : defaults.palette,
      customPalette: {
        action: readColor(saved.customPalette?.action, defaults.customPalette.action),
        links: readColor(saved.customPalette?.links, defaults.customPalette.links),
        messages: readColor(saved.customPalette?.messages, defaults.customPalette.messages),
      },
      webSearchMode,
      sessionInsights: saved.sessionInsights !== false,
      codeAudit: saved.codeAudit === 'on' || saved.codeAudit === 'off' ? saved.codeAudit : undefined,
      agentSize: choice('agentSize'), fontSize: choice('fontSize'), interfaceFont: choice('interfaceFont'), responseFont: choice('responseFont'), transcriptWidth: choice('transcriptWidth'),
      motion: choice('motion'), contrast: choice('contrast'), profileName: copy('profileName', 80), preferredName: copy('preferredName', 80),
      instructions: copy('instructions', contextLimit), writingProfile: copy('writingProfile', writingProfileLimit), writingPreferences,
      suppressedTopics: Array.isArray(saved.suppressedTopics) ? saved.suppressedTopics.filter((topic: unknown) => typeof topic === 'string' && topic.length <= 80) : [],
      memory: copy('memory', contextLimit), useMemory: saved.useMemory === true,
      referenceHistory: saved.referenceHistory !== false,
    };
  } catch { return defaults; }
}

function readColor(value: unknown, fallback: string) {
  return typeof value === 'string' && /^#[0-9a-f]{6}$/i.test(value) ? value : fallback;
}

export function storeWorkspacePreferences(value: WorkspacePreferences) {
  localStorage.setItem(preferencesKey, JSON.stringify(value));
}

export function applyWorkspaceAppearance(value: WorkspacePreferences) {
  const root = document.documentElement;
  root.dataset.agentSize = value.agentSize;
  root.dataset.fontSize = value.fontSize;
  root.dataset.interfaceFont = value.interfaceFont;
  root.dataset.responseFont = value.responseFont;
  root.dataset.transcriptWidth = value.transcriptWidth;
  root.dataset.motion = value.motion;
  root.dataset.contrast = value.contrast;
  root.dataset.scheme = value.scheme;
  root.dataset.palette = value.palette;
  const palette = value.palette === 'custom' ? value.customPalette : value.palette === 'scheme' ? null : palettes[value.palette];
  for (const role of Object.keys(paletteRoles) as PaletteRole[]) {
    if (palette) root.style.setProperty(`--palette-${role}`, palette[role]);
    else root.style.removeProperty(`--palette-${role}`);
  }
}

export function personalContext({ preferredName, instructions, writingProfile, writingPreferences, memory, useMemory, suppressedTopics }: WorkspacePreferences, prompt: string) {
  const notes = useMemory && selectWorkspaceNotes(memory, prompt, suppressedTopics);
  return [
    preferredName.trim() && `Address me as ${preferredName.trim()}.`,
    instructions.trim(),
    ...writingContext(writingProfile, writingPreferences, prompt),
    notes && `My workspace memory notes:\n${notes}`,
  ].filter(Boolean).join('\n\n');
}
