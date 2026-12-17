// Runs in Chrome's isolated world on the first-party library page. The real
// library form handles login, ownership, validation and duplicate URL updates.
function review(items, message) {
    if (location.origin !== 'https://savedtrail.com') return;
    if (location.pathname !== '/library' || !document.querySelector('form[action="/library" i][method="post" i]')) {
        alert('Sign in to SavedTrail, then click the extension on the original tab again.');
        return;
    }
    const dialog = document.createElement('dialog');
    dialog.style.cssText = 'width:min(560px,92vw);padding:0;border:0;border-radius:20px;margin:auto;max-height:88vh;overflow:auto';
    const root = document.createElement('div');
    dialog.append(root);
    const shadow = root.attachShadow({mode:'closed'});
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
    cancel.onclick = () => dialog.close();
    dialog.onclose = () => dialog.remove();
    form.onsubmit = async event => {
        event.preventDefault();
        if (save.disabled) return;
        const selected = rows.filter(row => row.check.checked && !row.section.hidden);
        if (!selected.length) {
            status.textContent = 'Select at least one link.';
            return;
        }
        save.disabled = cancel.disabled = true;
        dialog.oncancel = e => e.preventDefault();
        status.textContent = '';
        try {
            const batch = selected.map(({title, context, url, section}) => {
                if (!title.value.trim() || new TextEncoder().encode(title.value).length > 500 ||
                    [...context.value].length > 4000) throw new Error('Use a title of 1–500 bytes and at most 4,000 characters of context.');
                return {section, body:new URLSearchParams({url,title:title.value,context:context.value})};
            });
            for (const [index, {section, body}] of batch.entries()) {
                save.textContent = 'Saving ' + (index + 1) + ' of ' + batch.length;
                const response = await fetch('/library', {method:'POST', body, mode:'same-origin'});
                if (!response.ok || !response.redirected || response.url !== 'https://savedtrail.com/library') {
                    throw new Error('Save stopped. Check your sign-in and retry the remaining links.');
                }
                section.hidden = true;
            }
            location.reload();
        } catch (error) {
            status.textContent = error.message;
            status.scrollIntoView({block:'center'});
            save.textContent = 'Retry';
            save.disabled = cancel.disabled = false;
            dialog.oncancel = null;
        }
    };
    document.body.append(dialog);
    dialog.showModal();
}
