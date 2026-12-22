import * as Menu from '@radix-ui/react-dropdown-menu';
import { useRef, useState, type KeyboardEvent, type ReactNode } from 'react';
import { ChevronRight, Library, Plus, GalleryVerticalEnd } from 'lucide-react';
import type { OutputChoice } from '../desktop';
import { createStarters } from './artifact-starters';

// Inset from the rail edge (10px) plus the gap between the rail and the menu.
export const besideRail = { side: 'right', align: 'start', collisionPadding: 8, sideOffset: 16 } as const;

export function SidebarFlyout({ label, current, children, focusComposer }: {
  focusComposer?: () => boolean;
  label: 'Create' | 'Your library'; current?: boolean; children: ReactNode;
}) {
  const create = label === 'Create';
  const Icon = create ? Plus : Library;
  return <Menu.Root>
    <Menu.Trigger className="nav-item" aria-current={current ? 'page' : undefined}>
      <Icon size={16} aria-hidden="true"/><span>{label}</span>
      {create && <ChevronRight size={14} aria-hidden="true"/>}
    </Menu.Trigger>
    <Menu.Portal>
      <Menu.Content {...besideRail} align={create ? 'start' : 'end'} alignOffset={create ? -6 : 0}
        onCloseAutoFocus={event => {
          if (!focusComposer?.()) return;
          event.preventDefault();
          const input = document.querySelector<HTMLTextAreaElement>('.session textarea.composer-field');
          input?.focus({ preventScroll: true });
          if (input) input.setSelectionRange(input.value.length, input.value.length);
        }}
        data-create={create || undefined} className="chat-context sidebar-menu rail-flyout rail-destinations" aria-label={label}>
        {children}
      </Menu.Content>
    </Menu.Portal>
  </Menu.Root>;
}

type CreateProps = {
  chatOnly: boolean;
  onStartArtifact: (output: OutputChoice, draft: string) => void; onNewProject: () => void;
};

type Preview = typeof createStarters[number]['title'] | 'Project';
const captions: Record<Preview, string> = {
  Doc: 'Briefs, proposals and meeting notes',
  Slides: 'Pitch decks, project updates and talks',
  Sheet: 'Budgets, schedules and forecasts',
  Design: 'Posters, layouts and prototypes',
  Project: 'Organize related chats and files with shared project instructions.',
};

// Radix focuses the highlighted row for both pointer and keyboard navigation.
// Mount with the menu content so a new opening never reuses a stale highlight.
function CreateChoices({ onStartArtifact, onNewProject, chatOnly }: CreateProps) {
  const [preview, setPreview] = useState<Preview>();
  return <>
    <div className="create-choices" onBlur={() => setPreview(undefined)}>
      {chatOnly && <Menu.Label className="create-note">To create files, turn off Chat only in Models &amp; API keys.</Menu.Label>}
      {createStarters.map(({ title, output, Icon, draft }) =>
        <Menu.Item className="chat-context-item" key={title} data-kind={title} disabled={chatOnly} aria-description={captions[title]}
          onFocus={() => setPreview(title)} onSelect={() => onStartArtifact(output, draft)}>
          <Icon size={16} aria-hidden="true"/>{title}
        </Menu.Item>)}
      <Menu.Item className="chat-context-item" data-kind="Project" aria-description={captions.Project} onFocus={() => setPreview('Project')} onSelect={onNewProject}>
        <GalleryVerticalEnd size={16} aria-hidden="true"/>Project
      </Menu.Item>
    </div>
    {preview && <div className="create-preview-space" aria-hidden="true">
      <div className="create-preview" data-kind={preview}>
        <div key={preview} className="create-art"/>
        <div className="create-caption">{captions[preview]}</div>
      </div>
    </div>}
  </>;
}

export function CreateMenu({ onStartArtifact, onNewProject, chatOnly }: CreateProps) {
  const starting = useRef(false);
  return <SidebarFlyout label="Create" focusComposer={() => {
    const selected = starting.current;
    starting.current = false;
    return selected;
  }}>
    <CreateChoices chatOnly={chatOnly} onNewProject={onNewProject} onStartArtifact={(output, draft) => {
      starting.current = true;
      onStartArtifact(output, draft);
    }}/>
  </SidebarFlyout>;
}

// Use the actual menu item so disabled states and confirmation dialogs still apply.
export function railActionKey(event: KeyboardEvent) {
  if (event.ctrlKey || event.altKey || event.metaKey || event.repeat || event.nativeEvent.isComposing
    || (event.target as Element).closest('[role="menu"]') !== event.currentTarget) return;
  const key = event.key === 'Backspace' ? '⌫' : event.key.toUpperCase();
  const match = Array.from(event.currentTarget.querySelectorAll('kbd')).find(node => node.textContent === key);
  const item = match?.closest<HTMLElement>('[role="menuitem"]:not([data-disabled])');
  if (item) {
    event.preventDefault();
    event.stopPropagation();
    item.click();
  }
}
