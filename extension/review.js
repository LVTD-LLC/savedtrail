function review(items, message) {
    const main = document.querySelector('main');
    main.replaceChildren();
    function add(parent, tag, text = '') {
        const node = document.createElement(tag);
        node.textContent = text;
        parent.append(node);
        return node;
    }
    add(main, 'style', `
        form {background:#fff;color:#161616;padding:16px;font:14px/1.5 system-ui}
        h2 {margin:0;letter-spacing:-.04em;font-size:20px}
        p,small {color:#565656;overflow-wrap:anywhere}
        section {border-top:1px solid #ddd;padding:6px 0}
        label {display:block;font-weight:600;margin-top:8px}
        input:not([type=checkbox]),textarea {display:block;box-sizing:border-box;width:100%;padding:10px;
            font:400 15px/1.4 system-ui;border:1px solid #bbb;border-radius:8px;color:#151515;background:white}
        input[type=checkbox] {accent-color:#111}
        footer {position:sticky;bottom:0;background:white;display:flex;gap:8px;padding:10px 0 2px}
        button {cursor:pointer;background:#111;color:white;border:0;border-radius:30px;font:600 14px system-ui;padding:12px 20px}
        button[type=button] {background:#eee;color:#111}
        button:disabled {opacity:.5}
        output {display:block;color:#9e2800;overflow-wrap:anywhere}
    `);
    const form = add(main, 'form');
    add(form, 'h2', items.length > 1 ? 'Review ' + items.length + ' bookmarks' : 'Save to SavedTrail');
    add(form, 'p', message || 'Saving updates the title. Leave context blank to keep existing notes.');
    const rows = items.map(item => {
        const section = add(form, 'section');
        const label = add(section, 'label');
        const check = add(label, 'input');
        check.type = 'checkbox';
        check.checked = true;
        check.hidden = items.length === 1;
        label.append(' ' + item.url);
        label.style.overflowWrap = 'anywhere';
        const title = add(add(section, 'label', 'Title'), 'input');
        title.value = item.title;
        const context = add(add(section, 'label', 'Context'), 'textarea');
        context.value = item.context;
        context.rows = 3;
        context.placeholder = 'Why save this?';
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
            save.textContent = 'Saving…';
            const result = await chrome.runtime.sendMessage(batch.map(row => row.body));
            if (!result) throw new Error('Check your library before retrying.');
            for (const row of batch.slice(0, result.saved)) row.section.hidden = true;
            if (result.error) throw new Error(result.error);
            form.replaceChildren();
            add(form, 'h2', 'Saved to your library ✓');
            setTimeout(() => window.close(), 1100);
        } catch (error) {
            status.textContent = error.message;
            status.scrollIntoView({block:'center'});
            save.textContent = 'Retry';
            save.disabled = cancel.disabled = false;

        }
    };
}

async function preview() {
    try {
        const [tab] = await chrome.tabs.query({active:true, currentWindow:true});
        review(await capture(tab));
    } catch (error) {
        review([], error.message);
    }
}

preview();
