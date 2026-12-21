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

function editor({content, ...item}, saved) {
    const row = {pending:false, error:null};
    const editId = crypto.randomUUID();
    rows.set(editId, row);
    const section = document.createElement('section');
    const link = document.createElement('small');
    link.textContent = link.title = item.url;
    section.append(link);
    const note = document.createElement('small');
    if (item.post_id) {
        note.textContent = 'FxTwitter receives the post ID to fetch public text.';
    } else if (content && !saved.contentSkipped) {
        note.textContent = [...content].length === 10000 || content.endsWith('\n\n…') ?
            'Page text shortened to fit the 10,000-character limit.' : 'Page text included as Markdown.';
    } else {
        note.textContent = 'No page text captured.';
    }
    section.append(note);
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

// What the popup says for each background import. X needs its anti-CSRF
// cookie and public web files; Reddit only needs the signed-in listing.
const redditAccess = 'https://www.reddit.com/*';
const imports = {
    x:{labels:{running:'Importing X bookmarks',complete:'Links saved. Check your library for post text'},
        intro:'Save all X bookmark links and dates. SavedTrail sends post IDs to FxTwitter to fetch public content in the background.',
        closing:'You can close X and this popup. Keep Chrome open.',
        reopen:'Open X History → Bookmarks to start another import.',
        permission:'Allow temporary access to X, its public web files and cookies. SavedTrail reads only X’s anti-CSRF cookie.'},
    reddit:{labels:{running:'Importing Reddit saved items',complete:'Saved posts and comments imported'},
        intro:'Save your Reddit saved posts with their top comments, and saved comments. About one post a second. Reddit lists only your most recent saves, about 1,000.',
        closing:'You can close Reddit and this popup. Keep Chrome open.',
        reopen:'Open your Reddit Saved page to start another import.',
        permission:'Allow temporary access to reddit.com. Chrome supplies your Reddit sign-in. SavedTrail never reads Reddit cookies.'}
};

async function importPanel(tab, initial) {
    const manifest = chrome.runtime.getManifest();
    const access = {
        x:{permissions:['cookies'],origins:manifest.optional_host_permissions.filter(origin=>origin !== redditAccess)},
        reddit:{permissions:[],origins:[redditAccess]}
    };
    const panel = document.createElement('section');
    const redditUser = redditSaved(tab.url || '');
    const history = redditUser !== null || /^https:\/\/x\.com\/i\/(history|bookmarks)\/?([?#]|$)/.test(tab.url || '');
    const info = document.createElement('p');
    info.setAttribute('role','status');
    const controls = document.createElement('div');
    panel.append(info,controls);
    main.append(panel);
    let version = 0;
    async function render(state) {
        const revision = ++version;
        const running = state?.phase === 'running';
        const resumable = state?.phase === 'paused' || state?.phase === 'failed';
        // An unfinished import keeps its own source. Otherwise this tab decides,
        // and the result of another source's earlier import is not its status.
        const here = redditUser !== null ? 'reddit' : 'x';
        const source = running || resumable || !history ? state?.source || 'x' : here;
        if (state && (state.source || 'x') !== source) state = undefined;
        const phase = state?.phase;
        const text = imports[source];
        const labels = {paused:'Paused',failed:'Import interrupted',stopped:'Import stopped',error:'Unable to start',...text.labels};
        info.textContent = !state ? text.intro : labels[phase] + ' · ' + state.confirmed +
            (source === 'x' ? ' confirmed · ' + state.dated + ' save dates found. ' : ' saved. ') + state.message;
        footer.className = state?.message ? 'error' : '';
        footer.textContent = running ? text.closing : !resumable && !history && state ? text.reopen : text.permission;
        controls.replaceChildren();
        const allowed = await chrome.permissions.getAll();
        if (revision !== version) return;
        const grant = {
            origins:access[source].origins.filter(origin=>!allowed.origins.includes(origin)),
            permissions:access[source].permissions.filter(name=>!allowed.permissions.includes(name))
        };
        function button(label, action) {
            const button = document.createElement('button');
            button.textContent = label;
            button.onclick = async () => {
                button.disabled = true;
                try {
                    const needsAccess = action === 'start' || action === 'resume';
                    if (needsAccess && !await chrome.permissions.request(access[source])) {
                        throw new Error('Allow temporary access to start the import.');
                    }
                    const origin = action === 'start' && source === 'reddit' ? {source,user:redditUser} : {};
                    const result = await chrome.runtime.sendMessage({bookmarks:{action,tabId:tab.id,grant,...origin}});
                    if (!result?.ok) throw new Error(result?.error || 'Could not change the import.');
                } catch (error) {
                    footer.textContent = error.message;
                    button.disabled = false;
                }
            };
            controls.append(button);
        }
        if (running || resumable) {
            button(running ? 'Pause' : 'Resume',running ? 'pause' : 'resume');
            button('Stop','stop');
        } else if (history || !state) {
            button('Start background import','start');
        }
        if (!history && state) {
            const save = document.createElement('button');
            save.textContent = 'Save this page';
            save.onclick = () => {
                chrome.storage.onChanged.removeListener(update);
                panel.remove();
                void start(true);
            };
            controls.append(save);
        }
    }
    function update(changes,area) {
        if (area === 'session' && changes.importStatus) void render(changes.importStatus.newValue);
    }
    chrome.storage.onChanged.addListener(update);
    await render(initial);
}

async function start(savePage = false) {
    try {
        const [tab] = await chrome.tabs.query({active:true, currentWindow:true});
        const {importStatus} = await chrome.storage.session.get('importStatus');
        const finished = ['complete','error'].includes(importStatus?.phase);
        if (!savePage && (['running','failed','paused'].includes(importStatus?.phase) ||
            (finished && await chrome.action.getBadgeText({})))) {
            if (finished) await chrome.action.setBadgeText({text:''});
            return await importPanel(tab,importStatus);
        }
        const items = await capture(tab);
        if (!items.length) return await importPanel(tab,importStatus);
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
