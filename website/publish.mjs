import { cp, readFile, writeFile } from 'node:fs/promises';
import { render } from '../.website-ssr/server.js';

const root = new URL('../', import.meta.url);
const file = path => new URL(path, root);
const template = await readFile(file('.website-build/index.html'), 'utf8');
const mount = '<div id="root"></div>';
if (!template.includes(mount)) throw new Error('Missing landing mount');
await cp(file('.website-build/assets/'), file('landing/assets/'), { recursive: true });
await writeFile(file('landing/index.html'), template.replace(mount, () => '<div id="root">' + render() + '</div>'));
