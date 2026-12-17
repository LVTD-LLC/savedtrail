importScripts('model.js', 'review.js');

// Runs once in the active tab. Never scroll, follow links or call X endpoints.
function readSelection(isBookmarks, permalink) {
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
    return {url: location.href, highlighted, posts};
}

async function capture(tab) {
    const page = prepare({url: tab.url, title: tab.title});
    const link = new URL(page.url);
    const bookmarks = /^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(link.host) &&
        /^\/i\/bookmarks(?:\/|$)/.test(link.pathname);
    const permalink = postLink(page.url);
    const [{result}] = await chrome.scripting.executeScript({
        target: {tabId: tab.id}, func: readSelection, args: [bookmarks, permalink]
    });
    if (result.url !== page.url) throw new Error('Page changed. Try again.');
    const items = new Map();
    for (const post of result.posts) {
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
    const library = await chrome.tabs.create({url: 'https://savedtrail.com/library'});
    // Wait for the final document, not the initial about:blank or a login redirect.
    for (let attempt = 0; attempt < 100; attempt++) {
        await new Promise(resolve => setTimeout(resolve, 150));
        const current = await chrome.tabs.get(library.id);
        if (current.status !== 'complete' || !current.url) continue;
        if (new URL(current.url).origin !== 'https://savedtrail.com') return;
        await chrome.scripting.executeScript({
            target: {tabId: library.id}, func: review, args: [items, message]
        });
        return;
    }
}

chrome.action.onClicked.addListener(openReview);
