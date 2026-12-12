import { cp, mkdir, readFile, readdir, writeFile } from 'node:fs/promises';
import { guidePages, render } from '../.website-ssr/server.js';
import { desktopGuide, release, repository, site } from './site.js';

const root = new URL('../', import.meta.url);
const file = path => new URL(path, root);
await cp(file('website/analytics.js'), file('landing/analytics.js'));
await cp(file('website/analytics-config.js'), file('landing/analytics-config.js'));
const builtTemplate = await readFile(file('.website-build/index.html'), 'utf8');
const template = builtTemplate.replace('</head>', '<script type="module" src="/analytics.js"></script></head>');
const mount = '<div id="root"></div>';
if (!template.includes(mount)) throw new Error('Missing landing mount');
await cp(file('.website-build/assets/'), file('landing/assets/'), { recursive: true });
await writeFile(file('landing/index.html'), template.replace(mount, () => '<div id="root">' + render() + '</div>'));

const staticTemplate = template
  .replace(/^[\t ]*<script type="module"[^>]*><\/script>\r?\n/m, '')
  .replaceAll('href="./assets/', 'href="/assets/');
const entities = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' };
const escape = text => text.replace(/[&<>"]/g, character => entities[character]);
for (const { path, title, description, html } of guidePages) {
  const pageTitle = title.includes('AnnaCode') ? title : title + ' | AnnaCode';
  const page = staticTemplate
    .replace(/<title>[^<]*<\/title>/, () => `<title>${escape(pageTitle)}</title>`)
    .replace(/(<meta name="description" content=")[^"]*/, (_, prefix) => prefix + escape(description))
    .replace(/(<meta property="og:title" content=")[^"]*/, (_, prefix) => prefix + escape(pageTitle))
    .replace(/(<meta property="og:description" content=")[^"]*/, (_, prefix) => prefix + escape(description))
    .replace(/(<link rel="canonical" href=")[^"]*/, (_, prefix) => prefix + site + path)
    .replace(mount, () => html);
  const output = file('landing' + path);
  await mkdir(output, { recursive: true });
  await writeFile(new URL('index.html', output), page);
}

// Starlight is mounted at /docs/ alongside the marketing pages.
await cp(file('website/docs/dist/'), file('landing/docs/'), { recursive: true });
const docsPages = await Promise.all((await readdir(file('website/docs/src/content/docs/')))
  .filter(name => name.endsWith('.md')).map(async name => {
    const source = await readFile(file('website/docs/src/content/docs/' + name), 'utf8');
    const title = source.match(/^title: (.+)$/m)?.[1];
    if (!title) throw new Error('Missing documentation title in ' + name);
    const slug = name.slice(0, -3);
    return { title, path: slug === 'index' ? '/docs/' : '/docs/' + slug + '/' };
  }));
const sitemapEntries = ['/', ...[...guidePages, ...docsPages].map(guide => guide.path)].map(path => `  <url><loc>${site}${path}</loc></url>`).join('\n');
await writeFile(file('landing/sitemap.xml'), `<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
${sitemapEntries}
</urlset>
`);

await writeFile(file('landing/robots.txt'), `User-agent: *
Allow: /

Sitemap: ${site}/sitemap.xml
`);

const guideIndex = guidePages.map(({ title, path, description }) => `- [${title}](${site}${path}): ${description}`).join('\n');
await writeFile(file('landing/llms.txt'), `# AnnaCode

> AnnaCode is a free, MIT-licensed macOS app for a Claude Code-style workflow with compatible local and cloud models. Cloud providers may charge for API usage.

AnnaCode supports Anthropic, OpenAI, OpenAI-compatible Chat Completions endpoints, Ollama and LM Studio. Code mode needs tool calling. The workspace includes side-by-side sessions, Git worktrees, Plan mode, diffs and approvals, Live Preview, shared project context and memory, skills, supported Claude Code-style plugins, and MCP. Blastcheck compares declared file scope and current check results locally. GEPA and HALO are optional paid experiments via OpenRouter with a per-run confirmation and a separate per-chat approval. On request, a built-in independent reviewer checks the result against the original task and available evidence. Design supports sketching, a free canvas and visual HTML editing. Chats support interactive apps, diagrams, charts, OHLC candles and dashboards with shared filters.

## Product and guides

- [AnnaCode](${site}/): Product overview and workspace screenshots.
${guideIndex}
${docsPages.map(({ title, path }) => `- [${title}](${site}${path})`).join('\n')}
- [Desktop guide](${desktopGuide}): Projects, skills, MCP, browser, artifacts, and approval behavior.

## Source and releases

- [GitHub repository](${repository}): Source, MIT license, and install-from-source instructions.
- [Current macOS preview](${release}): Apple Silicon download, checksum, and first-launch notes.
`);
