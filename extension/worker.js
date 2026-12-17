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
chrome.runtime.onMessage.addListener(({items, editId}, sender, respond) => {
    if (sender.url !== chrome.runtime.getURL('review.html') ||
        !Array.isArray(items) || !items.length || items.length > 20) return;
    function enqueue() {
        writes = writes.then(async () => {
            const saved = [];
            try {
                for (const fields of items) saved.push(await submit(fields));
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
