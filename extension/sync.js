// Bookmark sync runs in the service worker. This strip only shows its
// status and asks Chrome for the optional permission on a click.
const strip = document.querySelector('aside');

function syncSummary(state) {
    if (!state?.enabled) return 'Sync your Chrome bookmarks to your library. Folders become tags.';
    const skipped = state.skipped ? ' · ' + state.skipped + ' private or unsupported skipped' : '';
    if (state.phase === 'failed') return 'Bookmark sync paused. ' + state.message;
    if (state.phase === 'running') return 'Syncing Chrome bookmarks · ' + state.synced + ' of ' + state.total;
    return 'Chrome bookmarks synced · ' + state.total + ' links' + skipped;
}

function renderSync(state) {
    const text = document.createElement('p');
    text.setAttribute('role','status');
    text.textContent = syncSummary(state);
    function button(label, action) {
        const control = document.createElement('button');
        control.textContent = label;
        control.onclick = async () => {
            control.disabled = true;
            try {
                // Chrome only shows the permission prompt during the click.
                if (action !== 'disable' && !await chrome.permissions.request({permissions:['bookmarks']})) {
                    throw new Error('Allow access to bookmarks to turn on sync.');
                }
                const result = await chrome.runtime.sendMessage({browserBookmarks:{action}});
                if (!result?.ok) throw new Error(result?.error || 'Could not update bookmark sync.');
            } catch (error) {
                text.textContent = error.message;
                control.disabled = false;
            }
        };
        return control;
    }
    const controls = !state?.enabled ? [button('Turn on bookmark sync','enable')] :
        state.phase === 'failed' ? [button('Retry','sync'), button('Turn off','disable')] : [button('Turn off','disable')];
    strip.replaceChildren(text, ...controls);
}

chrome.storage.onChanged.addListener((changes, area) => {
    if (area === 'local' && changes.bookmarkSync) renderSync(changes.bookmarkSync.newValue);
});
chrome.storage.local.get('bookmarkSync').then(({bookmarkSync}) => renderSync(bookmarkSync));

if (typeof module !== 'undefined') module.exports = {syncSummary};
