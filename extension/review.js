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
            footer.textContent = 'Check that Bookmarks is selected. You can switch tabs after starting. Leave this X tab open and return here to check progress.';
            const info = document.createElement('p');
            info.textContent = 'SavedTrail will scroll down automatically from here and save each post’s link and visible text. Start at the top for your full history.';
            const button = document.createElement('button');
            button.textContent = 'I’m on Bookmarks — start import';
            button.onclick = async () => {
                button.disabled = true;
                try {
                    const [frame] = await chrome.scripting.executeScript({
                        target:{tabId:tab.id}, files:['model.js','history.js']
                    });
                    if (!frame?.result) throw new Error();
                    window.close();
                } catch {
                    footer.textContent = 'Open X Bookmarks and try again.';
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
