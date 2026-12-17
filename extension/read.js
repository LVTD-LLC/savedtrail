// Runs once in the active tab. Never scroll, follow links or call X endpoints.
(() => {
    const onX = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(location.host);
    const historyTab = onX && /^\/i\/history(?:\/|$)/.test(location.pathname) ? selectedHistoryTab() : null;
    const isBookmarks = historyTab === 'bookmarks' || onX && /^\/i\/bookmarks(?:\/|$)/.test(location.pathname);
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
    return {url: location.href, title: document.title, highlighted, posts, historyTab};
})();
