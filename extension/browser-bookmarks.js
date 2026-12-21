// Opt-in sync of Chrome's own bookmarks. One path serves the first import
// and every later change: read the tree, send what differs from the last
// confirmed copy. Only addresses, titles, folder names and dates leave Chrome.
const bookmarkSyncAlarm = 'savedtrail-browser-bookmarks';
const bookmarkBatch = 50;

function bookmarkFingerprint({url, title, folders}) {
    let hash = 2166136261;
    for (const char of url + '\n' + title + '\n' + folders.join('\n')) {
        hash = Math.imul(hash ^ char.codePointAt(0), 16777619);
    }
    return hash >>> 0;
}

// Chrome's top-level folders (Bookmarks bar, Other bookmarks) say where a
// bookmark is shown, not what it is about, so they are not tags.
function flattenBookmarks(tree, now = Date.now()) {
    const items = [];
    let skipped = 0;
    function visit(node, depth, folders) {
        if (typeof node.url === 'string') {
            try {
                const {url, title} = prepare({url:node.url, title:node.title});
                const item = {id:String(node.id), url, title, folders:folders.slice(-8)};
                if (Number.isFinite(node.dateAdded) && node.dateAdded > 0 && node.dateAdded <= now) {
                    item.saved_at = new Date(node.dateAdded).toISOString();
                }
                items.push(item);
            } catch {
                skipped++; // Bookmarklets, browser pages and links that look private.
            }
            return;
        }
        const name = depth > 1 ? Array.from((node.title || '').replace(/\s+/g,' ').trim()).slice(0,50).join('') : '';
        for (const child of node.children || []) visit(child, depth + 1, name ? [...folders, name] : folders);
    }
    for (const root of tree) visit(root, 0, []);
    return {items, skipped};
}

function pendingBookmarks(items, sent) {
    return items.filter(item => sent[item.id] !== bookmarkFingerprint(item));
}

async function submitBookmarks(items) {
    const response = await fetch('https://savedtrail.com/library/capture/bookmarks', {
        method: 'POST',
        headers: {'content-type':'application/json'},
        body: JSON.stringify({items}),
        credentials: 'include',
        redirect: 'manual',
        signal: AbortSignal.timeout(30000)
    }).catch(() => { throw new Error('Cannot reach savedtrail.com. Sync will retry.'); });
    if (response.type === 'opaqueredirect' || response.status === 401) {
        throw new Error('Sign in at savedtrail.com/library to continue syncing.');
    }
    if (response.status === 404) throw new Error('This SavedTrail server needs an update to sync bookmarks.');
    if (!response.ok) throw new Error('SavedTrail returned HTTP ' + response.status + '. Sync will retry.');
}

// Turning sync off bumps the epoch, so a run in flight stops writing.
let bookmarkEpoch = 0;
let bookmarkRun = null;
let bookmarkRerun = false;
let bookmarkTimer;

async function syncBookmarksOnce() {
    const epoch = bookmarkEpoch;
    const stored = await chrome.storage.local.get(['bookmarkSync','bookmarkSent']);
    if (!stored.bookmarkSync?.enabled || !chrome.bookmarks) return;
    const report = async status => {
        if (epoch === bookmarkEpoch) await chrome.storage.local.set({bookmarkSync:{enabled:true, ...status}});
    };
    let progress = {synced:0, total:0, skipped:0, lastSync:stored.bookmarkSync.lastSync};
    try {
        const {items, skipped} = flattenBookmarks(await chrome.bookmarks.getTree());
        // Forget removed bookmarks so a restored one is sent again.
        const sent = {};
        for (const item of items) {
            if (stored.bookmarkSent?.[item.id] !== undefined) sent[item.id] = stored.bookmarkSent[item.id];
        }
        const pending = pendingBookmarks(items, sent);
        progress = {...progress, synced:items.length - pending.length, total:items.length, skipped};
        if (pending.length) await report({phase:'running', ...progress});
        for (let start = 0; start < pending.length; start += bookmarkBatch) {
            if (epoch !== bookmarkEpoch) return;
            const batch = pending.slice(start, start + bookmarkBatch);
            await submitBookmarks(batch);
            if (epoch !== bookmarkEpoch) return;
            for (const item of batch) sent[item.id] = bookmarkFingerprint(item);
            await chrome.storage.local.set({bookmarkSent:sent});
            progress.synced += batch.length;
            await report({phase:'running', ...progress});
        }
        await report({phase:'idle', ...progress, lastSync:Date.now()});
    } catch (error) {
        await report({phase:'failed', ...progress, message:error.message});
    }
}

