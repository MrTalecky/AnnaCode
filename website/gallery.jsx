import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import { ArrowDownToLine, ArrowUpRight, Braces, ChevronLeft, ChevronRight, Moon, Sun,
  Maximize2, Settings2, Palette, AppWindow, ChartLine, Pause, Play, X, ZoomIn, ZoomOut } from 'lucide-react';
import { scenarios } from './scenes.js';
import { repository, galleryVersion } from './site.js';

const groups = [
  ['Code', Braces], ['Design', Palette], ['Apps & chat', AppWindow], ['Visuals', ChartLine], ['Setup', Settings2],
];
const count = scenarios.length;
const indexOf = id => scenarios.findIndex(item => item.id === id);
const schemes = ['Anna', 'Paper', 'Slate'];
const currentViews = new Set(['trail','draft','question','dictation','library','plugins','skill','mcp']);
const image = ({ id }, dark, scheme) => {
  const folder = currentViews.has(id) ? 'v0149'
    : ['routing','recovery','diagram','dashboard','chart','candles'].includes(id) ? 'extensions'
    : id === 'agents' ? 'v0116' : 'v0110';
  return '/images/' + folder + '/' + scheme.toLowerCase() + '-' + id + (dark ? '-dark' : '-light');
};
const number = n => String(n).padStart(2, '0');

// Keep the previous frame visible while the next screenshot loads.
export function Frame({ view, dark, scheme, large = false, lazy = false }) {
  const path = image(view, dark, scheme);
  const [last, setLast] = useState(null);
  const ref = useRef(null);
  useEffect(() => {
    const node = ref.current;
    let animation;
    const loaded = () => {
      if (!node.naturalWidth) return;
      if (last && last !== node.currentSrc && !document.body.hasAttribute('data-keyboard') &&
          !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        animation = node.animate({ opacity: [0, 1] }, { duration: 180, easing: 'cubic-bezier(.23,1,.32,1)' });
        animation.onfinish = () => setLast(node.currentSrc);
      } else setLast(node.currentSrc);
    };
    if (node.complete) loaded();
    else node.addEventListener('load', loaded, { once: true });
    return () => {
      node.removeEventListener('load', loaded);
      animation?.cancel();
    };
  }, [path, last]);
  return <>
    {last && <img className="underlay" src={last} alt="" draggable="false" />}
    <img key={path} ref={ref} className="shot" alt={view.alt + ' · ' + scheme + (dark ? ' dark' : ' light')} draggable="false"
      width="1440" height="900" loading={lazy ? 'lazy' : 'eager'} fetchPriority={lazy ? 'auto' : 'high'}
      src={path + (large ? '-retina.webp' : '-preview.webp')}
      srcSet={large || lazy ? undefined : path + '-mobile.webp 720w, ' + path + '-preview.webp 1440w, ' + path + '-retina.webp 2880w'}
      sizes={large || lazy ? undefined : '(max-width: 760px) 94vw, (max-width: 1320px) 81vw, 1060px'} />
  </>;
}

function Action({ icon: Icon, label, ...props }) {
  return <button type="button" className="tool" aria-label={label} title={label} {...props}>
    <Icon size={18} aria-hidden="true" />
  </button>;
}

function useSwipe(step) {
  const origin = useRef(null);
  const moved = useRef(false);
  return {
    onPointerDown(e) {
      if (!e.isPrimary || e.button !== 0) return;
      e.currentTarget.setPointerCapture(e.pointerId);
      origin.current = { x: e.clientX, y: e.clientY, t: e.timeStamp };
      moved.current = false;
    },
    onPointerCancel() { origin.current = null; },
    onPointerUp(e) {
      if (!e.isPrimary || !origin.current) return;
      const {x, y, t} = origin.current;
      origin.current = null;
      const dx = e.clientX - x;
      moved.current = Math.hypot(dx, e.clientY - y) > 10;
      if (Math.abs(dx) > Math.max(12, Math.abs(e.clientY - y) * 1.4) &&
          (Math.abs(dx) >= 48 || Math.abs(dx) / Math.max(1, e.timeStamp - t) > .3)) step(dx < 0 ? 1 : -1);
    },
    onClickCapture(e) {
      if (moved.current && e.detail) { e.preventDefault(); e.stopPropagation(); }
    },
  };
}

