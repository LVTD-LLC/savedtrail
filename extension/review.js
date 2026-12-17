// Reuse an existing library when possible. Never navigate or close a user's tab.
const libraryURL = 'https://savedtrail.com/library';
async function withLibrary(run) {
    const [existing] = await chrome.tabs.query({url:libraryURL, currentWindow:true});
    const tab = existing || await chrome.tabs.create({url:libraryURL, active:false});
    try {
        for (let attempt = 0; attempt < 80; attempt++) {
            const current = await chrome.tabs.get(tab.id);
            if (current.url === libraryURL) {
                const [check] = await chrome.scripting.executeScript({
                    target:{tabId:tab.id},
                    func: () => !!document.querySelector('form[action="/library"][method="post" i]'),
                    injectImmediately:true
                });
                if (check.result) return await run(tab.id, check.documentId);
            }
            if (current.status === 'complete' && current.url?.startsWith('https://savedtrail.com/sign-in')) {
                throw new Error('Sign in using Open library, then return here and retry.');
            }
            await new Promise(resolve => setTimeout(resolve, 150));
        }
        throw new Error('Could not load SavedTrail. Open the library above, check your sign-in, then retry.');
    } finally {
        if (!existing) {
            const current = await chrome.tabs.get(tab.id).catch(() => null);
            if (current && !current.active && current.url === libraryURL) await chrome.tabs.remove(tab.id);
        }
    }
}

// Use the existing same-origin form endpoint. Only inject into the document
// that passed the sign-in check, even if the user navigates mid-batch.
async function submit(tabId, documentId, fields) {
    const [reply] = await chrome.scripting.executeScript({
        target: {tabId, documentIds:[documentId]},
        args: [fields],
        func: async data => {
            if (location.href !== 'https://savedtrail.com/library') return false;
            const response = await fetch('/library', {
                method:'POST', body:new URLSearchParams(data), mode:'same-origin',
                signal: AbortSignal.timeout(15000)
            });
            return response.ok && response.redirected && response.url === location.href;
        }
    });
    if (!reply?.result) throw new Error('Could not confirm the save. Check the library before retrying.');
}

function review(items, message) {
    const shadow = document.querySelector('main');
    shadow.replaceChildren();
    function add(parent, tag, text = '') {
        const node = document.createElement(tag);
        node.textContent = text;
        parent.append(node);
        return node;
    }
    add(shadow, 'style', `
        form {background:#fff;color:#161616;padding:24px;font:14px/1.5 system-ui}
        h2 {margin:0;letter-spacing:-.04em;font-size:26px}
        p,small {color:#565656;overflow-wrap:anywhere}
        section {border-top:1px solid #ddd;padding:16px 0}
        label {display:block;font-weight:600;margin-top:8px}
        input:not([type=checkbox]),textarea {display:block;box-sizing:border-box;width:100%;padding:10px;
            font:400 15px/1.4 system-ui;border:1px solid #bbb;border-radius:8px;color:#151515;background:white}
        input[type=checkbox] {accent-color:#111}
        footer {position:sticky;bottom:0;background:white;display:flex;gap:8px;padding:12px 0}
        button {cursor:pointer;background:#111;color:white;border:0;border-radius:30px;font:600 14px system-ui;padding:12px 20px}
        button[type=button] {background:#eee;color:#111}
        button:disabled {opacity:.5}
        output {display:block;color:#9e2800}
    `);
    const form = add(shadow, 'form');
    add(form, 'h2', items.length > 1 ? 'Review ' + items.length + ' bookmarks' : 'Save to SavedTrail');
    add(form, 'p', message || 'Existing link? Saving replaces its title. Clear the context field to keep your previous notes; otherwise the new context replaces them.');
    const rows = items.map(item => {
        const section = add(form, 'section');
        const label = add(section, 'label');
        const check = add(label, 'input');
        check.type = 'checkbox';
        check.checked = true;
        label.append(' ' + item.url);
        label.style.overflowWrap = 'anywhere';
        const title = add(add(section, 'label', 'Title'), 'input');
        title.value = item.title;
        const context = add(add(section, 'label', 'Context'), 'textarea');
        context.value = item.context;
        context.rows = item.context ? 4 : 2;
        return {section, check, title, context, url:item.url};
    });
    const status = add(form, 'output');
    const footer = add(form, 'footer');
    const save = add(footer, 'button', 'Save to library');
    save.hidden = !items.length;
    const cancel = add(footer, 'button', message ? 'Close' : 'Cancel');
    cancel.type = 'button';
    cancel.onclick = () => window.close();

    form.onsubmit = async event => {
        event.preventDefault();
        if (save.disabled) return;
        const selected = rows.filter(row => row.check.checked && !row.section.hidden);
        if (!selected.length) {
            status.textContent = 'Select at least one link.';
            return;
        }
        save.disabled = cancel.disabled = true;

        status.textContent = '';
        try {
            const batch = selected.map(({title, context, url, section}) => {
                if (!title.value.trim() || new TextEncoder().encode(title.value).length > 500 ||
                    [...context.value].length > 4000) throw new Error('Use a title of 1–500 bytes and at most 4,000 characters of context.');
                return {section, body:{url,title:title.value,context:context.value}};
            });
            save.textContent = 'Connecting…';
            await withLibrary(async (tabId, documentId) => {
                for (const [index, {section, body}] of batch.entries()) {
                    save.textContent = 'Saving ' + (index + 1) + ' of ' + batch.length;
                    await submit(tabId, documentId, body);
                    section.hidden = true;
                }
            });
            form.replaceChildren();
            add(form, 'h2', 'Saved to your library');
            add(form, 'p', 'Refresh any open library tabs to see your changes.');
            const close = add(form, 'button', 'Done');
            close.type = 'button';
            close.onclick = () => window.close();
        } catch (error) {
            status.textContent = error.message;
            status.scrollIntoView({block:'center'});
            save.textContent = 'Retry';
            save.disabled = cancel.disabled = false;

        }
    };
}

chrome.runtime.sendMessage(location.hash.slice(1)).catch(() => null).then(result => {
    review(result?.items || [], result?.message || (result ? '' : 'Selection expired. Click SavedTrail on the original tab again.'));
});
