import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { downloadVoiceModel, recordDictation, stopDictation, voiceModelReady, type DictationOptions } from '../desktop';
import { id } from '../sessions';
import styles from './voice-dictation.module.css';
import { useWorkspaceReducedMotion } from '../workspace-motion';

type Phase = 'idle' | 'starting' | 'downloading' | 'listening' | 'finishing';
const grains = 'M8W#B&%wXrn03s+*';

const flightDuration = 360;
const textArrival = .73;
type LetterPixel = { x: number; y: number };
type WordFlight = { word: HTMLElement; start: number; pixels: LetterPixel[] };

function rasterizeWord(context: CanvasRenderingContext2D, word: HTMLElement): LetterPixel[] {
  const box = word.getBoundingClientRect();
  const style = getComputedStyle(word);
  if (!box.width || box.width > 520 || box.height > parseFloat(style.lineHeight) * 1.2) return [];
  const width = Math.ceil(box.width * 2);
  const height = Math.ceil(box.height * 2);
  context.canvas.width = width;
  context.canvas.height = height;
  context.scale(2, 2);
  context.font = `${style.fontStyle} ${style.fontWeight} ${style.fontSize} ${style.fontFamily}`;
  if ('letterSpacing' in context) context.letterSpacing = style.letterSpacing === 'normal' ? '0px' : style.letterSpacing;
  const text = word.textContent ?? '';
  const metrics = context.measureText(text);
  context.fillText(text, 0, (height / 2 + metrics.fontBoundingBoxAscent - metrics.fontBoundingBoxDescent) / 2);
  const { data } = context.getImageData(0, 0, width, height);
  const pixels: LetterPixel[] = [];
  for (let y = 0; y < height; y += 3) {
    for (let x = 0; x < width; x += 3) {
      const covered = data[(y * width + x) * 4 + 3] > 64
        || data[(y * width + Math.min(x + 1, width - 1)) * 4 + 3] > 96;
      if (covered) pixels.push({ x: (x + .5) / width, y: (y + .5) / height });
    }
  }
  return pixels;
}

