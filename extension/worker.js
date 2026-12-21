importScripts('model.js','x-bookmarks.js','reddit-saved.js','background.js','browser-bookmarks.js');

// Chrome attaches the signed-in session for this permitted host. Never read
// cookies or forward the bookmark to a sign-in or other redirect target.
async function submit(fields) {
    const suffix = fields.post_id ? '/x' : fields.content ? '/content' : '';
    const endpoint = 'https://savedtrail.com/library/capture' + suffix;
    const response = await fetch(endpoint, {
        method: 'POST',
        body: new URLSearchParams(fields.content ? {...fields, page_markdown:true} : fields),
        credentials: 'include',
        redirect: 'manual',
        signal: AbortSignal.timeout(15000)
    }).catch(() => { throw new Error('Cannot reach savedtrail.com. Check your connection and extension site access.'); });
    if (response.type === 'opaqueredirect' || response.status === 401) {
        throw new Error('Sign in at savedtrail.com/library, then retry.');
    }
    if (response.status === 404 && fields.post_id) {
        throw new Error('This SavedTrail server needs an update to queue X posts. Retry after deployment.');
    }
    // Older servers and proxies may not support the larger capture body.
    if (fields.content && [404, 413].includes(response.status)) {
        const {content, ...link} = fields;
        return {...await submit(link), contentSkipped:true};
    }
    if (!response.ok) throw new Error('SavedTrail returned HTTP ' + response.status + '. Try again.');
    return response.json().catch(() => { throw new Error('Unexpected response from SavedTrail. Try again.'); });
}

// Serialize writes and debounce edits here, not in the popup: clicking away
// should not drop the last keystroke or let an older save finish last.
let writes = Promise.resolve();
const latest = new Map();
chrome.runtime.onMessage.addListener((message, sender, respond) => {
    if (sender.url !== chrome.runtime.getURL('review.html')) return;
    if (message.bookmarks) {
        importCommand(message.bookmarks).then(respond, () => respond({error:'Could not update the import.'}));
        return true;
    }
    const {items,editId} = message;
    if (!Array.isArray(items) || !items.length || items.length > 20) return;
    function enqueue() {
        writes = writes.then(async () => {
            const saved = [];
            try {
                for (const fields of items) saved.push(await submit(fields));
            } catch (error) {
                return respond({saved, error:error.message});
            }
            respond({saved});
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
