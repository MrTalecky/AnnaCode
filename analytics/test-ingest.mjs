import assert from 'node:assert/strict';
let handler;
globalThis.Deno = {
  serve: value => { handler = value; },
  env: { get: name => ({ SUPABASE_URL: 'https://db.example', SUPABASE_SERVICE_ROLE_KEY: 'server-test-key' })[name] },
};
await import('./ingest.ts');
const payload = { source: 'app', event: 'app_launch', event_id: 'a'.repeat(32), installation: 'b'.repeat(32), version: '0.1.6', activation_kind: 'new' };
const received = [];
globalThis.fetch = async (url, options) => {
  received.push({ url, options });
  return new Response(null, { status: 204 });
};
const send = async (value, headers = {}) => handler(new Request('https://collector.example', {
  method: 'POST', headers: { 'Content-Type': 'application/json', ...headers }, body: JSON.stringify(value),
}));
assert.equal((await send(payload)).status, 204);
assert.equal(received.length, 1);
assert.deepEqual(JSON.parse(received[0].options.body), { payload });
assert.equal((await send({ ...payload, prompt: 'must never be stored' })).status, 400);
assert.equal((await send({ ...payload, installation: 'not-an-id' })).status, 400);
assert.equal((await send({ ...payload, event: 'unknown' })).status, 400);
assert.equal((await send(payload, { Origin: 'https://other.example' })).status, 403);
assert.equal((await send(payload, { DNT: '1' })).status, 204);
assert.equal((await send({ ...payload, more: 'x'.repeat(1024) })).status, 413);
assert.equal(received.length, 1);
const web = { source: 'web', event: 'download_click', event_id: 'c'.repeat(32), installation: 'd'.repeat(32), page: '/download/' };
assert.equal((await send(web, { Origin: 'https://annacode.dev' })).status, 204);
assert.equal((await send({ ...web, page: '/download/?private=value' })).status, 400);
assert.equal((await handler(new Request('https://collector.example'))).status, 405);
globalThis.fetch = async () => { throw new Error('Database offline'); };
assert.equal((await send(payload)).status, 503);
console.log('Collector validation, privacy fields, CORS, payload limit and unavailable database: passed');
