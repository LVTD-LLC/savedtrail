// The worker owns at most one temporary X tab. Keep tab ownership and
// completion counts in browser-session memory, never bookmark contents.
const xAccess = {origins:['https://x.com/*']};
const dateScript = 'savedtrail-bookmark-dates';
let starting = false;
let closing;

async function currentImport() {
    return (await chrome.storage.session.get('importTab')).importTab;
}

async function endImport(id, closeTab, summary) {
    const job = await currentImport();
    if (!job || job.id !== id || closing === id) return;
    closing = id;
    try {
        if (closeTab) {
            if (summary) await chrome.storage.session.set({lastImport:summary});
            const tab = await chrome.tabs.get(id).catch(() => null);
            // Never close a tab the user has brought forward or navigated away.
            if (tab && !tab.active && tab.url === job.url && !tab.pendingUrl) {
                await chrome.tabs.remove(id).catch(() => {});
            }
        }
        if (job.release) await chrome.permissions.remove(xAccess);
    } finally {
        await chrome.storage.session.remove('importTab');
        closing = undefined;
    }
}

chrome.tabs.onRemoved.addListener(id => { void endImport(id, false); });

async function startImport({tabId, release}) {
    const alreadyOpen = {error:'An import is already open. Check its X tab.'};
    if (starting) return alreadyOpen;
    starting = true;
    let helper;
    try {
        if (await currentImport()) return alreadyOpen;
        const [frame] = await chrome.scripting.executeScript({target:{tabId}, files:['model.js','read.js']});
        const source = new URL(frame.result.url);
        if (!historySender({frameId:0,tab:{id:tabId},url:source.href}) || frame.result.historyTab === 'likes' ||
            !/^\/i\/(history|bookmarks)(\/\w+)*\/?$/.test(source.pathname)) {
            throw new Error('Open X Bookmarks and try again.');
        }
        const url = 'https://x.com' + source.pathname + '?savedtrail_sync=' + crypto.randomUUID();
        // Restrict the response observer to this one navigation, even while
        // other X tabs are loading. Never register it for the user's own tab.
        await chrome.scripting.unregisterContentScripts({ids:[dateScript]}).catch(() => {});
        await chrome.scripting.registerContentScripts([{
            id:dateScript, matches:[url], js:['bookmark-dates.js'],
            world:'MAIN', runAt:'document_start', persistAcrossSessions:false
        }]);
        helper = await chrome.tabs.create({url,active:false});
        await chrome.storage.session.set({importTab:{id:helper.id,url,release},lastImport:null});
        const target = {tabId:helper.id};
        // X mounts its History tabs after navigation. Wait for Bookmarks to
        // positively identify itself in this new document before capturing.
        for (let attempt=0; attempt<60; attempt++) {
            await new Promise(resolve => setTimeout(resolve, 400));
            const tab = await chrome.tabs.get(helper.id);
            if (tab.status !== 'complete') continue;
            if (tab.url !== url) break;
            const [result] = await chrome.scripting.executeScript({target,files:['model.js','history.js']});
            if (result?.result === true) return {started:true};
        }
        throw new Error('Could not verify Bookmarks in the background tab. Check your X sign-in and retry.');
    } catch (error) {
        if (helper) await endImport(helper.id, true);
        else if (release) await chrome.permissions.remove(xAccess);
        return {error:error.message};
    } finally {
        await chrome.scripting.unregisterContentScripts({ids:[dateScript]}).catch(() => {});
        starting = false;
    }
}

async function inImportTab(sender, func, args = []) {
    const job = await currentImport();
    if (!job || job.id !== sender.tab.id || closing === job.id ||
        job.url !== sender.url || (sender.tab.url && job.url !== sender.tab.url)) {
        throw new Error('Import ended. Start a new import from X Bookmarks.');
    }
    const [frame] = await chrome.scripting.executeScript({
        target:{tabId:job.id,documentIds:[sender.documentId]},world:'MAIN',
        func,args
    });
    return frame?.result;
}

async function addBookmarkDates(sender, items) {
    const ids = items.map(item => item.url.split('/').pop());
    const dates = await inImportTab(sender, keys => {
        window.savedTrailRendered?.(keys);
        return keys.map(id => window.savedTrailBookmarkDates?.get(id));
    }, [ids]);
    for (const [i, item] of items.entries()) {
        const ms = dates?.[i];
        if (Number.isSafeInteger(ms) && ms >= Date.UTC(2018, 1, 28) && ms <= Date.now()) {
            item.saved_at = new Date(ms).toISOString();
        }
    }
}
