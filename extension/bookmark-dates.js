// Runs at document_start only in the temporary import tab. Observe X's own
// bookmark responses. Do not copy headers, cookies, or response bodies to
// the extension. Only bookmark links, text and dates leave this page.
(() => {
    function record(dates, id, index, createdAt) {
        if (typeof id !== 'string' || !/^\d{1,20}$/.test(id) ||
            typeof index !== 'string' || !/^\d{18,20}$/.test(index)) return;
        // The bookmark ordering key appears to store milliseconds above
        // 20 ordering bits. The post's own Snowflake uses a different epoch
        // and 22 bits. Use it only as a lower bound when publication is absent.
        const ms = Number(BigInt(index) >> 20n);
        const created = createdAt == null ? Number(BigInt(id) >> 22n) + 1288834974657 : Date.parse(createdAt);
        if (ms >= created && ms >= Date.UTC(2018, 1, 28) && ms <= Date.now()) dates.set(id, ms);
    }

    function datesFromTimeline(data, dates) {
        const timeline = data?.bookmark_timeline_v2?.timeline ?? data?.bookmark_collection_timeline?.timeline;
        if (!Array.isArray(timeline?.instructions)) return;
        const posts = [];
        let bottom, terminal = false, added = false;
        for (const instruction of timeline.instructions) {
            const kind = instruction?.type ?? instruction?.__typename;
            if (kind === 'TimelineTerminateTimeline' && instruction.direction === 'Bottom') terminal = true;
            if (!Array.isArray(instruction?.entries)) continue;
            if (kind === 'TimelineAddEntries') added = true;
            for (const entry of instruction.entries) {
                const content = entry?.content;
                if ((content?.cursorType ?? content?.cursor_type) === 'Bottom') {
                    if (typeof content.value !== 'string' || !content.value) return;
                    bottom = content.value;
                    continue;
                }
                const item = content?.itemContent ?? content?.item_content;
                if (item?.promotedMetadata || item?.promoted_metadata) continue;
                const result = item?.tweet_results?.result;
                const post = result?.tweet ?? result;
                const id = post?.rest_id ?? post?.legacy?.id_str;
                record(dates, id, entry?.sortIndex ?? entry?.sort_index, post?.legacy?.created_at);
                if (typeof id !== 'string' || !/^\d{1,20}$/.test(id) || post.legacy?.bookmarked === false) continue;
                const author = post.core?.user_results?.result;
                const name = author?.core?.screen_name ?? author?.legacy?.screen_name;
                const user = typeof name === 'string' && /^\w{1,15}$/.test(name) ? name : 'i/web';
                const text = post.note_tweet?.note_tweet_results?.result?.text ?? post.legacy?.full_text ?? post.text;
                posts.push({url:'https://x.com/'+user+'/status/'+id,
                    text:typeof text === 'string' ? Array.from(text).slice(0,10000).join('') : ''});
            }
        }
        // A partial response with unrecognized instructions is not proof
        // of an empty page. Keep waiting for a recognizable timeline.
        if (terminal || bottom || added) return {posts,bottom,terminal};
    }

    // History can send its initial page inside the HTML. Match only a
    // tweet entry and its own adjacent ordering fields, never execute scripts.
    function datesFromPage(text, dates) {
        if (!text.includes('bookmark_timeline_v2')) return;
        const json = text.replaceAll('\\"','"');
        const entries = /"entry_id"\s*:\s*"tweet-(\d{1,20})"[^{}]{0,180}?"sort_index"\s*:\s*"(\d{18,20})"/g;
        for (const [,id,index] of json.matchAll(entries)) record(dates,id,index);
    }

    function bookmarkResponse(url) {
        if (!url || !URL.canParse(url)) return false;
        const link = new URL(url);
        return (link.origin === location.origin &&
            /^\/i\/api\/graphql\/[^/]+\/(Bookmarks|BookmarkFolderTimeline|Bookmarks?Timeline)$/.test(link.pathname)) ||
            (link.origin === 'https://api.x.com' && /^\/graphql\/[^/]+\/BookmarkTimeline$/.test(link.pathname));
    }

    if (typeof window === 'undefined') {
        module.exports = {datesFromTimeline,datesFromPage};
        return;
    }
    const dates = new Map();
    window.savedTrailBookmarkDates = dates;
    document.addEventListener('DOMContentLoaded', () => {
        for (const script of document.scripts) {
            if (!script.src) datesFromPage(script.textContent, dates);
        }
    }, {once:true});
    const fetch = window.fetch;
    // Keep the successful GET in this document only. On a stall, let the
    // browser issue the same read with just X's bottom cursor changed.
    // Never inspect credentials, follow redirects or accept a caller's URL.
    let next, finished = false, loading = 0, limitedUntil = 0;
    const backlog = new Map();
    const seen = new Set();
    window.savedTrailRendered = ids => ids.forEach(id => backlog.delete(id));
    function observe(body, request) {
        if (body?.errors?.length) return false;
        const page = datesFromTimeline(body?.data, dates);
        if (!page) return false;
        for (const post of page.posts) backlog.set(post.url.split('/').pop(), post);
        next = undefined;
        finished = page.terminal || !page.bottom;
        if (!finished && request?.method === 'GET') {
            const url = new URL(request.url);
            const variables = JSON.parse(url.searchParams.get('variables'));
            if (!variables || typeof variables !== 'object' || Array.isArray(variables)) return true;
            if (variables.cursor === page.bottom) {
                // Empty terminal pages sometimes echo the requested cursor.
                // A repeated cursor with posts may be a stalled feed.
                finished = !page.posts.length;
            } else if (!seen.has(page.bottom)) {
                variables.cursor = page.bottom;
                url.searchParams.set('variables',JSON.stringify(variables));
                next = {request:new Request(url,request),cursor:page.bottom};
            }
        }
        return true;
    }

    window.savedTrailBookmarkPage = async () => {
        if (loading) return {state:'waiting'};
        if (limitedUntil > Date.now()) return {state:'limited'};
        if (!backlog.size && next) {
            const current = next;
            loading++;
            try {
                const response = await fetch.call(window,current.request,{
                    redirect:'error',signal:AbortSignal.timeout(20000)
                });
                if (response.status === 429) {
                    limitedUntil = Date.now() + 60000;
                    return {state:'limited'};
                }
                if (!response.ok || !observe(await response.json(),current.request)) return {state:'failed'};
                seen.add(current.cursor);
            } catch {
                return {state:'failed'};
            } finally {
                loading--;
            }
        }
        const posts = [...backlog.values()];
        backlog.clear();
        return {posts,state:finished ? 'end' : next ? 'more' : 'unknown'};
    };

    window.fetch = async function (...args) {
        const input = args[0];
        let request;
        try {
            const url = new URL(input?.url ?? input, location.href);
            if (bookmarkResponse(url.href) && (args[1]?.method ?? input?.method ?? 'GET') === 'GET') {
                request = new Request(input,args[1]);
            }
        } catch { /* Leave X's request unchanged. */ }
        if (request) loading++;
        try {
            const response = await fetch.apply(this, args);
            if (response.status === 429 && request) limitedUntil = Date.now() + 60000;
            if (response.ok && bookmarkResponse(response.url)) {
                try {
                    const copy = response.clone();
                    loading++;
                    void copy.json().then(body => observe(body,request?.url === response.url ? request : null))
                        .catch(() => {}).finally(() => loading--);
                } catch { /* An unreadable response should not interfere with X. */ }
            }
            return response;
        } finally {
            if (request) loading--;
        }
    };
    const send = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.send = function (...args) {
        this.addEventListener('load', () => {
            if (!bookmarkResponse(this.responseURL)) return;
            if (this.status === 429) limitedUntil = Date.now() + 60000;
            if (this.status !== 200) return;
            try {
                const body = this.responseType === 'json' ? this.response : JSON.parse(this.responseText);
                observe(body);
            } catch { /* No usable date metadata. */ }
        }, {once:true});
        return send.apply(this, args);
    };
})();
