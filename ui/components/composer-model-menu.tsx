import * as Menu from '@radix-ui/react-dropdown-menu';
import { Check, ChevronDown, ChevronRight, Settings2 } from 'lucide-react';
import { useEffect, useRef, useState } from 'react';
import { listModelProfiles, type ModelProfile } from '../desktop';
import { modelKey, profileEffort, profileModel, providerNames, type Chat, type ModelSelection } from '../sessions';

const compactTokens = new Intl.NumberFormat(undefined, { notation: 'compact', maximumFractionDigits: 1 });

function effortLabel(level: string) {
  return level.charAt(0).toUpperCase() + level.slice(1);
}

function modelDetail({ preset, connection }: ModelSelection) {
  if (connection.profileId) return connection.model;
  if (preset === 'custom') {
    const url = URL.canParse(connection.baseUrl) ? new URL(connection.baseUrl) : undefined;
    if (url?.host) return url.host;
  }
  return providerNames[preset];
}

export function ComposerModelMenu({ chat, connections, busy, onSelect, onSettings }: {
  chat: Chat; connections: readonly ModelSelection[]; busy: boolean;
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
  const summary = `${name}${effort ? ` · ${effortLabel(effort)}` : ''}`;

  return <Menu.Root open={open} onOpenChange={setOpen}>
    <Menu.Trigger ref={trigger} type="button" className="composer-config-button model-button"
      aria-label={`Model: ${summary}`} title={summary}>
      <span className="composer-config-name">{name}</span>
      {effort && <span className="composer-effort">{effortLabel(effort)}</span>}
      <ChevronDown size={13} aria-hidden="true" />
    </Menu.Trigger>
    <Menu.Portal><Menu.Content className="chat-context composer-model-menu" aria-label="Models" side="top" align="end" sideOffset={7} collisionPadding={8}
      onCloseAutoFocus={event => {
        if (!openingSettings.current) return;
        openingSettings.current = false;
        event.preventDefault();
      }}>
      <Menu.RadioGroup value={current} onValueChange={value => {
        const model = models.get(value);
        if (model && !busy) onSelect(model);
      }}>
        {[...models.entries()].map(([key, model]) => <Menu.RadioItem key={key} value={key} disabled={busy}
          className="chat-context-item composer-model-option">
          <span><strong>{model.connection.profileName || model.connection.model}</strong><small>{modelDetail(model)}</small></span>
          <Menu.ItemIndicator><Check size={15} aria-hidden="true" /></Menu.ItemIndicator>
        </Menu.RadioItem>)}
      </Menu.RadioGroup>
      {loading && <Menu.Label className="composer-menu-note">Loading model profiles…</Menu.Label>}
      {error && <Menu.Label className="composer-menu-note" role="status" title={error}>Model profiles unavailable</Menu.Label>}
      {((profile?.efforts.length ?? 0) > 0 || chat.connection.contextWindow) && <Menu.Separator className="chat-context-divider" />}
      {!!profile?.efforts.length && <Menu.Sub>
        <Menu.SubTrigger className="chat-context-item composer-effort-trigger" disabled={busy}>
          <span>Reasoning effort</span><small>{effort && effortLabel(effort)}</small><ChevronRight size={14} aria-hidden="true" />
        </Menu.SubTrigger>
        <Menu.Portal><Menu.SubContent className="chat-context composer-effort-menu" aria-label="Reasoning effort" sideOffset={6} collisionPadding={8}>
          <Menu.RadioGroup value={effort} onValueChange={level => onSelect({
            preset: chat.preset, connection: { ...chat.connection, reasoningEffort: level },
          })}>
            {profile.efforts.map(level => <Menu.RadioItem key={level} value={level} className="chat-context-item composer-model-option" disabled={busy}>
              <span>{effortLabel(level)}{level === profile.defaultEffort && <small>Profile default</small>}</span>
              <Menu.ItemIndicator><Check size={15} aria-hidden="true" /></Menu.ItemIndicator>
            </Menu.RadioItem>)}
          </Menu.RadioGroup>
        </Menu.SubContent></Menu.Portal>
      </Menu.Sub>}
      {chat.connection.contextWindow && <Menu.Label className="composer-menu-note" title={`${chat.connection.contextWindow.tokens.toLocaleString()} tokens`}>
        {compactTokens.format(chat.connection.contextWindow.tokens)} token context
      </Menu.Label>}
      <Menu.Separator className="chat-context-divider" />
      <Menu.Item className="chat-context-item" onSelect={() => {
        openingSettings.current = true;
        onSettings(trigger.current ?? undefined);
      }}><Settings2 size={15} aria-hidden="true" />Model settings…</Menu.Item>
    </Menu.Content></Menu.Portal>
  </Menu.Root>;
}
