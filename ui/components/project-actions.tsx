import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Archive, ArchiveRestore, MoreHorizontal, Pencil, Pin, PinOff, Settings2, Trash2 } from 'lucide-react';
import { Button } from './arc/button/button';
import { Dialog, DialogContent } from './arc/dialog/dialog';
import { useRef, useState, type ReactNode } from 'react';

export type ProjectAction = 'pin' | 'edit' | 'rename' | 'archive' | 'restore' | 'delete';
export function ProjectActions({name, archived, pinned, select, children}: {name:string; archived?:boolean; pinned?:boolean; children?:ReactNode; select:(action:ProjectAction)=>void}) {
  const [open, setOpen] = useState(false);
  const editing = useRef(false);
  const actions = [
    ['pin', pinned ? 'Unpin' : 'Pin', pinned ? PinOff : Pin], ['rename', 'Rename', Pencil],
    ['edit', 'Settings', Settings2],
    archived ? ['restore','Restore',ArchiveRestore] as const : ['archive','Archive',Archive] as const,
    ['delete','Delete',Trash2],
  ] as const;
  return <DropdownMenu.Root open={open} onOpenChange={setOpen}>
    <DropdownMenu.Trigger asChild onClick={event => {
      // macOS accessibility can activate a button without sending a pointer event.
      if (event.detail === 0) setOpen(true);
    }}><Button size="sm" variant="ghost" aria-label={'Manage project '+name}><MoreHorizontal size={15}/></Button></DropdownMenu.Trigger>
    <DropdownMenu.Portal><DropdownMenu.Content className="chat-context" sideOffset={4} onCloseAutoFocus={event => { if (editing.current) event.preventDefault(); editing.current = false; }}>
      {children}
      {actions.map(([action,label,Icon]) => <DropdownMenu.Item key={action} className="chat-context-item" data-danger={action === 'delete' || undefined} onSelect={() => { editing.current = action === 'rename'; select(action); }}><Icon size={15}/>{label}</DropdownMenu.Item>)}
    </DropdownMenu.Content></DropdownMenu.Portal>
  </DropdownMenu.Root>;
}

export function ProjectActionDialog({name,close,remove}: {name:string;close:()=>void;remove:()=>void}) {
  return <Dialog open onOpenChange={open => { if (!open) close(); }}><DialogContent title={`Delete ${name}?`}
    description="Remove this project from the catalog. Your conversations, working copies and files stay on this Mac.">
    <div className="dialog-actions">
      <Button type="button" variant="ghost" onClick={close}>Cancel</Button>
      <Button type="button" variant="danger" onClick={remove}>Delete project</Button>
    </div>
  </DialogContent></Dialog>;
}
