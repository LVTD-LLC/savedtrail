importScripts('model.js');

// Content scripts may submit X permalinks only. Never return library data
// to the source tab or allow edit fields through this channel.
function historyItems(sender, posts) {
    if (!sender.tab || sender.frameId !== 0 ||
        !/^https:\/\/(?:(?:www|mobile)\.)?(?:x|twitter)\.com\/i\/(?:bookmarks|history)(?:\/|[?#]|$)/.test(sender.url) ||
        !Array.isArray(posts) || !posts.length || posts.length > 10) return null;
    const items = [];
    for (const post of posts) {
        const url = postLink(post?.url);
        if (!url || typeof post.text !== 'string' || post.text.length > 10000) return null;
        const author = url.split('/')[3];
        const label = author === 'i' ? 'X' : 'X · @' + author;
        items.push(prepare({url, title: label + ' — ' + (post.text || url.split('/').pop()), context: post.text}));
    }
    return items;
}

// Chrome attaches the signed-in session for this permitted host. Never read
// cookies or forward the bookmark to a sign-in or other redirect target.
async function submit(fields) {
    const response = await fetch('https://savedtrail.com/library/capture', {
        method: 'POST',
        body: new URLSearchParams(fields),
        credentials: 'include',
        redirect: 'manual',
        signal: AbortSignal.timeout(15000)
    });
    if (response.type === 'opaqueredirect' || response.status === 401) {
        throw new Error('Sign in via Open library, then try again on the original page.');
    }
    if (!response.ok) throw new Error('Save not confirmed. Check your library and try again.');
    return response.json();
}

// Serialize writes and debounce edits here, not in the popup: clicking away
// should not drop the last keystroke or let an older save finish last.
let writes = Promise.resolve();
const latest = new Map();
chrome.runtime.onMessage.addListener((message, sender, respond) => {
    const popup = sender.url === chrome.runtime.getURL('review.html');
    const {editId} = message;
    if (!popup && editId !== undefined) return;
    const items = popup ? message.items : historyItems(sender, message.history);
    if (!Array.isArray(items) || !items.length || items.length > 20) return;
    function enqueue() {
        writes = writes.then(async () => {
            const saved = [];
            try {
                for (const fields of items) saved.push(await submit(fields));
                respond(popup ? {saved} : {confirmed:saved.length});
            } catch (error) {
                respond(popup ? {saved, error:error.message} : {confirmed:saved.length});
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
