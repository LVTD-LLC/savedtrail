// Runs at document_start only in the temporary import tab. Observe X's own
// bookmark responses. Do not copy headers, cookies, or response bodies to
// the extension. The isolated importer looks up dates only for rendered IDs.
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
        for (const instruction of timeline.instructions) {
            if (!Array.isArray(instruction?.entries)) continue;
            for (const entry of instruction.entries) {
                const result = entry?.content?.itemContent?.tweet_results?.result;
                const post = result?.tweet ?? result;
                const id = post?.rest_id ?? post?.legacy?.id_str;
                record(dates, id, entry?.sortIndex ?? entry?.sort_index, post?.legacy?.created_at);
            }
        }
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
            /^\/i\/api\/graphql\/[^/]+\/(Bookmarks|BookmarkFolderTimeline|BookmarksTimeline)$/.test(link.pathname)) ||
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
    window.fetch = async function (...args) {
        const response = await fetch.apply(this, args);
        if (response.ok && bookmarkResponse(response.url)) {
            try {
                void response.clone().json().then(body => datesFromTimeline(body?.data, dates)).catch(() => {});
            } catch { /* An unreadable response should not interfere with X. */ }
        }
        return response;
    };
    const send = XMLHttpRequest.prototype.send;
    XMLHttpRequest.prototype.send = function (...args) {
        this.addEventListener('load', () => {
            if (this.status !== 200 || !bookmarkResponse(this.responseURL)) return;
            try {
                const body = this.responseType === 'json' ? this.response : JSON.parse(this.responseText);
                datesFromTimeline(body?.data, dates);
            } catch { /* No usable date metadata. */ }
        }, {once:true});
        return send.apply(this, args);
    };
})();
