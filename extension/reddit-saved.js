// Read the signed-in user's own saved listing, and the comments under each
// saved post, from Reddit's JSON view of the same pages. Chrome supplies the
// session; no cookie is read and nothing is ever written to Reddit.
const redditBatch = 50;
const redditBatchBytes = 150000;
// Posts whose comments are fetched before one write and checkpoint.
const redditChunk = 10;
const redditTextLimit = 20000;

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
    // Enumerable only here, so the request path never reaches SavedTrail.
    if (post) Object.defineProperty(item, 'thread', {value:new URL(fields.url).pathname + '.json'});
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

// The top comments in Reddit's order, replies quoted under their parent.
// Stop at the first comment that no longer fits, so none is cut mid-sentence.
function redditComments(body, room) {
    const thread = Array.isArray(body) && body.length === 2 ? body[1] : null;
    if (thread?.kind !== 'Listing' || !Array.isArray(thread.data?.children)) return '';
    const parts = [];
    let full = false;
    function visit(children, depth) {
        for (const child of children) {
            if (full) return;
            const data = child?.data;
            if (child?.kind !== 't1' || !data) continue; // "Load more" stubs.
            const text = clip(redactLinks(redditText(data.body)), 2000);
            const bot = data.stickied === true || data.author === 'AutoModerator';
            if (text && !bot) {
                const author = typeof data.author === 'string' && /^[\w-]{1,20}$/.test(data.author) ? 'u/' + data.author : 'deleted';
                const points = Number.isFinite(data.score) ? ' · ' + data.score + (data.score === 1 ? ' point' : ' points') : '';
                const quote = '> '.repeat(depth);
                const part = ('**' + author + '**' + points + '\n\n' + text).split('\n')
                    .map(line => (quote + line).trimEnd()).join('\n');
                if (Array.from(part).length + 2 > room) {
                    full = true;
                    return;
                }
                room -= Array.from(part).length + 2;
                parts.push(part);
            }
            const replies = data.replies?.data?.children;
            if (depth < 3 && Array.isArray(replies)) visit(replies, bot || !text ? depth : depth + 1);
        }
    }
    visit(thread.data.children, 0);
    return parts.join('\n\n');
}

// A thread that is private, gone or failing leaves the post without comments.
async function addComments(item, signal) {
    const heading = '## Comments\n\n';
    const room = redditTextLimit - Array.from(item.content).length - heading.length - 2;
    if (!item.thread || room < 200) return;
    const body = await redditFetch(item.thread + '?' + new URLSearchParams({raw_json:'1',sort:'top',limit:'100',depth:'4'}), signal, true);
    const comments = redditComments(body, room);
    if (comments) item.content = (item.content + '\n\n' + heading + comments).trim();
}

function redditPause(ms, signal) {
    return new Promise(resolve => {
        const timer = setTimeout(resolve, ms);
        signal.addEventListener('abort', () => { clearTimeout(timer); resolve(); }, {once:true});
    });
}

// Reddit reports how many requests remain. Slow down before it refuses one.
let redditResume = 0;
async function redditFetch(path, signal, optional = false) {
    if (redditResume > Date.now()) await redditPause(redditResume - Date.now(), signal);
    const response = await fetch('https://www.reddit.com' + path, {
        credentials:'include',redirect:'error',cache:'no-store',headers:{accept:'application/json'},
        signal:AbortSignal.any([signal,AbortSignal.timeout(25000)])
    }).catch(() => { throw new Error('Could not reach Reddit. Check your Reddit sign-in, then retry.'); });
    const remaining = Number(response.headers.get('x-ratelimit-remaining'));
    const reset = Number(response.headers.get('x-ratelimit-reset'));
    if (response.headers.has('x-ratelimit-remaining') && remaining < 2 && reset > 0) {
        redditResume = Date.now() + Math.min(reset, 25) * 1000;
    }
    if (response.status === 429) throw new Error('Reddit rate limit reached. Wait a few minutes, then resume.');
    if (optional && (response.status === 403 || response.status === 404 || response.status >= 500)) return null;
    if (response.status === 401 || response.status === 403) throw new Error('Check your Reddit sign-in, then retry.');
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
        for (let start = 0; start < fresh.length; start += redditChunk) {
            const chunk = fresh.slice(start, start + redditChunk);
            for (const item of chunk) {
                if (!item.thread) continue;
                await addComments(item, signal);
                await redditPause(1000, signal);
                if (signal.aborted) return;
            }
            if (signal.aborted) return;
            for (const batch of redditBatches(chunk)) await submitReddit(batch);
            for (const item of chunk) {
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

if (typeof module !== 'undefined') module.exports = {redditItem, savedPage, redditBatches, redditComments};
