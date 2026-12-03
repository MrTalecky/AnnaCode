import { animate, motion, useMotionValue, useTransform } from 'motion/react';
import { useEffect } from 'react';
import { useWorkspaceReducedMotion } from '../workspace-motion';

const arrow = [12, 4.5, 18.5, 11, 14.25, 11, 14.25, 19.5, 9.75, 19.5, 9.75, 11, 5.5, 11];
const square = [12, 6, 18, 6, 18, 12, 18, 18, 6, 18, 6, 12, 6, 6];

function path(progress: number) {
  return arrow.map((point, index) => {
    const value = point + (square[index] - point) * progress;
    return index === 0 ? `M${value}` : `${index % 2 ? ' ' : 'L'}${value}`;
  }).join('') + 'Z';
}

export function SendGlyph({ busy }: { busy: boolean }) {
  const reduced = useWorkspaceReducedMotion();
  const progress = useMotionValue(busy ? 1 : 0);
  const shape = useTransform(progress, path);
  const squash = useTransform(progress, value => reduced ? 1 : 1 - .12 * Math.sin(value * Math.PI));
  const stretch = useTransform(squash, value => 1 / value);
  const rotate = useTransform(progress, value => reduced ? 0 : (busy ? 8 : -8) * Math.sin(value * Math.PI));

  useEffect(() => {
    const target = busy ? 1 : 0;
    if (reduced) { progress.set(target); return; }
    const transition = animate(progress, target, { duration: .24, ease: [.77, 0, .175, 1] });
    return () => transition.stop();
  }, [busy, progress, reduced]);

  return <motion.svg width="18" height="18" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"
    style={{ scaleX: squash, scaleY: stretch, rotate }}>
    <motion.path d={shape} />
  </motion.svg>;
}
