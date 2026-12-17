// Explicit, tab-local session. Scroll the rendered feed without clicking,
// reading X credentials or calling X endpoints.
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
    const toggle = document.createElement('button');
    const stop = document.createElement('button');
    bar.append(status, toggle, stop);
    root.append(style, bar);
    document.body.append(panel);

    const confirmed = new Set();
    const pending = new Map();
    const stepMs = 500;
    let timer;
    let idleMs = 0, settlingMs = 0;
    let busy = false, failed = '', ending = false, closed = false, paused = false;
    function stalled() {
        return idleMs >= 15000;
    }
    function render() {
        const count = confirmed.size + ' confirmed';
        const message = 'SavedTrail · ' + count + (failed
            ? ' · ' + pending.size + ' unsaved. ' + failed
            : pending.size ? ' · ' + pending.size + ' pending'
            : ending ? ' · Finished'
            : paused ? ' · Paused'
            : stalled() ? ' · No more posts loaded'
            : idleMs >= 2000 ? ' · Waiting for X…' : ' · Auto-scrolling');
        if (status.textContent !== message) status.textContent = message;
        toggle.hidden = ending && !failed;
        toggle.textContent = failed ? 'Retry' : paused || stalled() ? 'Resume' : 'Pause';
        stop.textContent = failed ? 'Discard pending' : ending || stalled() ? 'Close' : 'Finish';
        stop.disabled = ending && busy;
    }
    function guard(event) {
        if (event.composedPath().includes(panel)) return;
        if (event.key === 'Tab' && (event.ctrlKey || event.altKey || event.metaKey)) return;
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
        window.removeEventListener('pagehide', close);
        clearTimeout(timer);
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
            let error;
            try {
                const reply = await chrome.runtime.sendMessage({history:batch.map(([, post]) => post)});
                error = reply?.error;
                if (Number.isInteger(reply?.confirmed) && reply.confirmed <= batch.length) count = reply.confirmed;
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
        // Count only active ticks. A stalled feed and the end of history
        // look alike, so leave a way to resume either one.
        idleMs += stepMs;
        if (idleMs === 2000 || stalled()) render();
        // A virtualized feed may briefly unmount every row during a load.
        // Wait there, but don't let one unsupported card block the feed.
        if (!visible || stalled()) return;
        if (incomplete && settlingMs < 2000) {
            settlingMs += stepMs;
            return;
        }
        settlingMs = 0;
        const before = window.scrollY;
        window.scrollBy({top: Math.ceil(innerHeight * 0.7), behavior: 'instant'});
        // Chromium can defer native scroll events until the next paint.
        // Notify the virtualized timeline when a hidden tab actually moved.
        if (document.hidden && window.scrollY !== before) {
            document.dispatchEvent(new Event('scroll', {bubbles:true}));
        }
    }
    async function tick() {
        if (closed) return;
        if (!active()) return close();
        if (!ending && !failed && !paused && !stalled()) {
            if (!busy) step();
            // Chained page timers can slow to one per minute in hidden tabs.
            // Only request the next step while this import is running.
            if (document.hidden && !stalled()) {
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
    window.addEventListener('pagehide', close, {once:true});
    toggle.onclick = () => {
        if (failed) {
            failed = '';
            void flush();
        } else {
            paused = !paused && !stalled();
            idleMs = 0;
            render();
        }
    };
    stop.onclick = () => {
        if (failed || ending || stalled()) return close();
        ending = true;
        observer.disconnect();
        render();
    };
    render();
    void tick();
    return true;
})();
