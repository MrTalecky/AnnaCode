import * as ContextMenu from '@radix-ui/react-context-menu';
import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { invoke } from '@tauri-apps/api/core';
import { ExternalLink } from 'lucide-react';
import type { ReactElement } from 'react';
import { Button } from './arc/button/button';

export type ProjectFileLocation = { sessionId: string; project: string; path: string; workingPath: string };
const macEditors = [
  ['vs_code', 'Visual Studio Code'],
  ['cursor', 'Cursor'],
  ['zed', 'Zed'],
  ['text_edit', 'TextEdit'],
] as const;

export function ProjectEditorMenu({ location, onError, children }: {
  location: ProjectFileLocation; onError: (message: string) => void; children?: ReactElement;
}) {
  const editors = /Mac/i.test(navigator.userAgent) ? macEditors : [['vs_code', 'System editor']] as const;
  const open = (editor: typeof macEditors[number][0]) => {
    onError('');
    void invoke('open_project_in_editor', { ...location, editor }).catch(error => onError(String(error)));
  };
  if (children) return <ContextMenu.Root>
    <ContextMenu.Trigger asChild>{children}</ContextMenu.Trigger>
    <ContextMenu.Portal>
      <ContextMenu.Content className="chat-context" aria-label="Open in external editor">
        <ContextMenu.Label className="editor-menu-label">Open in external editor</ContextMenu.Label>
        {editors.map(([id, name]) => <ContextMenu.Item className="chat-context-item" key={id}
          onSelect={() => open(id)}>{name}</ContextMenu.Item>)}
      </ContextMenu.Content>
    </ContextMenu.Portal>
  </ContextMenu.Root>;
  return <DropdownMenu.Root>
    <DropdownMenu.Trigger asChild>
      <Button variant="ghost" size="sm" aria-label="Open in external editor" title="Open in external editor">
        <ExternalLink size={15} aria-hidden="true"/>
      </Button>
    </DropdownMenu.Trigger>
    <DropdownMenu.Portal>
      <DropdownMenu.Content className="chat-context" align="end" sideOffset={5}>
        <DropdownMenu.Label className="editor-menu-label">Open in external editor</DropdownMenu.Label>
        {editors.map(([id, name]) => <DropdownMenu.Item className="chat-context-item" key={id}
          onSelect={() => open(id)}>{name}</DropdownMenu.Item>)}
      </DropdownMenu.Content>
    </DropdownMenu.Portal>
  </DropdownMenu.Root>;
}
