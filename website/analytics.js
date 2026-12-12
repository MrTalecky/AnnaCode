import { analyticsConfig } from './analytics-config.js';

const preferenceKey = 'annacode/anonymous-statistics/v1';
const pages = new Set(['/', '/download/', '/docs/', '/docs/blastcheck/', '/docs/local-models/', '/docs/parallel-sessions/', '/privacy/']);
const hosts = new Set(['annacode.dev', 'annacode.onrender.com']);
const idPattern = /^[0-9a-f]{32}$/;

function randomId() {
  return Array.from(crypto.getRandomValues(new Uint8Array(16)), byte => byte.toString(16).padStart(2, '0')).join('');
}

export function installAnalytics(config, environment = window) {
  const { document, navigator, location } = environment;
  let localStorage;
  try { localStorage = environment.localStorage; } catch { return; }
  if (!hosts.has(location.hostname) || navigator.webdriver) return;
  const page = location.pathname;
  if (!pages.has(page)) return;
  let preference;
  try { preference = JSON.parse(localStorage.getItem(preferenceKey) || 'null'); }
  catch { preference = null; }
  if (!preference || typeof preference.enabled !== 'boolean') preference = { enabled: true };
  if (typeof preference.installation !== 'string' || !idPattern.test(preference.installation)) {
    preference.installation = randomId();
  }
  const blocked = () => navigator.doNotTrack === '1' || navigator.globalPrivacyControl === true;
  function save() {
    try { localStorage.setItem(preferenceKey, JSON.stringify(preference)); return true; }
    catch { return false; }
  }
  function send(event) {
    try {
      const saved = JSON.parse(localStorage.getItem(preferenceKey) || 'null');
      if (saved && saved.enabled === false) preference.enabled = false;
    } catch { return; }
    if (!preference.enabled || blocked() || !config.endpoint?.startsWith('https://') || !config.publicKey) return;
    if (!save()) return;
    void environment.fetch(config.endpoint, {
      method: 'POST', credentials: 'omit', keepalive: true, referrerPolicy: 'no-referrer',
      headers: { 'Content-Type': 'application/json', 'apikey': config.publicKey, 'Authorization': 'Bearer ' + config.publicKey },
      body: JSON.stringify({ source: 'web', event, event_id: randomId(), installation: preference.installation, page }),
    }).catch(() => {});
  }
  send('page_view');
  document.addEventListener('click', event => {
    const link = event.target instanceof Element ? event.target.closest('a[href]') : null;
    if (!link || event.defaultPrevented) return;
    const url = new URL(link.href, location.href);
    if (url.hostname === 'github.com' && /^\/MrTalecky\/AnnaCode\/releases\/download\/v\d+\.\d+\.\d+\/AnnaCode_[^/]+\.dmg$/.test(url.pathname)) {
      send('download_click');
    }
  });
  const footer = document.querySelector('footer');
  if (footer) {
    const control = document.createElement('button');
    control.type = 'button';
    control.className = 'analytics-toggle';
    const refresh = () => {
      control.textContent = blocked() ? 'Anonymous statistics blocked by browser' : 'Anonymous statistics ' + (preference.enabled ? 'on' : 'off');
      control.setAttribute('aria-pressed', String(preference.enabled && !blocked()));
      control.disabled = blocked();
      control.title = 'Counts visits and download clicks with a random browser ID. See Privacy for details.';
    };
    refresh();
    environment.addEventListener('storage', event => {
      if (event.key !== preferenceKey) return;
      try {
        const saved = JSON.parse(event.newValue || 'null');
        if (saved && typeof saved.enabled === 'boolean') {
          preference.enabled = saved.enabled;
          refresh();
        }
      } catch {}
    });
    control.addEventListener('click', () => {
      preference.enabled = !preference.enabled;
      if (!save()) {
        preference.enabled = false;
        control.textContent = 'Could not save statistics preference';
        return;
      }
      refresh();
    });
    footer.append(control);
  }
}

if (typeof window !== 'undefined') installAnalytics(analyticsConfig);
