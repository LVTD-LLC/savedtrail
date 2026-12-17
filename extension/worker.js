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
                throw new Error('Sign in via Open library, then reopen SavedTrail on the original page.');
            }
            await new Promise(resolve => setTimeout(resolve, 150));
        }
        throw new Error('Could not load SavedTrail. Open the library above, check your sign-in, then retry.');
    } finally {
        if (!existing) {
            const current = await chrome.tabs.get(tab.id).catch(() => null);
            if (current && !current.active && (current.url === libraryURL || current.url?.startsWith('https://savedtrail.com/sign-in'))) {
                await chrome.tabs.remove(tab.id).catch(() => {});
            }
        }
    }
}

// The server preserves an existing bookmark unless an edit is explicit.
async function submit(tabId, documentId, fields) {
    const [reply] = await chrome.scripting.executeScript({
        target: {tabId, documentIds:[documentId]},
        args: [fields],
        func: async data => {
            if (location.href !== 'https://savedtrail.com/library') return null;
            const response = await fetch('/library/capture', {
                method:'POST', body:new URLSearchParams(data), mode:'same-origin',
                signal: AbortSignal.timeout(15000), redirect:'error'
            });
            return response.ok ? response.json() : null;
        }
    });
    if (!reply?.result) throw new Error('Save not confirmed. Check your library or sign in again.');
    return reply.result;
}

// Serialize writes and debounce edits here, not in the popup: clicking away
// should not drop the last keystroke or let an older save finish last.
let writes = Promise.resolve();
const latest = new Map();
chrome.runtime.onMessage.addListener(({items, editId}, sender, respond) => {
    if (sender.url !== chrome.runtime.getURL('review.html') ||
        !Array.isArray(items) || !items.length || items.length > 20) return;
    function enqueue() {
        writes = writes.then(async () => {
            const saved = [];
            try {
                await withLibrary(async (tabId, documentId) => {
                    for (const fields of items) saved.push(await submit(tabId, documentId, fields));
                });
                respond({saved});
            } catch (error) {
                respond({saved, error:error.message});
            }
        }).catch(() => {}); // The popup may already be closed.
    }
    if (editId) {
        const previous = latest.get(editId);
        if (previous) {
            clearTimeout(previous.timer);
            previous.respond({superseded:true});
        }
        const timer = setTimeout(() => {
            latest.delete(editId);
            enqueue();
        }, 450);
        latest.set(editId, {timer, respond});
    } else {
        enqueue();
    }
    return true;
});
