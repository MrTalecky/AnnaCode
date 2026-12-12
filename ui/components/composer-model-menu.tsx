import * as Menu from '@radix-ui/react-dropdown-menu';
import { Popover } from '@base-ui/react/popover';
import { Slider } from './arc/slider/slider';
import { Check, ChevronDown, ChevronRight, Settings2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { listModelProfiles, type ModelProfile } from '../desktop';
import { modelKey, profileEffort, profileModel, providerNames, type Chat, type ModelSelection } from '../sessions';

const compactTokens = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });

function effortLabel(level: string) {
  return level.charAt(0).toUpperCase() + level.slice(1);
}

function modelDetail({ preset, connection }: ModelSelection) {
  if (connection.profileId) return connection.profileName !== connection.model ? connection.model : undefined;
  if (preset === 'custom') {
    const url = URL.canParse(connection.baseUrl) ? new URL(connection.baseUrl) : undefined;
    if (url?.host) return url.host;
  }
  return providerNames[preset];
}

export function ComposerModelMenu({ home, chat, connections, busy, onSelect, onSettings }: {
  home?: boolean; chat: Chat; connections: readonly ModelSelection[]; busy: boolean;
  onSelect: (model: ModelSelection) => void; onSettings: (trigger?: HTMLElement) => void;
}) {
  const current = modelKey(chat);
  const trigger = useRef<HTMLButtonElement>(null);
  const openingSettings = useRef(false);
  const [open, setOpen] = useState(false);
  const [profiles, setProfiles] = useState<ModelProfile[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState('');
  const shouldLoad = open || !!chat.connection.profileId;

  useEffect(() => {
    if (!shouldLoad) return;
    let active = true;
    setLoading(true);
    setError('');
    listModelProfiles().then(result => {
      if (active) setProfiles(Array.isArray(result) ? result : []);
    }).catch(problem => {
      if (active) setError(String(problem));
    }).finally(() => {
      if (active) setLoading(false);
    });
    return () => { active = false; };
  }, [shouldLoad]);

  const models = new Map<string, ModelSelection>();
  const profile = profiles.find(item => item.id === chat.connection.profileId);
  if (chat.connection.model.trim()) models.set(current, chat);
  for (const item of profiles) {
    const model = profileModel(item, chat.connection.chatOnly);
    const key = modelKey(model);
    if (key !== current) models.set(key, model);
  }
  for (const model of [...(chat.recentModels ?? []), ...connections]) {
    const key = modelKey(model);
    if (model.connection.model.trim() && !model.connection.profileId && !models.has(key)) models.set(key, model);
  }
  const effort = profile ? profileEffort(profile, chat.connection.reasoningEffort) : chat.connection.reasoningEffort;
  const name = chat.connection.profileName || chat.connection.model || 'Choose a model';
  const entries = [...models];
  const efforts = profile?.efforts ?? [];
  const minEffort = profile?.defaultEffort ? 0 : -1;
  const effortIndex = effort ? efforts.indexOf(effort) : minEffort;
  const option = ([key, model]: [string, ModelSelection]) => {
    const title = model.connection.profileName || model.connection.model;
    const duplicate = entries.some(([otherKey, other]) =>
      key !== otherKey && (other.connection.profileName || other.connection.model) === title);
    return <Menu.RadioItem key={key} value={key} disabled={busy}
      className="chat-context-item composer-model-option" textValue={title}>
      <span>{title}{(home || duplicate) && <small>{modelDetail(model)}</small>}</span>
      <Menu.ItemIndicator><Check size={15} aria-hidden="true" /></Menu.ItemIndicator>
    </Menu.RadioItem>;
  };
  function choose(key: string) {
    const model = models.get(key);
    if (model && !busy) onSelect(model);
  }

  return <>
    <Menu.Root open={open} onOpenChange={setOpen}>
      <Menu.Trigger ref={trigger} type="button" className="composer-config-button model-button"
        aria-label={`Model: ${name}`} title={name}
        onClick={event => { if (event.detail === 0) setOpen(value => !value); }}>
        <span className="composer-config-name">{home || chat.design ? name.split(" · ").at(-1) : name}</span>{(home || chat.design) && effort && <span className="subtle">{effortLabel(effort)}</span>}<ChevronDown size={13} aria-hidden="true" />
      </Menu.Trigger>
      <Menu.Portal><Menu.Content className="chat-context composer-model-menu" aria-label="Models" data-home={home || undefined} side={home ? "bottom" : "top"} align="end" sideOffset={7} collisionPadding={8}
        onCloseAutoFocus={event => {
          if (!openingSettings.current) return;
          openingSettings.current = false;
          event.preventDefault();
        }}>
        <Menu.RadioGroup value={current} onValueChange={choose}>
          {entries.slice(0, 4).map(option)}
        </Menu.RadioGroup>
        {(loading || error) && <Menu.Label className="composer-menu-note" title={error || undefined}>
          {loading ? 'Loading model profiles…' : 'Model profiles unavailable'}
        </Menu.Label>}
        {entries.length > 4 && <Menu.Sub>
          <Menu.SubTrigger className="chat-context-item composer-menu-more">More models <ChevronRight size={14} aria-hidden="true" /></Menu.SubTrigger>
          <Menu.Portal><Menu.SubContent className="chat-context composer-model-menu" aria-label="More models" sideOffset={6} collisionPadding={8}>
            <Menu.RadioGroup value={current} onValueChange={choose}>{entries.slice(4).map(option)}</Menu.RadioGroup>
          </Menu.SubContent></Menu.Portal>
        </Menu.Sub>}
        {entries.length > 0 && <Menu.Separator className="chat-context-divider" />}
        <Menu.Item className="chat-context-item" onSelect={() => {
          openingSettings.current = true;
          onSettings(trigger.current ?? undefined);
        }}><Settings2 size={15} aria-hidden="true" />Model settings…</Menu.Item>
        {chat.connection.contextWindow && <Menu.Label className="composer-menu-note" title={`${chat.connection.contextWindow.tokens.toLocaleString()} tokens`}>
          {compactTokens.format(chat.connection.contextWindow.tokens)} token context
        </Menu.Label>}
      </Menu.Content></Menu.Portal>
    </Menu.Root>
    {efforts.length > 0 && <Popover.Root key={profile?.id}>
      <Popover.Trigger type="button" className="composer-config-button composer-effort"
        aria-label={`Reasoning effort: ${effort ? effortLabel(effort) : 'Default'}`} disabled={busy}>
        {effort ? effortLabel(effort) : 'Default'}
      </Popover.Trigger>
      <Popover.Portal><Popover.Positioner side="top" align="end" sideOffset={7} collisionPadding={8} className="composer-effort-positioner">
        <Popover.Popup className="chat-context composer-effort-menu" aria-label="Reasoning effort">
          <Slider label="Effort" min={minEffort} max={efforts.length - 1} marks={efforts.map((_, index) => index)}
            value={effortIndex}
            disabled={busy || efforts.length - 1 === minEffort}
            format={index => index < 0 ? 'Default' : effortLabel(efforts[index]!)}
            onValueChange={index => { if (!busy) onSelect({ preset: chat.preset, connection: { ...chat.connection, reasoningEffort: efforts[index] } }); }} />
          <div className="effort-scale-caption" aria-hidden="true"><span>Faster</span><span>More reasoning</span></div>
          {profile?.defaultEffort && <p className="effort-default">Profile default · {effortLabel(profile.defaultEffort)}</p>}
        </Popover.Popup>
      </Popover.Positioner></Popover.Portal>
    </Popover.Root>}
  </>;
}
