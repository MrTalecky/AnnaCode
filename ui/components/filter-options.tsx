import * as DropdownMenu from '@radix-ui/react-dropdown-menu';
import { Check, ChevronRight } from 'lucide-react';

export function SidebarFilterOptions({ label, value, options, onChange, inline }: {
  label: string;
  inline?: boolean;
  value: string;
  options: ReadonlyArray<readonly [string, string]>;
  onChange: (value: string) => void;
}) {
  const choices = <DropdownMenu.RadioGroup value={value} onValueChange={onChange}>
    {options.map(([key, text]) => <DropdownMenu.RadioItem className="chat-context-item sidebar-filter-radio" key={key} value={key}>
      {text}<DropdownMenu.ItemIndicator><Check size={14} aria-hidden="true"/></DropdownMenu.ItemIndicator>
    </DropdownMenu.RadioItem>)}
  </DropdownMenu.RadioGroup>;
  if (inline) return <>
    <DropdownMenu.Label className="chat-filter-label">{label}</DropdownMenu.Label>
    {choices}
  </>;
  return <DropdownMenu.Sub>
    <DropdownMenu.SubTrigger className="chat-context-item sidebar-filter-option">
      <span>{label}</span><small>{options.find(([key]) => key === value)?.[1]}</small>
      <ChevronRight size={13} aria-hidden="true"/>
    </DropdownMenu.SubTrigger>
    <DropdownMenu.Portal>
      <DropdownMenu.SubContent className="chat-context sidebar-menu" collisionPadding={8} sideOffset={6}>
        {choices}
      </DropdownMenu.SubContent>
    </DropdownMenu.Portal>
  </DropdownMenu.Sub>;
}
