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

// Use the existing same-origin form endpoint. Only inject into the document
// that passed the sign-in check, even if the user navigates mid-batch.
async function submit(tabId, documentId, fields) {
    const [reply] = await chrome.scripting.executeScript({
        target: {tabId, documentIds:[documentId]},
        args: [fields],
        func: async data => {
            if (location.href !== 'https://savedtrail.com/library') return false;
            const response = await fetch('/library', {
                method:'POST', body:new URLSearchParams(data), mode:'same-origin',
                signal: AbortSignal.timeout(15000)
            });
            return response.ok && response.redirected && response.url === location.href;
        }
    });
    if (!reply?.result) throw new Error('Could not confirm the save. Check the library before retrying.');
}

// Keep confirmed saves running even if the user dismisses the popup.
async function saveBatch(items) {
    let saved = 0;
    try {
        await withLibrary(async (tabId, documentId) => {
            for (const fields of items) {
                await submit(tabId, documentId, fields);
                saved++;
            }
        });
        return {saved};
    } catch (error) {
        return {saved, error: error.message};
    }
}

chrome.runtime.onMessage.addListener((items, sender, respond) => {
    if (sender.url !== chrome.runtime.getURL('review.html') ||
        !Array.isArray(items) || !items.length || items.length > 20) return;
    saveBatch(items).then(respond);
    return true;
});
