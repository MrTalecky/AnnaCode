(() => {
  if (document.readyState !== 'complete' || !document.body) return '';
  const root = document.getElementById('root') || document.body;
  if (!root.innerText.trim() && !root.querySelector('img,svg,canvas,input,button')) return '';
  const copy = document.documentElement.cloneNode(true);
  copy.querySelectorAll('script,iframe,object,embed,noscript,template').forEach((n) => n.remove());
  const styles = document.querySelectorAll('style');
  copy.querySelectorAll('style').forEach((el, i) => {
    const sheet = styles[i]?.sheet;
    if (sheet) el.textContent = Array.from(sheet.cssRules, (r) => r.cssText).join('\n');
  });
  const icons = document.querySelectorAll('svg');
  copy.querySelectorAll('svg').forEach((el, i) => {
    const cs = getComputedStyle(icons[i]);
    el.setAttribute('width', cs.width);
    el.setAttribute('height', cs.height);
    el.setAttribute('color', cs.color);
  });
  return copy.outerHTML;
})();