export function VoiceMound({ level, listening, words, preview }: {
  level: RefObject<number>; listening: boolean; words: RefObject<HTMLDivElement | null>; preview: string;
}) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const reduced = useWorkspaceReducedMotion();
  const raster = useRef<CanvasRenderingContext2D | null>(null);
  const flights = useRef<WordFlight[]>([]);
  const seen = useRef(new WeakSet<HTMLElement>());
  const wake = useRef<() => void>(() => {});
  useLayoutEffect(() => {
    if (reduced) {
      for (const { word } of flights.current) word.getAnimations().forEach(animation => animation.cancel());
      flights.current = [];
      return;
    }
    const elements = words.current?.querySelectorAll<HTMLElement>('[data-dictated-word]');
    if (!elements?.length) return;
    raster.current ??= document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    const surface = raster.current;
    if (!surface) return;
    let delay = 0;
    const start = performance.now();
    elements.forEach(word => {
      if (seen.current.has(word)) return;
      seen.current.add(word);
      const pixels = rasterizeWord(surface, word);
      if (!pixels.length) return;
      flights.current.push({ word, start: start + delay, pixels });
      word.animate([
        { opacity: 0, clipPath: 'inset(-2px 100% -2px -2px)' },
        { opacity: 0, clipPath: 'inset(-2px 100% -2px -2px)', offset: textArrival },
        { opacity: 1, clipPath: 'inset(-2px -2px -2px -2px)' },
      ], { duration: flightDuration, delay, fill: 'backwards' });
      delay = Math.min(delay + 28, 112);
    });
    wake.current();
  }, [preview, reduced, words]);

  useEffect(() => {
    const element = canvas.current;
    const context = element?.getContext('2d');
    if (!element || !context) return;
    let frame = 0;
    let bounds: DOMRect | undefined;
    let width = 0;
    let height = 0;
    let ratio = 1;
    let smoothed = 0;
    let ink = '';
    const halo = document.createElement('canvas');
    halo.width = halo.height = 32;
    const haloContext = halo.getContext('2d');

    function draw(time: number) {
      frame = 0;
      if (!context || !bounds || width === 0 || height === 0) return;
      const beat = reduced ? 0 : time / 1000;
      smoothed += ((listening && !reduced ? level.current : 0) - smoothed) * .17;
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      context.font = '700 9px SFMono-Regular, Menlo, monospace';
      context.textAlign = 'center';
      context.fillStyle = ink;
      const pitch = 5.6;
      const columnCount = Math.floor(width / pitch);
      const center = width * (.5 + .032 * Math.sin(beat * 1.8));
      const amplitude = Math.min(height * .13, 1.7 + (listening ? 3 : 0) + Math.sqrt(smoothed) * 28);
      function crest(x: number) {
        const distance = Math.abs(x - center) / (width * .40);
        return Math.exp(-7 * distance ** 2)
          * (.85 + .15 * Math.cos(distance * 12 - beat * 5)) * amplitude;
      }
      for (let column = 0; column < columnCount; column++) {
        const x = (column + .5) * pitch + (width - columnCount * pitch) / 2;
        const rows = Math.round(crest(x));
        for (let row = 0; row < rows; row++) {
          const pattern = (column * 13 + row * 17 + Math.floor(beat * 9)) % grains.length;
          const y = height - 5 - row * 5.5;
          if (!reduced && row >= rows - 2 && rows > 1) {
            // Break the silhouette with independent sparks that fade as they drift away.
            const seed = (column * 37 + row * 19) % 97;
            const drift = (beat * (.55 + seed / 190) + seed / 97) % 1;
            const px = x + (seed % 11 - 5) * (.55 + drift);
            const py = y - 2 - drift * (5 + seed % 15);
            const size = .85 + seed % 6 * .16;
            const radius = 4 + seed % 5 + drift * 3;
            context.globalAlpha = Math.sin(drift * Math.PI) * (.36 + seed % 7 * .09);
            context.drawImage(halo, px - radius, py - radius, radius * 2, radius * 2);
            context.fillRect(px - size / 2, py - size / 2, size, size);
          } else {
            context.globalAlpha = (.28 + .36 * (1 - row / rows)) * (.68 + pattern / 28);
            context.fillText(grains[pattern], x, y);
          }
        }
      }
      const field = flights.current.length ? words.current?.getBoundingClientRect() : undefined;
      flights.current = flights.current.filter(({ word, start, pixels }) => {
        const progress = (time - start) / flightDuration;
        if (!word.isConnected || progress >= 1) return false;
        if (progress < 0 || !field || !bounds || !context) return true;
        const target = word.getBoundingClientRect();
        if (target.bottom < field.top || target.top > field.bottom) return true;
        const left = target.left - bounds.left;
        const top = target.top - bounds.top;
        const launch = center + Math.max(-width * .19, Math.min(width * .19, (left - center) * .28));
        pixels.forEach((pixel, index) => {
          const arrival = textArrival + pixel.x * .16;
          const destinationX = left + pixel.x * target.width;
          const destinationY = top + pixel.y * target.height;
          if (progress >= arrival) {
            context.globalAlpha = Math.max(0, 1 - (progress - arrival) / .12);
            const radius = 3 + index % 4;
            context.drawImage(halo, destinationX - radius, destinationY - radius, radius * 2, radius * 2);
            context.fillRect(destinationX - .65, destinationY - .65, 1.3, 1.3);
            return;
          }
          // Stagger the stream across the glyph shape. A quadratic arc brings
          // the sparks to their own letter pixels before the DOM text takes over.
          const stagger = pixel.x * .16 + (index % 7) * .012;
          if (progress < stagger) return;
          const sourceX = launch + (pixel.x - .5) * 30 + (index % 13 - 6) * 2;
          const sourceY = height - 7 - crest(sourceX) * 5.5;
          const controlX = sourceX + (destinationX - sourceX) * .72;
          const controlY = Math.min(sourceY, destinationY) - 19 - (index % 5) * 4;
          const linear = (progress - stagger) / (arrival - stagger);
          const t = 1 - (1 - linear) ** 2;
          const u = 1 - t;
          const x = u * u * sourceX + 2 * u * t * controlX + t * t * destinationX;
          const y = u * u * sourceY + 2 * u * t * controlY + t * t * destinationY;
          if (index % 4 === 0 && linear < .8) {
            const tail = .028 * (1 - linear);
            context.globalAlpha = .23;
            context.strokeStyle = ink;
            context.beginPath();
            context.moveTo(x, y);
            context.lineTo(x - tail * 2 * (u * (controlX - sourceX) + t * (destinationX - controlX)),
              y - tail * 2 * (u * (controlY - sourceY) + t * (destinationY - controlY)));
            context.stroke();
          }
          context.globalAlpha = Math.min(1, linear * 4) * .85;
          const radius = 4 + index % 5;
          context.drawImage(halo, x - radius, y - radius, radius * 2, radius * 2);
          context.fillRect(x - .8, y - .8, 1.6, 1.6);
        });
        return true;
      });
      context.globalAlpha = 1;
      if (!reduced && (listening || smoothed > .012 || flights.current.length)) frame = requestAnimationFrame(draw);
    }

    function redraw() {
      if (!element) return;
      cancelAnimationFrame(frame);
      bounds = element.getBoundingClientRect();
      width = bounds.width;
      height = bounds.height;
      ratio = Math.min(2, window.devicePixelRatio || 1);
      element.width = Math.round(width * ratio);
      element.height = Math.round(height * ratio);
      const style = getComputedStyle(element);
      ink = style.color;
      if (haloContext) {
        haloContext.clearRect(0, 0, 32, 32);
        const glow = haloContext.createRadialGradient(16, 16, 0, 16, 16, 16);
        glow.addColorStop(0, style.getPropertyValue('--dictation-halo').trim());
        glow.addColorStop(.38, style.getPropertyValue('--dictation-halo-soft').trim());
        glow.addColorStop(1, 'transparent');
        haloContext.fillStyle = glow;
        haloContext.fillRect(0, 0, 32, 32);
      }
      draw(performance.now());
    }

    const observer = new ResizeObserver(redraw);
    observer.observe(element);
    const theme = new MutationObserver(redraw);
    theme.observe(document.documentElement, { attributeFilter: ['data-theme'] });
    wake.current = () => { if (!frame) frame = requestAnimationFrame(draw); };
    redraw();
    return () => {
      cancelAnimationFrame(frame);
      wake.current = () => {};
      observer.disconnect();
      theme.disconnect();
    };
  }, [level, listening, reduced, words]);

  return <canvas ref={canvas} className={styles.mound} aria-hidden="true" />;
}

