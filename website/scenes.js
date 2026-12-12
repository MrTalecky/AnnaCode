import {
  GitCompare, FolderTree, PanelRight, PanelsTopLeft, LayoutGrid, MousePointer2, Pencil, Palette,
  AppWindow, FileText, MessageSquare, Blocks, Workflow, ChartColumn, ChartLine, ChartCandlestick,
} from 'lucide-react';

export const scenarios = [
  { group: 'Code', id: 'code', label: 'Git diff', icon: GitCompare, alt: 'Split Git diff for a map tile cache with a table of test results', caption: 'Compare the patch with the test results before you accept a change.' },
  { group: 'Code', id: 'tree', label: 'Files', icon: FolderTree, alt: 'Project tree with cache.ts open in the source viewer', caption: 'Follow a file from the project tree into its source without leaving the conversation.' },
  { group: 'Code', id: 'panels', label: 'Panels', icon: PanelRight, alt: 'Files above a Git diff in the right sidebar, with projects on the left', caption: 'Keep the project tree and the working diff open in the same sidebar.' },
  { group: 'Code', id: 'split', label: 'Split', icon: PanelsTopLeft, alt: 'Two Code sessions with separate tasks and composers', caption: 'Work on two tasks side by side, each with its own chat and controls.' },
  { group: 'Design', id: 'canvas', label: 'Canvas', icon: LayoutGrid, alt: 'Six exhibition poster concepts arranged on the Design canvas', caption: 'Compare six poster directions on one canvas.' },
  { group: 'Design', id: 'design', label: 'Editor', icon: MousePointer2, alt: 'Wild Forms poster with its headline selected and typography inspector open', caption: 'Select a headline and adjust its typography alongside the design.' },
  { group: 'Design', id: 'sketch', label: 'Sketch', icon: Pencil, alt: 'Annotated website sketch with hero, pricing and FAQ sections', caption: 'Sketch a layout and annotate the sections you want AnnaCode to build.' },
  { group: 'Design', id: 'system', label: 'System', icon: Palette, alt: 'Design system navigation with colors, typography, spacing and components', caption: 'Keep colors, type, spacing and component guidance together.' },
  { group: 'Apps & chat', id: 'apps', label: 'Apps', icon: AppWindow, alt: 'Studio timer with a circular countdown next to its chat', caption: 'Try an interactive HTML app beside the conversation that created it.' },
  { group: 'Apps & chat', id: 'artifacts', label: 'Artifacts', icon: FileText, alt: 'Exhibition brief open beside the chat, with a print schedule and checklist', caption: 'Review a document, its schedule and its checklist next to the original request.' },
  { group: 'Apps & chat', id: 'answers', label: 'Answers', icon: MessageSquare, alt: 'Technical answer comparing map tile caching policies in a table', caption: 'Compare approaches in a table and follow the steps for handling offline requests.' },
  { group: 'Apps & chat', id: 'plugins', label: 'Plugins', icon: Blocks, alt: 'Plugins view with search, filters and a sample documentation connector', caption: 'Find installed tools and filter plugins by category.' },
  { group: 'Visuals', id: 'diagram', label: 'Diagrams', icon: Workflow, alt: 'Map tile flow diagram with the cache node selected and its connections listed', caption: 'Select a step to inspect its inputs and outputs, then follow the next branch.' },
  { group: 'Visuals', id: 'dashboard', label: 'Dashboard', icon: ChartColumn, alt: 'Bike share dashboard with shared filters, ride totals and district breakdown', caption: 'Filter a dashboard and compare weekly rides with district totals.' },
  { group: 'Visuals', id: 'chart', label: 'Charts', icon: ChartLine, alt: 'Two lines comparing weekend bike trips over twelve weeks', caption: 'Compare weekend trends across two routes.' },
  { group: 'Visuals', id: 'candles', label: 'OHLC', icon: ChartCandlestick, alt: 'Candlestick chart showing daily open, high, low and close values', caption: 'Inspect individual sessions and compare their trading ranges.' },
];
