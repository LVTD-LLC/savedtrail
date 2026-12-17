function postLink(raw) {
    if (!URL.canParse(raw)) return null;
    const url = new URL(raw);
    if (!/^https?:$/.test(url.protocol) || url.username || url.password ||
        !/^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(url.host)) return null;
    const match = url.pathname.match(/^\/(\w{1,15}|i\/web)\/status\/(\d{1,20})(?:\/(?:photo|video)\/\d+)?\/?$/);
    return match ? 'https://x.com/' + match[1] + '/status/' + match[2] : null;
}

function prepare({url, title, context}) {
    const link = new URL(url);
    if (!/^https?:$/.test(link.protocol) || link.username || link.password || link.href.length > 1800) {
        throw new Error('Choose a normal HTTP or HTTPS page with a shorter URL.');
    }
    const encoder = new TextEncoder();
    let remaining = 500;
    let label = '';
    for (const char of title?.trim() || link.hostname) {
        remaining -= encoder.encode(char).length;
        if (remaining < 0) break;
        label += char;
    }
    return {url: link.href, title: label, context: Array.from(context || '').slice(0, 4000).join('')};
}

function preparePost(url, text) {
    const author = url.split('/')[3];
    const label = author === 'i' ? 'X' : 'X · @' + author;
    const title = label + ' — ' + (text || url.split('/').pop());
    return {...prepare({url, title}), content:text};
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
    const body = row.querySelector(legacy ? '[data-testid="tweetText"]' : '[id$="-text"]');
    const text = Array.from(body?.innerText.trim() || '').slice(0, 10000).join('');
    if (!text && !row.querySelector('[id$="-attachments"],[data-testid="tweetPhoto"],video,[data-testid="card.wrapper"]')) return null;
    return {url, text};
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

if (typeof module !== 'undefined') module.exports = {prepare, preparePost, postLink, selectedHistoryTab, readPost};
