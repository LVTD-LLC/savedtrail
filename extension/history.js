// Explicit, tab-local session. Scroll the rendered feed first. If it stalls,
// ask the helper for the next page of the same bookmark timeline.
(() => {
    if (!/^https:\/\/(?:(?:www|mobile)\.)?(?:x|twitter)\.com\/i\/(?:bookmarks|history)(?:\/|[?#]|$)/.test(location.href)) return false;
    const shared = /^\/i\/history(?:\/|$)/.test(location.pathname);
    if (!new URL(location.href).searchParams.has('savedtrail_sync')) return false;
    if (shared && selectedHistoryTab() !== 'bookmarks') return false;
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
    const toggle = document.createElement('button');
    const stop = document.createElement('button');
    bar.append(status, toggle, stop);
    root.append(style, bar);
    document.body.append(panel);

    const confirmed = new Set();
    let dated = 0;
    const pending = new Map();
    const stepMs = 500;
    let timer;
    let idleMs = 0, settlingMs = 0, furthest = 0;
    let checking = false, paging = false, exhausted = false, stalled = '';
    let busy = false, failed = '', ending = false, closed = false, paused = false;
    function render() {
        const count = confirmed.size + ' confirmed';
        const message = 'SavedTrail · ' + count + (failed
            ? ' · ' + pending.size + ' unsaved. ' + failed
            : pending.size ? ' · ' + pending.size + ' pending'
            : ending ? ' · Finished'
            : stalled ? ' · ' + stalled
            : paused ? ' · Paused'
            : !document.hidden ? ' · Switch tabs to continue'
            : paging ? ' · Loading older bookmarks…'
            : idleMs >= 2000 ? ' · Waiting for X…' : ' · Auto-scrolling');
        if (status.textContent !== message) status.textContent = message;
        toggle.hidden = ending && !failed;
        toggle.textContent = failed || stalled ? 'Retry' : paused ? 'Resume' : 'Pause';
        stop.textContent = failed ? 'Discard pending' : ending || stalled ? 'Close' : 'Finish';
        stop.disabled = ending && busy;
    }
    function report(message, sender, respond) {
        if (message.historyStatus && sender.url === chrome.runtime.getURL('review.html')) {
            respond(status.textContent);
        }
    }
    function close(reason) {
        if (closed) return;
        const historyEnd = reason === 'complete' ? 'complete' : 'cancel';
        void chrome.runtime.sendMessage({historyEnd,confirmed:confirmed.size,dated}).catch(() => {});
        closed = true;
        chrome.runtime.onMessage.removeListener(report);
        observer.disconnect();
        window.removeEventListener('pagehide', close);
        document.removeEventListener('visibilitychange', render);
        clearTimeout(timer);
        pending.clear();
        panel.remove();
        delete globalThis.savedTrailImport;
    }
    function active() {
        if (closed || !panel.isConnected || location.href !== start) return false;
        if (!shared) return true;
        return selectedHistoryTab() === 'bookmarks';
    }
    async function flush() {
        if (busy || failed || !pending.size || !active()) return;
        busy = true;
        render();
        while (pending.size && active()) {
            const batch = [...pending.entries()].slice(0, 10);
            let count = 0;
            let error;
            try {
                const reply = await chrome.runtime.sendMessage({history:batch.map(([, post]) => post)});
                error = reply?.error;
                if (Number.isInteger(reply?.confirmed) && reply.confirmed >= 0 && reply.confirmed <= batch.length) {
                    count = reply.confirmed;
                    if (Number.isInteger(reply.dated) && reply.dated >= 0 && reply.dated <= count) dated += reply.dated;
                }
            } catch { /* Leave unacknowledged posts in the queue. */ }
            for (let i = 0; i < count; i++) {
                confirmed.add(batch[i][0]);
                pending.delete(batch[i][0]);
            }
            if (count !== batch.length) {
                failed = error || 'No reply from the extension. Refresh X History and start again.';
                break;
            }
            render();
        }
        busy = false;
        render();
    }

    // A throttled renderer, an unloaded viewport and the end of the list
    // look identical. Only a verified timeline response can finish a run.
    async function checkPage() {
        checking = true;
        try {
            const page = await chrome.runtime.sendMessage({historyPage:true});
            if (!active() || ending) return;
            if (page?.state === 'limited') {
                stalled = 'X rate limit reached. Wait before retrying.';
                return;
            }
            if (page?.state === 'failed') {
                stalled = 'X could not load older bookmarks. Retry to continue.';
                return;
            }
            if (!Array.isArray(page?.posts)) return;
            for (const post of page.posts) {
                const url = postLink(post?.url);
                if (!url || typeof post.text !== 'string' || post.text.length > 20000) continue;
                const id = url.split('/').pop();
                if (!confirmed.has(id)) pending.set(id, {url,text:post.text});
            }
            paging = page.state === 'more';
            exhausted = page.state === 'end';
            if (pending.size) idleMs = 0;
        } catch { /* Continue recovering the rendered feed if the worker restarts. */ }
        finally {
            checking = false;
            if (!closed) render();
        }
    }

    function step() {
        let visible = false, incomplete = false;
        for (const row of postRows()) {
            const rect = row.getBoundingClientRect();
            if (!rect.width || !rect.height || rect.bottom <= 0 || rect.top >= innerHeight) continue;
            visible = true;
            const post = readPost(row, true);
            if (!post) {
                incomplete = true;
                continue;
            }
            const id = post.url.split('/').pop();
            if (!confirmed.has(id)) pending.set(id, post);
        }
        // X recycles off-screen cards. Re-scan the same viewport after the
        // worker confirms it, then overlap steps so no row falls in a gap.
        if (pending.size) {
            idleMs = 0;
            void flush();
            return;
        }
        if (exhausted) return close('complete');
        // Idle time excludes foreground time, pauses and in-flight writes.
        idleMs += stepMs;
        if (idleMs >= 90000) {
            stalled = 'X stopped loading. The end of your bookmarks is unconfirmed.';
            return render();
        }
        if (idleMs === 2000) render();
        if (paging || idleMs >= 6000) {
            if (idleMs % 2000 === 0) void checkPage();
            if (paging || checking) return;
        }
        // Re-cross the loading threshold when the feed has gone blank or
        // stopped at the bottom. Never count that movement as new progress.
        const recover = idleMs % 10000 === 5000;
        if (!visible && !recover) return;
        if (incomplete && settlingMs < 2000) {
            settlingMs += stepMs;
            return;
        }
        settlingMs = 0;
        const before = window.scrollY;
        const distance = Math.ceil(innerHeight * 0.7);
        window.scrollBy({top:recover ? -2*distance : distance, behavior:'instant'});
        if (window.scrollY > furthest) {
            furthest = window.scrollY;
            idleMs = 0;
        }
        // Chromium can defer native scroll events until the next paint.
        // Notify the virtualized timeline when a hidden tab actually moved.
        if (document.hidden && window.scrollY !== before) {
            document.dispatchEvent(new Event('scroll', {bubbles:true}));
        }
        if (recover) window.dispatchEvent(new Event('resize'));
    }
    async function tick() {
        if (closed) return;
        if (!active()) return close();
        if (!ending && !failed && !stalled && !paused && document.hidden) {
            if (!busy && !checking) step();
            // Chained page timers can slow to one per minute in hidden tabs.
            // Only request the next step while this import is running.
            if (!closed) {
                try {
                    if (await chrome.runtime.sendMessage({historyTick:true}) === true) {
                        void tick();
                        return;
                    }
                } catch { /* Fall back to the page timer if the worker restarts. */ }
            }
        }
        if (!closed) timer = setTimeout(tick, stepMs);
    }
    const observer = new MutationObserver(() => {
        if (!active()) close();
    });
    observer.observe(document.body, {subtree:true, childList:true, characterData:true,
        attributeFilter:['aria-selected','aria-current','aria-pressed']});
    chrome.runtime.onMessage.addListener(report);
    window.addEventListener('pagehide', close, {once:true});
    document.addEventListener('visibilitychange', render);
    toggle.onclick = () => {
        if (stalled) {
            stalled = '';
            paused = false;
            idleMs = 0;
            render();
        } else if (failed) {
            failed = '';
            void flush();
        } else {
            paused = !paused;
            idleMs = 0;
            render();
        }
    };
    stop.onclick = () => {
        if (failed || ending || stalled) return close();
        ending = true;
        observer.disconnect();
        render();
    };
    render();
    void tick();
    return true;
})();
