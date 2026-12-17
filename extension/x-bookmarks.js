// Parse X's public web client metadata as text only. Never run downloaded
// scripts, inspect traffic from other tabs or accept an API URL from a page.
function clientMetadata(text) {
    const operation = text.match(/\bid:\s*["'`]([\w-]+)["'`],\s*metadata:\s*\{[^}]*\},\s*name:\s*["'`]BookmarkTimeline["'`],\s*operationKind:\s*["'`]query["'`],\s*text:\s*null(?:,\s*providedVariables:\s*\{([^}]*)\})?/);
    // The shared, public X web client identifier, independent of login.
    const client = text.match(/\bAAAAAAAAAAAAAAAAAAAAANRILg[A-Za-z0-9%_-]{78}\b/)?.[0];
    if (!operation) return {client};
    const variables = {count:100};
    for (const name of operation[2]?.match(/__relay_internal__pv__\w+/g) || []) {
        variables[name] = /isloggedin/i.test(name);
    }
    return {client,query:{id:operation[1],variables}};
}

function publicAsset(url) {
    return typeof url === 'string' && /^https:\/\/abs\.twimg\.com\/(?:x-web|responsive-web)\/[\w./-]+\.js$/.test(url);
}

async function loadClient(assets, signal, query) {
    let client;
    const urls = [...new Set(assets.filter(publicAsset))];
    // The app shell loads first, the History route typically loads last.
    while (urls.length && !signal.aborted) {
        const batch = [urls.shift(),urls.pop(),urls.shift(),urls.pop()].filter(Boolean);
        const results = await Promise.all(batch.map(async url => {
            try {
                const response = await fetch(url, {credentials:'omit',redirect:'error',cache:'force-cache',
                    signal:AbortSignal.any([signal,AbortSignal.timeout(10000)])});
                if (response.ok) return clientMetadata(await response.text());
            } catch { /* An optional chunk may have been replaced. */ }
        }));
        for (const result of results) {
            client ||= result?.client;
            query ||= result?.query;
        }
        if (client && query) return {client,query};
    }
    const missing = client ? 'bookmark query' : 'web client';
    throw new Error('Could not identify X’s '+missing+'. Stop, reload X History and start a new import.');
}

function bookmarkTime(value, id, createdAt) {
    if (typeof value !== 'string' || !/^\d{18,20}$/.test(value)) return;
    // Bookmark order stores milliseconds above 20 low bits. The post ID
    // uses a different epoch and shift and is only a publication lower bound.
    const ms = Number(BigInt(value) >> 20n);
    const created = createdAt == null ? Number(BigInt(id) >> 22n) + 1288834974657 : Date.parse(createdAt);
    if (ms >= created && ms >= Date.UTC(2018,1,28) && ms <= Date.now()) return new Date(ms).toISOString();
}

function bookmarkPage(body) {
    const instructions = body?.data?.bookmark_timeline_v2?.timeline?.instructions;
    const invalid = new Error('X returned an incomplete bookmark page. Retry to continue.');
    if (body?.errors?.length || !Array.isArray(instructions)) throw invalid;
    const posts = new Map();
    let bottom, terminal = false, added = false;
    for (const instruction of instructions) {
        const kind = instruction?.type ?? instruction?.__typename;
        if (kind === 'TimelineTerminateTimeline' && instruction.direction === 'Bottom') terminal = true;
        if (!Array.isArray(instruction?.entries)) continue;
        if (kind === 'TimelineAddEntries') added = true;
        for (const entry of instruction.entries) {
            const content = entry?.content;
            if ((content?.cursorType ?? content?.cursor_type) === 'Bottom') {
                if (typeof content.value !== 'string' || !content.value) throw invalid;
                bottom = content.value;
                continue;
            }
            const item = content?.itemContent ?? content?.item_content;
            if (item?.promotedMetadata || item?.promoted_metadata) continue;
            const result = item?.tweet_results?.result;
            const post = result?.tweet ?? result;
            const id = post?.rest_id ?? post?.legacy?.id_str;
            if (typeof id !== 'string' || !/^\d{1,20}$/.test(id) || post.legacy?.bookmarked === false) continue;
            const author = post.core?.user_results?.result;
            const name = author?.core?.screen_name ?? author?.legacy?.screen_name;
            const user = typeof name === 'string' && /^\w{1,15}$/.test(name) ? name : 'i/web';
            const text = post.note_tweet?.note_tweet_results?.result?.text ?? post.legacy?.full_text ?? post.text;
            const fields = preparePost('https://x.com/'+user+'/status/'+id,
                typeof text === 'string' ? Array.from(text).slice(0,10000).join('') : '');
            const date = bookmarkTime(entry.sortIndex ?? entry.sort_index,id,post.legacy?.created_at);
            if (date) fields.saved_at = date;
            posts.set(id,fields);
        }
    }
    if (!terminal && !bottom && !added) throw invalid;
    return {posts, next:terminal ? null : bottom ?? null};
}

async function fetchBookmarkPage({client,query}, cursor, signal) {
    // Chrome supplies the signed-in session. Only read the separate
    // anti-CSRF value, immediately before sending it back to X.
    const csrf = await chrome.cookies.get({url:'https://x.com/',name:'ct0'});
    if (!csrf?.value) throw new Error('Sign in to X, then resume the import.');
    const variables = {...query.variables};
    if (cursor) variables.cursor = cursor;
    const url = new URL('https://api.x.com/graphql/'+query.id+'/BookmarkTimeline');
    url.searchParams.set('variables',JSON.stringify(variables));
    const response = await fetch(url.href, {
        credentials:'include',redirect:'error',cache:'no-store',
        signal:AbortSignal.any([signal,AbortSignal.timeout(25000)]),
        headers:{authorization:'Bearer '+client, 'x-csrf-token':csrf.value,
            'x-twitter-active-user':'yes','x-twitter-auth-type':'OAuth2Session','x-twitter-client-language':'en'}
    }).catch(() => { throw new Error('Could not reach X. Retry to continue.'); });
    if (response.status === 401 || response.status === 403) throw new Error('Check your X sign-in, then retry.');
    if (response.status === 429) throw new Error('X rate limit reached. Wait before retrying.');
    if (!response.ok) throw new Error('X returned HTTP '+response.status+'. Retry to continue.');
    return bookmarkPage(await response.json().catch(() => null));
}
