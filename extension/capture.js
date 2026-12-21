async function capture(tab) {
    // Chrome can omit URL and title from the action event. Get them in
    // the same document snapshot as the selection instead.
    const frames = await chrome.scripting.executeScript({
        target: {tabId: tab.id}, files: ['model.js','markdown.js','read.js']
    }).catch(() => []);
    // A restricted HTTP(S) tab may still expose its title and URL. Keep
    // History and post detection below even when injection was unavailable.
    const result = frames[0]?.result ?? {url:tab.url, title:tab.title, posts:[]};
    if (!URL.canParse(result.url)) {
        throw new Error('Chrome cannot read this tab. Try a regular web page or check SavedTrail’s site access in Chrome.');
    }
    const page = prepare({...result, context:typeof result.highlighted === 'string' ? result.highlighted : ''});
    const link = new URL(page.url);
    // The Saved listing is a place to import from, not a page to bookmark.
    if (redditSaved(page.url)) return [];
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
        items.set(id, preparePost(url, post.publishedAt));
    }
    if (items.size > 20) throw new Error('Select up to 20 posts at once.');
    if (items.size) return [...items.values()];
    if (bookmarks && !result.highlighted) return [];
    if (bookmarks) throw new Error('Select text inside a post or clear the selection to import history.');
    if (permalink) return [preparePost(permalink)];
    if (!onX && result.content) page.content = result.content;
    return [page];
}