function usePan(scroller) {
  const drag = useRef(null);
  const moved = useRef(false);
  return {
    onPointerDown(e) {
      if (!e.isPrimary || e.button !== 0) return;
      moved.current = false;
      if (e.pointerType === 'touch') return; // Native scrolling on touch screens.
      e.currentTarget.setPointerCapture(e.pointerId);
      const area = scroller.current;
      drag.current = { x: e.clientX, y: e.clientY, left: area.scrollLeft, top: area.scrollTop };
    },
    onPointerMove(e) {
      if (!drag.current || !e.isPrimary) return;
      const {x, y, left, top} = drag.current;
      if (!moved.current && Math.hypot(x - e.clientX, y - e.clientY) < 4) return;
      moved.current = true;
      scroller.current.scrollTo(left + x - e.clientX, top + y - e.clientY);
    },
    onLostPointerCapture() { drag.current = null; },
    onClickCapture(e) {
      if (moved.current && e.detail) e.stopPropagation();
    },
  };
}

function Viewer({ current, dark, theme, scheme, switcher, choose, close, autoplay }) {
  const dialog = useRef(null);
  const scroller = useRef(null);
  const pan = usePan(scroller);
  const [playing, play] = useState(autoplay);
  const [zoom, setZoom] = useState(false);
  const view = scenarios[current];
  const move = next => { play(false); setZoom(false); choose(next); };
  const step = delta => move(current + delta);
  const swipe = useSwipe(step);
  useLayoutEffect(() => {
    const node = dialog.current;
    node.showModal();
    const pause = () => { if (document.hidden) play(false); };
    document.addEventListener('visibilitychange', pause);
    return () => {
      node.close();
      document.removeEventListener('visibilitychange', pause);
    };
  }, []);
  useEffect(() => {
    dialog.current.querySelector('[aria-current=true]')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    if (!playing) return;
    const timeout = setTimeout(() => {
      if (current === count - 1) play(false);
      else choose(current + 1);
    }, 5000);
    return () => clearTimeout(timeout);
  }, [current, playing, choose]);
  function magnify(event) {
    play(false);
    const rect = scroller.current.getBoundingClientRect();
    const point = event.detail && event.currentTarget.classList.contains('large-shot')
      ? [(event.clientX - rect.x) / rect.width, (event.clientY - rect.y) / rect.height] : [.5, .5];
    setZoom(!zoom);
    requestAnimationFrame(() => {
      const area = scroller.current;
      if (!area) return;
      area.scrollLeft = zoom ? 0 : area.scrollWidth * point[0] - area.clientWidth / 2;
      area.scrollTop = zoom ? 0 : area.scrollHeight * point[1] - area.clientHeight / 2;
    });
  }
  return <dialog className="viewer" ref={dialog} onCancel={close} aria-label="AnnaCode screenshot viewer"
    onKeyDown={event => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      if (zoom) {
        if (event.key.startsWith('Arrow')) {
          event.preventDefault();
          const dx = Number(event.key === 'ArrowRight') - Number(event.key === 'ArrowLeft');
          const dy = Number(event.key === 'ArrowDown') - Number(event.key === 'ArrowUp');
          scroller.current.scrollBy(100 * dx, 100 * dy);
        }
        return;
      }
      if (event.key === 'ArrowRight' || event.key === 'ArrowLeft') {
        event.preventDefault();
        step(event.key === 'ArrowRight' ? 1 : -1);
      }
    }}>
    <div className="viewer-bar">
      <strong>{view.group} <span>/</span> {view.label}</strong>
      {switcher}
      <Action icon={playing ? Pause : Play} label={playing ? 'Pause tour' : 'Play tour'} onClick={() => {
        if (!playing && current === count - 1) choose(0);
        setZoom(false); play(!playing);
      }}/>
      {theme}
      <Action icon={zoom ? ZoomOut : ZoomIn} label={zoom ? 'Fit screenshot' : 'Zoom in'} onClick={magnify} />
      <a className="tool" href={image(view, dark, scheme) + '-retina.png'} aria-label="Download PNG" title="Download PNG" download><ArrowDownToLine size={18}/></a>
      <Action icon={X} label="Close viewer" onClick={close}/>
    </div>
    <div className="viewer-stage">
      <div ref={scroller} className={'viewport' + (zoom ? ' magnified' : '')}>
        <button className="large-shot" aria-label={zoom ? 'Return to fit' : 'Enlarge screenshot'}
          {...(zoom ? pan : swipe)} onClick={magnify}>
          <Frame view={view} dark={dark} scheme={scheme} large />
        </button>
      </div>
    </div>
    <div className="viewer-nav">
      <Action label="Previous screenshot" icon={ChevronLeft} onClick={() => step(-1)} />
      <div aria-live={playing ? 'off' : 'polite'}><span>{number(current + 1)} / {count}</span> {view.caption}</div>
      <Action label="Next screenshot" icon={ChevronRight} onClick={() => step(1)} />
    </div>
    <div className="filmstrip">
      {scenarios.map((item, index) => <button key={item.id} aria-current={index === current} onClick={() => move(index)}
        aria-label={item.group + ' · ' + item.label} title={item.label}>
        <img src={image(item, dark, scheme) + '-mobile.webp'} alt="" />
      </button>)}
    </div>
  </dialog>;
}

