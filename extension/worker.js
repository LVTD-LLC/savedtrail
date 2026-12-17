importScripts('model.js','background.js');

// Content scripts may submit X permalinks only. Never return library data
// to the source tab or allow edit fields through this channel.
function historySender(sender) {
    if (!sender.tab || sender.frameId !== 0 || !URL.canParse(sender.url)) return false;
    // On X's client-side navigation sender.url can still be /home. Chrome's
    // tab URL reflects the current route. Never accept a change of origin.
    const current = sender.tab.url ?? sender.url;
    return /^https:\/\/(?:(?:www|mobile)\.)?(?:x|twitter)\.com\/i\/(?:bookmarks|history)(?:\/|[?#]|$)/.test(current) &&
        new URL(current).origin === new URL(sender.url).origin;
}

function historyItems(sender, posts) {
    if (!historySender(sender) || !Array.isArray(posts) || !posts.length || posts.length > 10) return null;
    const items = [];
    for (const post of posts) {
        const url = postLink(post?.url);
        if (!url || typeof post.text !== 'string' || post.text.length > 20000 || [...post.text].length > 10000) return null;
        items.push(preparePost(url, post.text));
    }
    return items;
}

// Chrome attaches the signed-in session for this permitted host. Never read
// cookies or forward the bookmark to a sign-in or other redirect target.
async function submit(fields) {
    const endpoint = 'https://savedtrail.com/library/capture' + (fields.content ? '/content' : '');
    const response = await fetch(endpoint, {
        method: 'POST',
        body: new URLSearchParams(fields),
        credentials: 'include',
        redirect: 'manual',
        signal: AbortSignal.timeout(15000)
    }).catch(() => { throw new Error('Cannot reach savedtrail.com. Check your connection and extension site access.'); });
    if (response.type === 'opaqueredirect' || response.status === 401) {
        throw new Error('Sign in at savedtrail.com/library, then retry.');
    }
    if (response.status === 404 && fields.content) {
        throw new Error('This SavedTrail server needs an update to store imported text. Retry after deployment.');
    }
    if (!response.ok) throw new Error('SavedTrail returned HTTP ' + response.status + '. Try again.');
    return response.json().catch(() => { throw new Error('Unexpected response from SavedTrail. Try again.'); });
}

// Serialize writes and debounce edits here, not in the popup: clicking away
// should not drop the last keystroke or let an older save finish last.
let writes = Promise.resolve();
const latest = new Map();
chrome.runtime.onMessage.addListener((message, sender, respond) => {
    const popup = sender.url === chrome.runtime.getURL('review.html');
    const {editId} = message;
    if (!popup && editId !== undefined) return;
    if (popup && message.startHistory) {
        startImport(message.startHistory).then(respond, () => respond({error:'Could not start the background import.'}));
        return true;
    }
    if (message.historyEnd && sender.frameId === 0 && sender.tab) {
        const {confirmed, dated} = message;
        const complete = message.historyEnd === 'complete' && Number.isSafeInteger(confirmed) &&
            Number.isSafeInteger(dated) && dated >= 0 && dated <= confirmed;
        endImport(sender.tab.id, complete, {confirmed,dated}).then(respond);
        return true;
    }
    if (message.historyTick === true && historySender(sender)) {
        // One reply per request. No persistent loop in the worker.
        setTimeout(() => respond(true), 500);
        return true;
    }
    if (message.historyPage === true && historySender(sender)) {
        inImportTab(sender, () => document.hidden ? window.savedTrailBookmarkPage?.() : null)
            .then(respond, () => respond({state:'failed'}));
        return true;
    }
    const items = popup ? message.items : historyItems(sender, message.history);
    if (!Array.isArray(items) || !items.length || items.length > 20) return;
    function enqueue() {
        writes = writes.then(async () => {
            const saved = [];
            try {
                if (!popup) await addBookmarkDates(sender, items);
                for (const fields of items) saved.push(await submit(fields));
            } catch (error) {
                return respond(popup ? {saved, error:error.message} : {...counts(), error:error.message});
            }
            respond(popup ? {saved} : counts());
            function counts() {
                return {confirmed:saved.length,dated:items.slice(0,saved.length).filter(item=>item.saved_at).length};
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
