function scenarioProbe(input, origin) {
    if (location.origin !== origin) return { retry: 'Waiting for the local preview page.' };
    const route = location.pathname + location.search + location.hash;
    if (input.action === 'assert_path') {
        return route === input.path ? { detail: 'Route matched.' } : { retry: `Current route is ${route.slice(0, 320)}` };
    }

    const visible = node => {
        const rect = node.getBoundingClientRect();
        return rect.width > 0 && rect.height > 0 && node.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true });
    };
    const text = node => (node.innerText ?? node.textContent ?? '').replace(/\s+/gu, ' ').trim();

    function locator(node) {
        const parts = [];
        for (let el = node; el; el = el.parentElement) {
            const candidates = [
                el.id && '#' + CSS.escape(el.id),
                ...['data-testid', 'name'].map(attr => {
                    const value = el.getAttribute(attr);
                    return value && el.localName + '[' + attr + '="' + CSS.escape(value) + '"]';
                }),
            ];
            const unique = candidates.find(selector => selector && document.querySelectorAll(selector).length === 1);
            if (unique) { parts.unshift(unique); break; }
            let nth = 1;
            for (let sibling = el.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
                if (sibling.localName === el.localName) nth++;
            }
            parts.unshift(CSS.escape(el.localName) + (el.parentElement ? `:nth-of-type(${nth})` : ''));
        }
        return parts.join(' > ');
    }

    if (input.action === 'describe') {
        const controls = [];
        for (const node of document.querySelectorAll('button, a[href], input, select, textarea, [role="button"], [role="link"]')) {
            if (!visible(node)) continue;
            const label = node.getAttribute('aria-label') || node.labels?.[0]?.innerText ||
                node.getAttribute('placeholder') || text(node);
            const selector = locator(node);
            if (selector.length <= 400) controls.push({ selector, label: label.slice(0, 100), tag: node.localName });
            if (controls.length === 16) break;
        }
        return { detail: JSON.stringify({ route: route.slice(0, 320), controls }) };
    }

    let matches;
    try { matches = document.querySelectorAll(input.selector); }
    catch { return { error: 'Invalid CSS selector.' }; }
    if (matches.length === 0) return { retry: 'No matching element.' };
    if (matches.length !== 1) return { retry: `Selector matched ${matches.length} elements. Use a unique selector.` };
    const node = matches[0];
    if (!visible(node)) return { retry: 'The matching element is hidden.' };
    if (input.action === 'assert_visible' || input.action === 'assert_text') {
        node.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    }
    if (input.action === 'assert_visible') return { detail: 'Element is visible.' };
    if (input.action === 'assert_text') {
        const actual = text(node);
        return actual.includes(input.text.replace(/\s+/gu, ' ').trim()) ? { detail: 'Expected text matched.' } :
            { retry: `Visible text: ${actual.slice(0, 220) || '(empty)'}` };
    }

    if (node.matches(':disabled') || node.closest('[inert], [aria-disabled="true"]')) return { retry: 'The element is disabled.' };

    if (input.action === 'select') {
        if (!(node instanceof HTMLSelectElement) || node.multiple) return { error: 'Select requires a single-choice select element.' };
        const option = Array.from(node.options).find(option => option.value === input.value && !option.matches(':disabled'));
        if (!option) return { retry: 'The requested option is unavailable.' };
        node.value = input.value;
        node.dispatchEvent(new Event('input', { bubbles: true }));
        node.dispatchEvent(new Event('change', { bubbles: true }));
        return node.value === input.value ? { detail: 'Option selected.' } : { error: 'The application reverted the selected option.' };
    }

    if (input.action.startsWith('fill')) {
        const field = node instanceof HTMLTextAreaElement || node instanceof HTMLInputElement &&
            ['text', 'search', 'email', 'tel', 'url', 'password', 'number'].includes(node.type);
        if (!field || node.readOnly) return { error: 'Fill requires an editable text field or textarea.' };
        if (input.action === 'fill_focus') return { focused: document.activeElement === node };
        if (input.action === 'fill_verify') return { matches: node.value === input.value };
    }

    const link = node.closest('a[href]');
    const submit = node.closest('button:not([type]), button[type="submit"], input[type="submit"], input[type="image"]');
    const form = submit?.form;
    const target = link || form
        ? link?.target || submit?.formTarget || form?.target || document.querySelector('base[target]')?.target
        : null;
    if (node.closest('input[type="file"], a[download]') || (target && target.toLowerCase() !== '_self')) {
        return { error: 'File uploads, downloads and new tabs are outside preview scenarios.' };
    }
    const destination = link?.href || (submit?.hasAttribute('formaction') ? submit.formAction : form?.action);
    if (input.action === 'click' && destination) {
        const requested = new URL(destination, location.href);
        if (requested.origin !== origin) {
            return { error: 'The action leaves the local preview origin.', blocked_destination: requested.origin };
        }
    }
    node.scrollIntoView({ block: 'center', inline: 'nearest', behavior: 'instant' });
    const rect = node.getBoundingClientRect();
    const x = (Math.max(0, rect.left) + Math.min(innerWidth, rect.right)) / 2;
    const y = (Math.max(0, rect.top) + Math.min(innerHeight, rect.bottom)) / 2;
    const hit = document.elementFromPoint(x, y);
    if (!hit || !node.contains(hit)) return { retry: 'The element is outside the viewport or covered by another element.' };
    return { point: { x, y } };
}
