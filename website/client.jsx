import { hydrateRoot } from 'react-dom/client';
import '@fontsource-variable/geist/wght.css';
import '@fontsource/gloock/latin-400.css';
import './style.css';
import { Landing } from './landing.jsx';

hydrateRoot(document.getElementById('root'), <Landing />);
