import type { ReactNode } from 'react';
import { useWorkspaceReducedMotion } from '../workspace-motion';
import AnimatedList from './react-bits/AnimatedList/AnimatedList';

export function ProjectFileList({ rows }: { rows: { id: string; content: ReactNode }[] }) {
  const reduced = useWorkspaceReducedMotion();
  if (!rows.length) return null;
  return <AnimatedList className="project-file-list" items={rows.map(row => ({ id: row.id, title: row.content }))}
    renderItem={item => typeof item === 'string' ? item : item.title} animation={reduced ? 'none' : 'fade'}
    animateOnce enableArrowNavigation={false} selectOnHover={false} frame={false} showGradients={false}
    displayScrollbar={false} width="100%" maxHeight="none" gap={4} stagger={0.024}/>;
}
