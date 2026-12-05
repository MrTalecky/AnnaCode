import { renderToString } from 'react-dom/server';
import { Landing } from './landing.jsx';

export const render = () => renderToString(<Landing />);
