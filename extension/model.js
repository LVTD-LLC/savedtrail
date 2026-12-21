function validPostId(id) {
    return typeof id === 'string' && /^[1-9]\d{0,19}$/.test(id) && BigInt(id) <= 18446744073709551615n;
}

function postLink(raw) {
    if (!URL.canParse(raw)) return null;
    const url = new URL(raw);
    if (!/^https?:$/.test(url.protocol) || url.username || url.password ||
        !/^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(url.host)) return null;
    const match = url.pathname.match(/^\/(\w{1,15}|i\/web)\/status\/(\d{1,20})(?:\/(?:photo|video)\/\d+)?\/?$/);
    return match && validPostId(match[2]) ? 'https://x.com/' + match[1] + '/status/' + match[2] : null;
}

// Check the address, embedded links and visible URLs. Also catch encoded
// query keys and redirects that contain another URL.
function privateLink(url) {
    if (url.username || url.password) return true;
    let value = url.href;
    for (let i = 0; i < 3; i++) {
        if (/[?&#;](?:auth|authorization|code|key|api[_-]?key|sid|session(?:id)?|sig|[\w-]*(?:token|signature|secret|csrf|password))=/i.test(value) ||
            /\/(?:log[-_]?out|sign[-_]?out)(?:[/?#.]|$)/i.test(value)) return true;
        if (!value.includes('%')) break;
        value = value.replace(/%([a-f\d]{2})/ig, (_, hex) => String.fromCharCode(parseInt(hex,16)));
    }
    return false;
}

function redactLinks(value) {
    return value.replace(/https?:\/\/[^\s<>"']+/gi, raw =>
        URL.canParse(raw) && privateLink(new URL(raw)) ? '[private link]' : raw);
}

// The signed-in user's own Saved page, on any of Reddit's web fronts.
function redditSaved(raw) {
    if (!URL.canParse(raw)) return null;
    const url = new URL(raw);
    if (url.protocol !== 'https:' || !/^(?:www|old|new|sh)\.reddit\.com$/.test(url.host)) return null;
    return url.pathname.match(/^\/u(?:ser)?\/([\w-]{1,20})\/saved\/?$/)?.[1] ?? null;
}

function prepare({url, title, context}) {
    const link = new URL(url);
    if (!/^https?:$/.test(link.protocol) || link.username || link.password || link.href.length > 1800) {
        throw new Error('Choose a normal HTTP or HTTPS page with a shorter URL.');
    }
    if (privateLink(link)) throw new Error('This address may contain a private access code. Open a public link to save it.');
    const encoder = new TextEncoder();
    let remaining = 500;
    let label = '';
    for (const char of redactLinks(title?.trim() || link.hostname)) {
        remaining -= encoder.encode(char).length;
        if (remaining < 0) break;
        label += char;
    }
    return {url: link.href, title: label, context: Array.from(redactLinks(context || '')).slice(0, 4000).join('')};
}

function preparePost(url, publishedAt) {
    const fields = {url, post_id:url.split('/').pop()};
    const published = Date.parse(publishedAt);
    if (Number.isFinite(published) && published <= Date.now()) {
        fields.published_at = new Date(published).toISOString();
    }
    return fields;
}

// X's newer timeline wraps each post in a labelled row. Quoted posts
// and media can have their own status links, so use the row's timestamp.
function postRows() {
    return document.querySelectorAll(
        ':is(main, [role="main"], [data-testid="primaryColumn"]) ' +
        ':is(article[data-testid="tweet"], [role="article"][aria-labelledby])'
    );
}

function readPost(row, bookmarks) {
    if (row.closest('[data-testid="placementTracking"], [role="dialog"]')) return null;
    const legacy = row.matches('article[data-testid="tweet"]');
    if (!legacy && (row.querySelector('[id$="-promoted"]') ||
        (bookmarks && !row.querySelector('[data-engagement-action="bookmark"] [aria-pressed="true"]')))) return null;
    const anchor = legacy ? row.querySelector('a[href*="/status/"] time')?.closest('a')
        : row.querySelector('a[id$="-time"][href*="/status/"]');
    const url = postLink(anchor?.href);
    if (!url) return null;
    const publishedAt = anchor.querySelector?.('time')?.dateTime;
    return {url, publishedAt};
}

// X also puts Bookmarks and Likes at the same /i/history URL. Never
// assume the first tab is active, or infer it from individual saved tweets.
function selectedHistoryTab(root = document) {
    const chosen = root.querySelectorAll(
        'main [role="tab"][aria-selected="true"], main [role="tablist"] [aria-current="page"], ' +
        'main nav [aria-current="page"], main [role="tab"][aria-pressed="true"]'
    );
    let bookmarks = false;
    for (const tab of chosen) {
        const label = (tab.textContent + ' ' + (tab.getAttribute('aria-label') || '')).trim();
        // The current layout renders the same tab label twice without a space.
        if (/\b(?:likes){1,2}\b/i.test(label)) return 'likes';
        if (/\b(?:bookmarks){1,2}\b/i.test(label) || /\/i\/bookmarks\b/.test(tab.getAttribute('href') || '')) bookmarks = true;
    }
    return bookmarks ? 'bookmarks' : null;
}

if (typeof module !== 'undefined') module.exports = {prepare, preparePost, postLink, redactLinks, redditSaved, selectedHistoryTab, readPost};
