// Runs once in the active tab. Never scroll, follow links or call X endpoints.
(() => {
    const onX = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(location.host);
    const historyTab = onX && /^\/i\/history(?:\/|$)/.test(location.pathname) ? selectedHistoryTab() : null;
    const isBookmarks = historyTab === 'bookmarks' || onX && /^\/i\/bookmarks(?:\/|$)/.test(location.pathname);
    const permalink = postLink(location.href);
    const selection = window.getSelection();
    // On X we need only which rows intersect the selection, never its text.
    const highlighted = isBookmarks || permalink ? Boolean(selection && !selection.isCollapsed && selection.rangeCount)
        : selection?.toString().trim().slice(0, 10000) || '';
    const posts = [];
    if (isBookmarks || permalink) {
        for (const article of postRows()) {
            if (isBookmarks && (!highlighted || !selection.getRangeAt(0).intersectsNode(article))) continue;
            const post = readPost(article, isBookmarks);
            if (post) posts.push(post);
        }
    }
    let content = '';
    if (!onX && /^https?:$/.test(location.protocol)) {
        try {
            content = pageMarkdown();
        } catch { /* A page we cannot convert is still a bookmark. */ }
    }
    return {url: location.href, title: isBookmarks || permalink ? "" : document.title, highlighted, posts, historyTab, content};
})();
