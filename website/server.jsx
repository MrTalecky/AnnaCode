import { renderToStaticMarkup, renderToString } from 'react-dom/server';
import { GuidePage, guides } from './guides.jsx';
import { Landing } from './landing.jsx';

export const render = () => renderToString(<Landing />);

export const guidePages = guides.map(({ Content, ...guide }) => ({
  ...guide,
  html: renderToStaticMarkup(<GuidePage guide={{ ...guide, Content }} />),
}));
