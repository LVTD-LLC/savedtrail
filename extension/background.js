// One service-worker job per browser session, for X bookmarks or Reddit
// saved items. Only committed IDs, cursors, public asset URLs and counters
// survive suspension. No posts or cookies.
const importAlarm = 'savedtrail-bookmark-import';
let running;
let starting = false;

async function sourceMetadata(tabId) {
    const [frame] = await chrome.scripting.executeScript({target:{tabId},func:() => {
        const resources = performance.getEntriesByType('resource').map(resource=>resource.name);
        const assets = [...document.querySelectorAll('script[src],link[rel="modulepreload"]')]
            .map(node=>node.src || node.href).concat(resources)
            .filter(url=>url?.startsWith('https://abs.twimg.com/'))
            .map(url=>url.split(/[?#]/)[0]);
        // Client-side navigation can already have loaded the query. Only
        // keep the operation ID and boolean feature switches, never the URL.
        const entry = resources.reverse().find(url=>
            /^https:\/\/api\.x\.com\/graphql\/[\w-]+\/BookmarkTimeline\?/.test(url));
        let query;
        if (entry) {
            try {
                const url = new URL(entry);
                const params = JSON.parse(url.searchParams.get('variables'));
                const variables = {count:100};
                for (const [name,value] of Object.entries(params)) {
                    if (/^__relay_internal__pv__\w+$/.test(name) && typeof value === 'boolean') variables[name]=value;
                }
                query = {id:url.pathname.split('/')[2],variables};
            } catch { /* Server-rendered History uses the public script fallback. */ }
        }
        return {url:location.href,assets,query};
    }});
    const url = new URL(frame.result.url);
    if (url.origin !== 'https://x.com' || !/^\/i\/(history|bookmarks)\/?$/.test(url.pathname)) {
        throw new Error('Open X History → Bookmarks to import all bookmarks.');
    }
    const assets = [...new Set(frame.result.assets.filter(publicAsset))];
    if (!assets.length) throw new Error('Reload X History, wait for Bookmarks to load and try again.');
    return {assets,query:frame.result.query};
}

async function releaseAccess() {
    const {importGrant} = await chrome.storage.local.get('importGrant');
    if (!importGrant) return;
    if (importGrant.permissions.length || importGrant.origins.length) await chrome.permissions.remove(importGrant);
    await chrome.storage.local.remove('importGrant');
}

async function publish(job, phase, message = '') {
    const importStatus = {phase,message,confirmed:job.ids.length,dated:job.dated,pages:job.pages};
    if (job.source) importStatus.source = job.source;
    await chrome.storage.session.set({importStatus});
    const label = {running:'…',paused:'Ⅱ',failed:'!',error:'!',complete:'✓'}[phase] || '';
    await chrome.action.setBadgeText({text:label});
}

async function checkpoint(job) {
    await chrome.storage.session.set({bookmarkJob:job});
    await publish(job,'running');
}

async function runPages(job, signal) {
    const {client,query} = await loadClient(job.assets, signal, job.query);
    const seen = new Set(job.ids);
    const cursors = new Set(job.cursors);
    while (!signal.aborted) {
        const {posts,next} = await fetchBookmarkPage({client,query},job.cursor,signal);
        let added = 0;
        for (const [id,fields] of posts) {
            if (signal.aborted) return;
            if (seen.has(id)) continue;
            await submit(fields);
            seen.add(id);
            job.ids.push(id);
            if (fields.saved_at) job.dated++;
            added++;
            // A retry can re-read the page but skips its confirmed prefix.
            if (added % 10 === 0) await checkpoint(job);
        }
        if (signal.aborted) return;
        job.pages++;
        if (!next || (next === job.cursor && !posts.size)) return;
        if (cursors.has(next)) throw new Error('X repeated a page. Retry to check for older bookmarks.');
        cursors.add(next);
        job.cursors.push(next);
        job.cursor = next;
        await checkpoint(job);
        await new Promise(resolve=>setTimeout(resolve,1500));
    }
}

async function runImport(control, start) {
    let job, failure;
    try {
        if (start?.source === 'reddit') {
            const user = await redditUser(start.user,control.signal);
            job = {source:'reddit',user,started:Date.now(),cursor:null,cursors:[],ids:[],dated:0,pages:0};
        } else if (start) {
            const metadata = await sourceMetadata(start.tabId);
            job = {...metadata,cursor:null,cursors:[],ids:[],dated:0,pages:0};
        } else {
            job = (await chrome.storage.session.get('bookmarkJob')).bookmarkJob;
            if (!job) throw new Error('Open your bookmarks and start a new import.');
        }
        await chrome.alarms.create(importAlarm,{periodInMinutes:1});
        await checkpoint(job);
        if (!control.signal.aborted) await (job.source === 'reddit' ? runSavedPages : runPages)(job,control.signal);
    } catch (error) {
        if (!control.signal.aborted) failure = error.message;
    } finally {
        await chrome.alarms.clear(importAlarm);
        // Release before advertising Resume, so a new grant is tracked.
        await releaseAccess();
    }
    const phase = failure ? (job ? 'failed' : 'error') :
        control.signal.reason === 'paused' ? 'paused' : control.signal.aborted ? 'stopped' : 'complete';
    if (job && (phase === 'paused' || phase === 'failed')) {
        await chrome.storage.session.set({bookmarkJob:job});
    } else {
        await chrome.storage.session.remove('bookmarkJob');
    }
    await publish(job || {source:start?.source,ids:[],dated:0,pages:0},phase,failure);
}

// Claim the run synchronously, including while loading its checkpoint.
function launch(start) {
    const control = new AbortController();
    running = {control,done:runImport(control,start).finally(()=>{running = null;})};
}

async function importCommand({action,tabId,grant,source,user}) {
    if (action === 'pause' || action === 'stop') {
        if (running) {
            running.control.abort(action === 'pause' ? 'paused' : 'stopped');
            await running.done;
        } else {
            const {bookmarkJob:job} = await chrome.storage.session.get('bookmarkJob');
            if (job) {
                if (action === 'stop') await chrome.storage.session.remove('bookmarkJob');
                await publish(job,action === 'stop' ? 'stopped' : 'paused');
            }
            await chrome.alarms.clear(importAlarm);
            await releaseAccess();
        }
        return {ok:true};
    }
    if (!['start','resume'].includes(action) || running || starting) {
        return {error:'An import is already running.'};
    }
    starting = true;
    try {
        await chrome.storage.local.set({importGrant:grant});
        launch(action === 'start' ? {tabId,source,user} : null);
        return {ok:true};
    } finally {
        starting = false;
    }
}

chrome.alarms.onAlarm.addListener(async alarm=>{
    if (alarm.name !== importAlarm || running) return;
    const {bookmarkJob,importStatus} = await chrome.storage.session.get(['bookmarkJob','importStatus']);
    if (running || starting) return;
    if (bookmarkJob && importStatus?.phase === 'running') launch(null);
    else await chrome.alarms.clear(importAlarm);
});

// A browser restart clears session storage, but optional host grants persist.
async function resetImport() {
    if (running || starting) return;
    await chrome.alarms.clear(importAlarm);
    await releaseAccess();
}
chrome.runtime.onStartup.addListener(resetImport);
chrome.runtime.onInstalled.addListener(resetImport);
