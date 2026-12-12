import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
  site: 'https://annacode.dev',
  base: '/docs/',
  trailingSlash: 'always',
  integrations: [
    starlight({
      title: 'AnnaCode Docs',
      logo: { src: './public/annacode.png' },
      favicon: '/annacode.png',
      social: [{ icon: 'github', label: 'GitHub', href: 'https://github.com/MrTalecky/AnnaCode' }],
      customCss: ['./src/docs.css'],
      sidebar: [
        { label: 'Get started', items: [{ label: 'Overview', link: '/' }, 'local-models'] },
        { label: 'Workspace', items: ['projects', 'chat', 'visuals', 'design', 'settings'] },
        { label: 'Code', items: ['code', 'parallel-sessions', 'live-preview', 'blastcheck'] },
        { label: 'Extend and automate', items: ['plugins', 'connectors', 'experiments'] },
        { label: 'AnnaCode home', link: 'https://annacode.dev/' },
      ],
    }),
  ],
});
