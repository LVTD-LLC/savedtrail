const main = document.querySelector('main');
const footer = document.querySelector('footer');
const rows = new Map();

function status() {
    const states = [...rows.values()];
    const error = states.find(row => row.error)?.error;
    footer.className = error ? 'error' : '';
    footer.textContent = error || (states.some(row => row.pending) ? 'Saving…' :
        (rows.size === 1 ? '✓ Saved · Edits save automatically' : '✓ Saved ' + rows.size + ' bookmarks'));
}

function editor(item, saved) {
    const row = {pending:false, error:null};
    const editId = crypto.randomUUID();
    rows.set(editId, row);
    const section = document.createElement('section');
    const link = document.createElement('small');
    link.textContent = link.title = item.url;
    section.append(link);
    function field(name, tag, value) {
        const label = document.createElement('label');
        label.textContent = name;
        const el = document.createElement(tag);
        el.value = value;
        label.append(el);
        section.append(label);
        return el;
    }
    const title = field('Title', 'input', saved.title);
    const context = field('Context', 'textarea', saved.context);
    context.rows = 3;
    context.placeholder = 'Why save this?';
    main.append(section);
    let version = 0;
    const edits = {};
    section.oninput = async event => {
        const revision = ++version;
        const key = event.target === title ? 'edit_title' : 'edit_context';
        edits[key] = event.target.value;
        row.pending = false;
        if (!title.value.trim() || new TextEncoder().encode(title.value).length > 500 ||
            [...context.value].length > 4000) {
            row.error = 'Edit not saved. Use a title of 1–500 bytes and context up to 4,000 characters.';
            status();
            return;
        }
        row.error = null;
        row.pending = true;
        status();
        try {
            const reply = await chrome.runtime.sendMessage({editId, items:[{...item,...edits}]});
            if (version === revision) row.error = reply.error;
        } catch {
            if (version === revision) row.error = 'Edit not confirmed. Check your library.';
        }
        if (version === revision) {
            row.pending = false;
            status();
        }
    };
}

async function start() {
    try {
        const [tab] = await chrome.tabs.query({active:true, currentWindow:true});
        const items = await capture(tab);
        if (!items.length) {
            const {importTab,lastImport} = await chrome.storage.session.get(['importTab','lastImport']);
            const access = {origins:['https://x.com/*']};
            const granted = await chrome.permissions.contains(access);
            footer.textContent = 'Your current page stays still. Opening the import tab pauses scrolling. Close that tab to stop.';
            const info = document.createElement('p');
            if (lastImport && !importTab) {
                const summary = document.createElement('p');
                summary.textContent = lastImport.confirmed
                    ? 'Last import · ' + lastImport.confirmed + ' confirmed · ' + lastImport.dated + ' save dates found'
                    : 'No bookmarks loaded last time. Check X and retry.';
                main.append(summary);
            }
            if (importTab) {
                info.textContent = await chrome.tabs.sendMessage(importTab.id,{historyStatus:true},{frameId:0})
                    .catch(() => null) || 'A bookmark import is already open.';
            } else {
                info.textContent = 'SavedTrail uses a temporary background tab to save X bookmarks from the top, including text and estimated save dates when available. Allow access to x.com to start.';
            }
            const button = document.createElement('button');
            button.textContent = importTab ? 'View import' : 'Start background import';
            button.onclick = async () => {
                button.disabled = true;
                try {
                    if (importTab) {
                        await chrome.tabs.update(importTab.id,{active:true});
                        return window.close();
                    }
                    if (!await chrome.permissions.request(access)) throw new Error('Allow temporary X access to import bookmarks.');
                    footer.textContent = 'Starting background import…';
                    const reply = await chrome.runtime.sendMessage({startHistory:{tabId:tab.id,release:!granted}});
                    if (!reply?.started) throw new Error(reply?.error || 'Could not start the import.');
                    window.close();
                } catch (error) {
                    footer.textContent = error.message;
                    button.disabled = false;
                }
            };
            main.append(info, button);
            return;
        }
        if (items.length > 1) footer.textContent = 'Saving ' + items.length + ' bookmarks…';
        const {saved, error} = await chrome.runtime.sendMessage({items});
        if (error) throw new Error('Saved ' + saved.length + ' of ' + items.length + '. ' + error);
        saved.forEach((value, i) => editor(items[i], value));
        status();
    } catch (error) {
        footer.className = 'error';
        footer.textContent = error.message;
    }
}
start();