function syncBookmarks() {
    if (bookmarkRun) {
        bookmarkRerun = true;
        return bookmarkRun;
    }
    bookmarkRun = (async () => {
        do {
            bookmarkRerun = false;
            await syncBookmarksOnce();
        } while (bookmarkRerun);
    })().finally(() => { bookmarkRun = null; });
    return bookmarkRun;
}

// A bulk import or a folder move fires many events. Wait for a quiet moment.
function scheduleBookmarkSync() {
    clearTimeout(bookmarkTimer);
    bookmarkTimer = setTimeout(() => void syncBookmarks(), 3000);
}

// The API only exists while the optional permission is granted.
let watchingBookmarks = false;
function watchBookmarks() {
    if (watchingBookmarks || !chrome.bookmarks) return;
    watchingBookmarks = true;
    for (const event of ['onCreated','onChanged','onMoved','onRemoved','onImportEnded']) {
        chrome.bookmarks[event].addListener(scheduleBookmarkSync);
    }
}

async function bookmarkSyncCommand(action) {
    if (action === 'disable') {
        bookmarkEpoch++;
        clearTimeout(bookmarkTimer);
        await chrome.alarms.clear(bookmarkSyncAlarm);
        await chrome.storage.local.remove(['bookmarkSync','bookmarkSent']);
        await chrome.permissions.remove({permissions:['bookmarks']}).catch(() => {});
        return {ok:true};
    }
    if (action !== 'enable' && action !== 'sync') return {error:'Unknown bookmark sync action.'};
    if (!await chrome.permissions.contains({permissions:['bookmarks']})) {
        return {error:'Allow access to bookmarks to turn on sync.'};
    }
    const {bookmarkSync} = await chrome.storage.local.get('bookmarkSync');
    if (!bookmarkSync?.enabled) await chrome.storage.local.set({bookmarkSync:{enabled:true, phase:'running', synced:0, total:0, skipped:0}});
    watchBookmarks();
    // The periodic run retries after a failure and catches changes made while
    // the worker could not reach SavedTrail.
    await chrome.alarms.create(bookmarkSyncAlarm, {periodInMinutes:30});
    void syncBookmarks();
    return {ok:true};
}

if (typeof chrome !== 'undefined' && chrome.runtime?.onMessage) {
    watchBookmarks();
    chrome.permissions?.onAdded?.addListener(watchBookmarks);
    chrome.runtime.onMessage.addListener((message, sender, respond) => {
        if (sender.url !== chrome.runtime.getURL('review.html') || !message.browserBookmarks) return;
        bookmarkSyncCommand(message.browserBookmarks.action)
            .then(respond, () => respond({error:'Could not update bookmark sync.'}));
        return true;
    });
    chrome.alarms?.onAlarm.addListener(alarm => {
        if (alarm.name === bookmarkSyncAlarm) void syncBookmarks();
    });
    chrome.runtime.onStartup?.addListener(() => void syncBookmarks());
    chrome.runtime.onInstalled?.addListener(() => void syncBookmarks());
}

if (typeof module !== 'undefined') {
    module.exports = {flattenBookmarks, pendingBookmarks, bookmarkFingerprint};
}
