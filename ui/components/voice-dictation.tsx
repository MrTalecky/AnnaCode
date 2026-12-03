import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { downloadVoiceModel, recordDictation, stopDictation, voiceModelReady, type DictationLanguage } from '../desktop';
import { id } from '../sessions';
import styles from './voice-dictation.module.css';
import { useWorkspaceReducedMotion } from '../workspace-motion';

type Phase = 'idle' | 'starting' | 'downloading' | 'listening' | 'finishing';
const grains = '·.:+*#@≋∴';

// Adapts the supplied glyph-mound reference to the actual microphone level.
export function VoiceMound({ level, listening }: { level: RefObject<number>; listening: boolean }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const reduced = useWorkspaceReducedMotion();

  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext('2d');
    if (!element || !context) return;
    let frame = 0;
    let width = 0;
    let height = 0;
    let ratio = 1;
    let smoothed = 0;
    let ink = '';

    function draw(time: number) {
      if (!context) return;
      const beat = reduced ? 0 : time / 1000;
      smoothed += ((listening && !reduced ? level.current : 0) - smoothed) * .17;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      context.font = '600 8px ui-monospace, Menlo, monospace';
      context.textAlign = 'center';
      context.fillStyle = ink;
      const pitch = 5;
      const columnCount = Math.floor(width / pitch);
      const center = width * (.5 + .032 * Math.sin(beat * 1.8));
      for (let column = 0; column < columnCount; column++) {
        const x = (column + .5) * pitch + (width - columnCount * pitch) / 2;
        const distance = Math.abs(x - center) / (width * .44);
        const shape = Math.max(0, 1 - distance) ** 1.55;
        const ripple = .86 + .14 * Math.cos(distance * 14 - beat * 5);
        const rows = Math.round(shape * ripple * (2.4 + (listening ? 1 : 0) + smoothed * 3));
        for (let row = 0; row < rows; row++) {
          const pattern = (column * 13 + row * 17 + Math.floor(beat * 9)) % grains.length;
          context.globalAlpha = (.18 + .52 * (1 - row / rows)) * (.68 + pattern / 28);
          context.fillText(grains[pattern], x, height - 4 - row * 4);
        }
      }
      context.globalAlpha = 1;
      if (!reduced && (listening || smoothed > .012)) frame = requestAnimationFrame(draw);
    }

    function redraw() {
      if (!element) return;
      cancelAnimationFrame(frame);
      const bounds = element.getBoundingClientRect();
      width = bounds.width;
      height = bounds.height;
      ratio = Math.min(2, window.devicePixelRatio || 1);
      element.width = Math.round(width * ratio);
      element.height = Math.round(height * ratio);
      ink = getComputedStyle(element).color;
      draw(performance.now());
    }

    const observer = new ResizeObserver(redraw);
    observer.observe(element);
    const theme = new MutationObserver(redraw);
    theme.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    redraw();
    return () => {
      cancelAnimationFrame(frame);
      observer.disconnect();
      theme.disconnect();
    };
  }, [level, listening, reduced]);

  return <canvas ref={canvas} className={styles.mound} aria-hidden="true" />;
}

export function useVoiceDictation(language: DictationLanguage, onComplete: (text: string, send: boolean) => void) {
  const [phase, setPhase] = useState<Phase>('idle');
  const [preview, setPreview] = useState('');
  const [progress, setProgress] = useState(0);
  const [error, setError] = useState('');
  const level = useRef(0);
  const task = useRef<{ id: string; recording: boolean; send: boolean; stopping: boolean; text: string } | null>(null);
  const notify = useRef(onComplete);

  useLayoutEffect(() => {
    notify.current = onComplete;
  }, [onComplete]);

  useEffect(() => () => {
    const current = task.current;
    task.current = null;
    if (current?.recording) void stopDictation(current.id, true).catch(() => undefined);
  }, []);

  function cancel() {
    const current = task.current;
    task.current = null;
    if (current?.recording) void stopDictation(current.id, true).catch(() => undefined);
    setPhase('idle');
    setPreview('');
    setError('');
  }

  async function start() {
    if (task.current) return;
    const current = { id: id(), recording: false, send: false, stopping: false, text: '' };
    task.current = current;
    level.current = 0;
    setPreview('');
    setError('');
    setPhase('starting');
    try {
      const installed = await voiceModelReady();
      if (task.current !== current) return;
      if (!installed) {
        setPhase('downloading');
        setProgress(0);
        await downloadVoiceModel(value => { if (task.current === current) setProgress(value); });
        if (task.current !== current) return;
        setPhase('starting');
      }
      current.recording = true;
      const result = await recordDictation(current.id, language, event => {
        if (task.current !== current) {
          if (event.type === 'listening') void stopDictation(current.id, true).catch(() => undefined);
          return;
        }
        switch (event.type) {
          case 'listening': setPhase('listening'); break;
          case 'level': level.current = event.value; break;
          case 'transcribing': setPhase('finishing'); break;
          case 'transcript': current.text = event.text; setPreview(event.text); break;
        }
      });
      if (task.current !== current || result === null) return;
      if (result.trim()) notify.current(result.trim(), current.send);
      else setError('No speech detected. Try recording again.');
    } catch (error) {
      if (task.current !== current) return;
      if (current.text.trim()) notify.current(current.text.trim(), false);
      setError(String(error));
    } finally {
      if (task.current === current) {
        task.current = null;
        setPhase('idle');
        setPreview('');
      }
    }
  }

  async function finish(send = false) {
    const current = task.current;
    if (!current || (phase !== 'listening' && phase !== 'finishing')) return;
    current.send ||= send;
    if (current.stopping || phase === 'finishing') return;
    current.stopping = true;
    setPhase('finishing');
    try {
      await stopDictation(current.id, false);
    } catch (error) {
      if (task.current !== current) return;
      current.stopping = false;
      current.send = false;
      setError(String(error));
      setPhase('listening');
    }
  }

  return { phase, preview, progress, error, level, start, finish, cancel };
}