export function useVoiceDictation(options: DictationOptions & { scope: string }, onComplete: (text: string, send: boolean) => void) {
  const [phase, setPhase] = useState<Phase>('idle');
  const [preview, setPreview] = useState('');
  const [progress, setProgress] = useState(0);
  const [seconds, setSeconds] = useState(0);
  const [error, setError] = useState('');
  const level = useRef(0);
  const task = useRef<{ id: string; send: boolean; stopping: boolean; text: string } | null>(null);
  const notify = useRef(onComplete);

  useLayoutEffect(() => {
    notify.current = onComplete;
  }, [onComplete]);

  // The same chat can move between projects. Invalidate the task before any late IPC result.
  useLayoutEffect(() => {
    setPhase('idle');
    setPreview('');
    setError('');
    return () => {
      const current = task.current;
      task.current = null;
      if (current) void stopDictation(current.id, true).catch(() => undefined);
    };
  }, [options.scope]);

  function cancel() {
    const current = task.current;
    task.current = null;
    if (current) void stopDictation(current.id, true).catch(() => undefined);
    setPhase('idle');
    setPreview('');
    setError('');
  }

  async function start() {
    if (task.current) return;
    const current = { id: id(), send: false, stopping: false, text: '' };
    task.current = current;
    level.current = 0;
    setSeconds(0);
    setPreview('');
    setError('');
    setPhase('starting');
    try {
      const installed = await voiceModelReady(options);
      if (task.current !== current) return;
      if (!installed) {
        setPhase('downloading');
        setProgress(0);
        await downloadVoiceModel(current.id, options, value => {
          if (task.current === current) setProgress(value);
          // Escape can race native registration. The initial progress event acknowledges it.
          else if (value === 0) void stopDictation(current.id, true).catch(() => undefined);
        });
        if (task.current !== current) return;
        setPhase('starting');
      }
      const result = await recordDictation(current.id, options, event => {
        if (task.current !== current) {
          if (event.type === 'listening') void stopDictation(current.id, true).catch(() => undefined);
          return;
        }
        switch (event.type) {
          case 'listening': setPhase('listening'); break;
          case 'level': level.current = event.value; setSeconds(event.seconds); break;
          case 'transcribing': setPhase('finishing'); break;
          case 'transcript': current.text = event.text; setPreview(event.text); break;
        }
      });
      if (task.current !== current || result === null) return;
      if (result.trim()) notify.current(result.trim(), current.send);
      else if (current.text.trim()) {
        notify.current(current.text.trim(), false);
        setError('Only a partial transcript was available. Review the draft before sending.');
      } else setError('No speech detected. Try recording again.');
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

  return { phase, preview, progress, seconds, error, level, start, finish, cancel };
}
