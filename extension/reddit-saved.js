// Read the signed-in user's own saved listing from Reddit's JSON view of
// the same page. Chrome supplies the session; no cookie is read and nothing
// is ever written to Reddit.
const redditBatch = 50;
const redditBatchBytes = 150000;

function clip(value, limit) {
    return Array.from(value).slice(0, limit).join('');
}

// A removed post keeps its link and title but has no text worth storing.
function redditText(value) {
    const text = typeof value === 'string' ? value.trim() : '';
    return text === '[removed]' || text === '[deleted]' ? '' : text;
}

function redditItem(child) {
    const data = child?.data;
    const post = child?.kind === 't3';
    if ((!post && child?.kind !== 't1') || typeof data?.id !== 'string' || !/^[a-z0-9]{1,13}$/.test(data.id)) return null;
    if (typeof data.permalink !== 'string' ||
        !/^\/(?:r|user)\/[\w-]{1,30}\/comments\/[a-z0-9]{1,13}\/[^?#]*$/.test(data.permalink)) return null;
    const url = new URL(data.permalink, 'https://www.reddit.com').href;
    const heading = post ? data.title : data.link_title;
    let text = redditText(post ? data.selftext : data.body);
    // A link post points somewhere else. Keep that address with the text.
    if (post && data.is_self === false && typeof data.url === 'string' && URL.canParse(data.url) &&
        /^https?:$/.test(new URL(data.url).protocol) && !data.url.includes(data.permalink)) {
        text = (data.url + '\n\n' + text).trim();
    }
    let fields;
    try {
        fields = prepare({url, title:typeof heading === 'string' && heading.trim() ?
            (post ? heading : 'Comment on: ' + heading) : post ? 'Reddit post' : 'Reddit comment'});
    } catch {
        return null; // An address SavedTrail would not accept from any page.
    }
    const item = {id:child.kind + '_' + data.id, url:fields.url, title:fields.title,
        content:clip(redactLinks(text), 10000)};
    if (typeof data.author === 'string' && /^[\w-]{1,20}$/.test(data.author)) item.author = data.author;
    if (typeof data.subreddit === 'string' && /^\w{1,21}$/.test(data.subreddit)) item.subreddit = data.subreddit;
    const created = Number(data.created_utc) * 1000;
    if (Number.isFinite(created) && created > 0 && created <= Date.now()) {
        item.published_at = new Date(created).toISOString();
    }
    return item;
}

function savedPage(body) {
    const listing = body?.data;
    if (body?.kind !== 'Listing' || !Array.isArray(listing?.children) ||
        (listing.after != null && (typeof listing.after !== 'string' || !/^t\d_[a-z0-9]{1,13}$/.test(listing.after)))) {
        throw new Error('Reddit returned an incomplete saved page. Retry to continue.');
    }
    const items = new Map();
    for (const child of listing.children) {
        const item = redditItem(child);
        if (item) items.set(item.id, item);
    }
    return {items, next:listing.after ?? null};
}

async function redditFetch(path, signal) {
    const response = await fetch('https://www.reddit.com' + path, {
        credentials:'include',redirect:'error',cache:'no-store',headers:{accept:'application/json'},
        signal:AbortSignal.any([signal,AbortSignal.timeout(25000)])
    }).catch(() => { throw new Error('Could not reach Reddit. Check your Reddit sign-in, then retry.'); });
    if (response.status === 401 || response.status === 403) throw new Error('Check your Reddit sign-in, then retry.');
    if (response.status === 429) throw new Error('Reddit rate limit reached. Wait before retrying.');
    if (!response.ok) throw new Error('Reddit returned HTTP ' + response.status + '. Retry to continue.');
    return response.json().catch(() => null);
}

// The Saved page names its owner. Reddit refuses anyone else's listing.
async function redditUser(name, signal) {
    if (typeof name === 'string' && /^[\w-]{1,20}$/.test(name) && name !== 'me') return name;
    const body = await redditFetch('/api/me.json', signal);
    const found = body?.data?.name;
    if (typeof found !== 'string' || !/^[\w-]{1,20}$/.test(found)) throw new Error('Sign in to Reddit, then start the import.');
    return found;
}

async function fetchSavedPage(user, after, signal) {
    const query = new URLSearchParams({limit:'100',raw_json:'1'});
    if (after) query.set('after', after);
    return savedPage(await redditFetch('/user/' + user + '/saved.json?' + query, signal));
}

// Text makes these entries much larger than a link, so cap bytes as well.
function redditBatches(items) {
    const batches = [];
    let batch = [], size = 0;
    for (const item of items) {
        const bytes = new TextEncoder().encode(JSON.stringify(item)).length + 1;
        if (batch.length && (batch.length === redditBatch || size + bytes > redditBatchBytes)) {
            batches.push(batch);
            batch = [];
            size = 0;
        }
        batch.push(item);
        size += bytes;
    }
    if (batch.length) batches.push(batch);
    return batches;
}

async function submitReddit(items) {
    const response = await fetch('https://savedtrail.com/library/capture/reddit', {
        method:'POST',
        headers:{'content-type':'application/json'},
        body:JSON.stringify({items}),
        credentials:'include',
        redirect:'manual',
        signal:AbortSignal.timeout(30000)
    }).catch(() => { throw new Error('Cannot reach savedtrail.com. Check your connection and extension site access.'); });
    if (response.type === 'opaqueredirect' || response.status === 401) {
        throw new Error('Sign in at savedtrail.com/library, then retry.');
    }
    if (response.status === 404) throw new Error('This SavedTrail server needs an update to import Reddit. Retry after deployment.');
    if (!response.ok) throw new Error('SavedTrail returned HTTP ' + response.status + '. Try again.');
}

// Reddit does not say when an item was saved, only lists the newest first.
// Count back a millisecond per item from the start so Library keeps that order.
async function runSavedPages(job, signal) {
    const seen = new Set(job.ids);
    const cursors = new Set(job.cursors);
    while (!signal.aborted) {
        const {items,next} = await fetchSavedPage(job.user, job.cursor, signal);
        const fresh = [...items.values()].filter(item => !seen.has(item.id));
        const first = job.ids.length;
        fresh.forEach((item, index) => { item.saved_at = new Date(job.started - first - index).toISOString(); });
        for (const batch of redditBatches(fresh)) {
            if (signal.aborted) return;
            await submitReddit(batch);
            for (const item of batch) {
                seen.add(item.id);
                job.ids.push(item.id);
            }
            // A retry can re-read the page but skips its confirmed prefix.
            await checkpoint(job);
        }
        if (signal.aborted) return;
        job.pages++;
        if (!next || (next === job.cursor && !items.size)) return;
        if (cursors.has(next)) throw new Error('Reddit repeated a page. Retry to check for older saved items.');
        cursors.add(next);
        job.cursors.push(next);
        job.cursor = next;
        await checkpoint(job);
        await new Promise(resolve => setTimeout(resolve, 2000));
    }
}

if (typeof module !== 'undefined') module.exports = {redditItem, savedPage, redditBatches};
