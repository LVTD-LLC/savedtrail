importScripts('model.js');

// Runs once in the active tab. Never scroll, follow links or call X endpoints.
function readSelection() {
    const onX = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(location.host);
    const isBookmarks = onX && /^\/i\/bookmarks(?:\/|$)/.test(location.pathname);
    const permalink = onX && location.pathname.includes('/status/');
    const selection = window.getSelection();
    const highlighted = selection?.toString().trim().slice(0, 10000) || '';
    const posts = [];
    if (isBookmarks || permalink) {
        for (const article of document.querySelectorAll('article[data-testid="tweet"]')) {
            if (isBookmarks && (!highlighted || !selection.getRangeAt(0).intersectsNode(article))) continue;
            const anchor = article.querySelector('a[href*="/status/"] time')?.closest('a');
            if (!anchor) continue;
            const body = article.querySelector('[data-testid="tweetText"]');
            posts.push({url: anchor.href, text: body?.innerText.slice(0, 10000) || ''});
        }
    }
    return {url: location.href, title: document.title, highlighted, posts};
}

async function capture(tab) {
    // Chrome can omit URL and title from the action event. Get them in
    // the same document snapshot as the selection instead.
    const frames = await chrome.scripting.executeScript({
        target: {tabId: tab.id}, func: readSelection
    }).catch(() => []);
    const result = frames[0]?.result;
    if (!result || !URL.canParse(result.url)) {
        throw new Error('Chrome cannot read this tab. Try a regular web page, not New Tab, Extensions or the Chrome Web Store. If you are on a website, check SavedTrail’s site access in Chrome.');
    }
    const page = prepare(result);
    const link = new URL(page.url);
    const bookmarks = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(link.host) &&
        /^\/i\/bookmarks(?:\/|$)/.test(link.pathname);
    const permalink = postLink(page.url);
    const items = new Map();
    for (const post of (bookmarks || permalink) ? result.posts : []) {
        const url = postLink(post.url);
        if (!url) continue;
        const id = url.split('/').pop();
        if (permalink && !permalink.endsWith('/' + id)) continue;
        const author = url.split('/')[3];
        items.set(id, prepare({url, title: 'X · @' + author + ' — ' + (post.text || id), context: post.text}));
    }
    if (items.size > 20) throw new Error('Select up to 20 posts at once.');
    if (items.size) return [...items.values()];
    if (bookmarks) throw new Error('Highlight text across the posts you want on X Bookmarks, then click SavedTrail. You can also open a single post.');
    return [prepare({...page, url: permalink || page.url, context: result.highlighted})];
}

async function openReview(tab) {
    let items = [], message = '';
    try {
        items = await capture(tab);
    } catch (error) {
        message = error.message || 'Open a web page and try again.';
    }
    const id = crypto.randomUUID();
    pending.set(id, {items, message});
    setTimeout(() => pending.delete(id), 30000);
    await chrome.tabs.create({url: chrome.runtime.getURL('review.html#' + id)});
}

// One-shot handoff: no page content, titles or URLs in history or storage.
const pending = new Map();
chrome.runtime.onMessage.addListener((id, sender, respond) => {
    if (sender.url !== chrome.runtime.getURL('review.html#' + id)) return;
    respond(pending.get(id) || null);
    pending.delete(id);
});
chrome.action.onClicked.addListener(openReview);
