async function capture(tab) {
    // Chrome can omit URL and title from the action event. Get them in
    // the same document snapshot as the selection instead.
    const frames = await chrome.scripting.executeScript({
        target: {tabId: tab.id}, files: ['model.js','read.js']
    }).catch(() => []);
    const result = frames[0]?.result;
    if (!result || !URL.canParse(result.url)) {
        throw new Error('Chrome cannot read this tab. Try a regular web page, not New Tab, Extensions or the Chrome Web Store. If you are on a website, check SavedTrail’s site access in Chrome.');
    }
    const page = prepare(result);
    const link = new URL(page.url);
    const onX = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(link.host);
    const history = onX && /^\/i\/history(?:\/|$)/.test(link.pathname);
    if (history && result.historyTab === 'likes') {
        throw new Error('Choose Bookmarks in X History, wait for the posts to load, then reopen SavedTrail. No posts saved.');
    }
    // No reliable tab signal: offer explicit confirmation, never auto-save
    // a selection or the History container itself.
    if (history && result.historyTab !== 'bookmarks') return [];
    const bookmarks = history || (onX && /^\/i\/bookmarks(?:\/|$)/.test(link.pathname));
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
    if (bookmarks && !result.highlighted) return [];
    if (bookmarks) throw new Error('Select text inside a post or clear the selection to import history.');
    return [prepare({...page, url: permalink || page.url, context: result.highlighted})];
}
