// Deploy as an Edge Function with JWT verification enabled.
// Clients use the project's public anon key. Only the server uses the service key.
const origins = new Set(['https://annacode.dev', 'https://annacode.onrender.com']);
const pages = new Set(['/', '/download/', '/docs/local-models/', '/docs/parallel-sessions/', '/privacy/']);
const id = /^[0-9a-f]{32}$/;
const version = /^\d{1,3}\.\d{1,3}\.\d{1,3}$/;

export function validate(value: unknown): Record<string, string> | null {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return null;
  const data = value as Record<string, unknown>;
  const keys = ['source', 'event', 'event_id', 'installation', 'version', 'activation_kind', 'page'];
  if (Object.keys(data).some(key => !keys.includes(key))) return null;
  if (typeof data.event_id !== 'string' || !id.test(data.event_id)
    || typeof data.installation !== 'string' || !id.test(data.installation)) return null;
  if (data.source === 'app') {
    if (!['app_activation', 'app_launch'].includes(String(data.event))
      || typeof data.version !== 'string' || !version.test(data.version)
      || !['new', 'existing'].includes(String(data.activation_kind)) || data.page !== undefined) return null;
  } else if (data.source === 'web') {
    if (!['page_view', 'download_click'].includes(String(data.event))
      || typeof data.page !== 'string' || !pages.has(data.page)
      || data.version !== undefined || data.activation_kind !== undefined) return null;
  } else return null;
  return data as Record<string, string>;
}

Deno.serve(async request => {
  const origin = request.headers.get('origin');
  const headers: Record<string, string> = {
    'Cache-Control': 'no-store',
    'Access-Control-Allow-Headers': 'authorization, apikey, content-type',
    'Access-Control-Allow-Methods': 'POST, OPTIONS',
    'Vary': 'Origin',
  };
  if (origin && origins.has(origin)) headers['Access-Control-Allow-Origin'] = origin;
  if (origin && !origins.has(origin)) return new Response(null, { status: 403, headers });
  if (request.method === 'OPTIONS') return new Response(null, { status: 204, headers });
  if (request.method !== 'POST') return new Response(null, { status: 405, headers });
  if (request.headers.get('dnt') === '1' || request.headers.get('sec-gpc') === '1') {
    return new Response(null, { status: 204, headers });
  }
  // Read no more than 1 KiB, even when content-length is omitted.
  const reader = request.body?.getReader();
  if (!reader) return new Response(null, { status: 400, headers });
  const chunks: Uint8Array[] = [];
  let length = 0;
  while (true) {
    const { done, value } = await reader.read();
    if (done) break;
    length += value.byteLength;
    if (length > 1024) {
      await reader.cancel();
      return new Response(null, { status: 413, headers });
    }
    chunks.push(value);
  }
  let payload;
  try { payload = validate(JSON.parse(chunks.map(chunk => new TextDecoder().decode(chunk)).join(''))); }
  catch { return new Response(null, { status: 400, headers }); }
  if (!payload) return new Response(null, { status: 400, headers });
  try {
    const url = Deno.env.get('SUPABASE_URL');
    const secrets = JSON.parse(Deno.env.get('SUPABASE_SECRET_KEYS') || '{}');
    const key = secrets.default || Deno.env.get('SUPABASE_SERVICE_ROLE_KEY');
    if (!url || !key) return new Response(null, { status: 503, headers });
    const response = await fetch(url + '/rest/v1/rpc/record_annacode_event', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'apikey': key,
        ...(key.startsWith('eyJ') ? { 'Authorization': 'Bearer ' + key } : {}) },
      body: JSON.stringify({ payload }),
      signal: AbortSignal.timeout(4000),
    });
    return new Response(null, { status: response.ok ? 204 : 503, headers });
  } catch {
    return new Response(null, { status: 503, headers });
  }
});
