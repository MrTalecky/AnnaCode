import assert from 'node:assert/strict';
import { rolldown } from 'rolldown';

const bundle = await rolldown({ input: 'ui/transcript.ts' });
const { output: [{ code }] } = await bundle.generate({ format: 'esm' });
await bundle.close();
const { conversationMarkdown } = await import('data:text/javascript;base64,' + Buffer.from(code).toString('base64'));

const read = status => ({ kind: 'tool', name: 'web_read', input: 'SECRET', result: 'SECRET', status });
const failure = skipped => ({ kind: 'web-search-attempt', attempt: { status: 'retryable_error', skipped, detail: 'SECRET' } });
const issue = { kind: 'web-citations', issue: 'A factual line is missing a citation. SECRET', citations: [] };
const render = steps => conversationMarkdown('Sample', [{ kind: 'trace', steps }]);
const md = render([failure(false), failure(true), read('succeeded'), read('permission_denied'), issue, issue,
  { kind: 'web-citations', issue: null, citations: [{ url: 'SECRET' }] }]);
assert.match(md, /failed 1, skipped 1/);
assert.match(md, /Pages read 1, access denied 1/);
assert.match(md, /missing references 2, other issues 0, verified citations 1/);
assert.doesNotMatch(md, /SECRET/);
assert.equal(render([read('succeeded')]), '# Sample\n');
