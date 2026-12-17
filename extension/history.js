// Explicit, tab-local session. Observe what the reader brings into view;
// never move the page, trigger clicks, read X credentials or call X endpoints.
(() => {
    if (!/^https:\/\/(?:(?:www|mobile)\.)?(?:x|twitter)\.com\/i\/(?:bookmarks|history)(?:\/|[?#]|$)/.test(location.href)) return false;
    const shared = /^\/i\/history(?:\/|$)/.test(location.pathname);
    const initialTab = shared ? selectedHistoryTab() : null;
    if (initialTab === 'likes') return false;
    // Some X layouts expose no selected-tab state. User explicitly confirmed
    // Bookmarks in the popup. Stop before any page action could change feeds.
    const manual = shared && !initialTab;
    if (globalThis.savedTrailImport?.isConnected) return true;
    const start = location.href;
    const panel = document.createElement('div');
    globalThis.savedTrailImport = panel;
    panel.style.cssText = 'position:fixed;bottom:18px;left:50%;transform:translateX(-50%);z-index:2147483647;max-width:95vw';
    const root = panel.attachShadow({mode:'closed'});
    const style = document.createElement('style');
    style.textContent = `
        div {display:flex;align-items:center;gap:12px;padding:12px 16px;
             font:14px/1.4 system-ui;background:#171717;color:white;border:1px solid #555;
             border-radius:18px;box-shadow:0 6px 24px #0004;width:max-content;max-width:85vw}
        span {max-width:320px}
        button {border:0;border-radius:20px;background:white;color:#111;cursor:pointer;
                padding:8px 14px;font:600 13px system-ui}
    `;
    const bar = document.createElement('div');
    const status = document.createElement('span');
    status.setAttribute('role','status');
    const retry = document.createElement('button');
    retry.textContent = 'Retry';
    const stop = document.createElement('button');
    bar.append(status, retry, stop);
    root.append(style, bar);
    document.body.append(panel);

    const confirmed = new Set();
    const pending = new Map();
    let busy = false, failed = false, ending = false, closed = false, frame;
    function render() {
        const count = confirmed.size + ' confirmed';
        status.textContent = 'SavedTrail · ' + count + (failed
            ? ' · ' + pending.size + ' unsaved. Check your SavedTrail sign-in.'
            : pending.size ? ' · ' + pending.size + ' pending'
            : ending ? ' · Finished' : ' · Scroll to save more');
        retry.hidden = !failed;
        stop.textContent = failed ? 'Discard pending' : ending ? 'Close' : 'Finish';
        stop.disabled = ending && busy;
    }
    function guard(event) {
        if (event.composedPath().includes(panel)) return;
        if (event.type === 'keydown' && !['Enter',' ','ArrowLeft','ArrowRight','Tab'].includes(event.key)) return;
        close();
    }
    const actions = ['pointerdown', 'click', 'keydown'];
    if (manual) {
        for (const action of actions) window.addEventListener(action, guard, true);
    }
    function close() {
        for (const action of actions) window.removeEventListener(action, guard, true);
        closed = true;
        observer.disconnect();
        cancelAnimationFrame(frame);
        window.removeEventListener('scroll', schedule, true);
        window.removeEventListener('pagehide', close);
        document.removeEventListener('visibilitychange', schedule);
        clearInterval(check);
        pending.clear();
        panel.remove();
        delete globalThis.savedTrailImport;
    }
    function active() {
        if (closed || !panel.isConnected || location.href !== start) return false;
        if (!shared) return true;
        const current = selectedHistoryTab();
        return manual ? current !== 'likes' : current === 'bookmarks';
    }
    async function flush() {
        if (busy || failed || !pending.size || !active()) return;
        busy = true;
        render();
        while (pending.size && active()) {
            const batch = [...pending.entries()].slice(0, 10);
            let count = 0;
            try {
                const reply = await chrome.runtime.sendMessage({history:batch.map(([, post]) => post)});
                if (Number.isInteger(reply?.confirmed) && reply.confirmed <= batch.length) count = reply.confirmed;
            } catch { /* Leave unacknowledged posts in the queue. */ }
            for (let i = 0; i < count; i++) {
                confirmed.add(batch[i][0]);
                pending.delete(batch[i][0]);
            }
            if (count !== batch.length) {
                failed = true;
                break;
            }
            render();
        }
        busy = false;
        render();
    }

    function scan() {
        frame = null;
        if (!active() || ending || failed || document.hidden) return;
        for (const article of document.querySelectorAll(':is(main, [role="main"], [data-testid="primaryColumn"]) article[data-testid="tweet"]')) {
            const rect = article.getBoundingClientRect();
            if (!rect.width || !rect.height || rect.bottom <= 0 || rect.top >= innerHeight ||
                article.closest('[data-testid="placementTracking"], [role="dialog"]')) continue;
            const anchor = article.querySelector('a[href*="/status/"] time')?.closest('a');
            const url = postLink(anchor?.href);
            if (!url) continue;
            const id = url.split('/').pop();
            if (confirmed.has(id) || pending.has(id)) continue;
            const text = article.querySelector('[data-testid="tweetText"]')?.innerText.trim() || '';
            // Let partially mounted cards finish rendering before committing.
            if (!text && !article.querySelector('[data-testid="tweetPhoto"],video,[data-testid="card.wrapper"]')) continue;
            pending.set(id, {url, text:text.slice(0, 10000)});
        }
        render();
        void flush();
    }
    function schedule() {
        if (!frame && !ending && !failed) frame = requestAnimationFrame(scan);
    }
    const observer = new MutationObserver(() => {
        if (!active()) return close();
        schedule();
    });
    observer.observe(document.body, {subtree:true, childList:true, characterData:true,
        attributeFilter:['aria-selected','aria-current','aria-pressed']});
    window.addEventListener('scroll', schedule, true);
    document.addEventListener('visibilitychange', schedule);
    window.addEventListener('pagehide', close, {once:true});
    const check = setInterval(() => { if (!active()) close(); }, 500);
    retry.onclick = () => {
        failed = false;
        void flush();
        schedule();
    };
    stop.onclick = () => {
        if (failed || ending) return close();
        ending = true;
        observer.disconnect();
        render();
    };
    render();
    schedule();
    return true;
})();