export function Workspace({ current, choose, mode, openViewer, closeViewer, dark, setDark, scheme, setScheme }) {
  const view = scenarios[current];
  const views = scenarios.filter(scene => scene.group === view.group);
  const step = delta => choose(current + delta);
  const swipe = useSwipe(step);
  const switcher = <div role="group" aria-label="Color scheme" className="scheme-switch">
    {schemes.map(name => <button key={name} data-scheme={name} aria-pressed={scheme === name}
      onClick={() => setScheme(name)}><span aria-hidden="true"/>{name}</button>)}
  </div>;
  const theme = <Action label={dark ? 'Show light theme' : 'Show dark theme'} icon={dark ? Sun : Moon} onClick={() => setDark(!dark)}/>;
  return <section id="workspace" className="workspace" aria-label="Explore the workspace" onKeyDown={event => {
    if (mode || event.altKey || event.metaKey || event.ctrlKey) return;
    const delta = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (!delta) return;
    event.preventDefault();
    const tabs = event.target.closest('[role=group]');
    if (!tabs) return step(delta);
    const buttons = Array.from(tabs.querySelectorAll('button'));
    const target = buttons[(buttons.indexOf(event.target) + delta + buttons.length) % buttons.length];
    target.focus();
    target.click();
  }}>
    <div className="gallery-toolbar">
      <div className="categories" role="group" aria-label="Workspace categories">
        {groups.map(([group, Icon]) => <button key={group} aria-pressed={view.group === group}
          onClick={() => choose(scenarios.findIndex(item => item.group === group))}>
          <Icon size={17} aria-hidden="true"/>{group}
        </button>)}
      </div>
      {switcher}
      <div className="utilities">
        {theme}
        <Action label="Expand screenshot" icon={Maximize2} onClick={event => openViewer(event, 'inspect')} />
      </div>
    </div>
    <div className="showcase">
      <button className="screen" {...swipe} aria-label={'Open ' + view.label + ' in viewer'} onClick={event => openViewer(event, 'inspect')}>
        <Frame view={view} dark={dark} scheme={scheme} />
      </button>
      <Action label="Previous view" icon={ChevronLeft} onClick={() => step(-1)} />
      <Action label="Next view" icon={ChevronRight} onClick={() => step(1)} />
    </div>
    <div className="scene-nav" role="group" aria-label={view.group + ' screens'}>
      {views.map(item => <button key={item.id} onClick={() => choose(indexOf(item.id))} aria-pressed={item === view}>
        <img src={image(item, dark, scheme) + '-mobile.webp'} loading="lazy" alt="" />
        <span><item.icon size={16} aria-hidden="true" />{item.label}</span>
      </button>)}
    </div>
    <div className="scene-info">
      <span aria-live="polite">{view.caption}</span>
      <a href={image(view, dark, scheme) + '-retina.png'}>Full size <ArrowUpRight size={14}/></a>
    </div>
    <a className="all-shots" href={repository + '/releases/download/v' + galleryVersion + '/AnnaCode-' + galleryVersion + '-screenshots.zip'}>
      <ArrowDownToLine size={15}/> {currentViews.size * schemes.length * 2} screenshots · v{galleryVersion} <span>PNG · 2880 × 1800</span>
    </a>
    {mode && <Viewer current={current} scheme={scheme} switcher={switcher} choose={choose} dark={dark} theme={theme} close={closeViewer} autoplay={mode === 'tour'}/>}
  </section>;
}
