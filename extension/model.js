function postLink(raw) {
    if (!URL.canParse(raw)) return null;
    const url = new URL(raw);
    if (!/^https?:$/.test(url.protocol) || url.username || url.password ||
        !/^(?:(?:www|mobile)\.)?(?:x|twitter)\.com$/.test(url.host)) return null;
    const match = url.pathname.match(/^\/(\w{1,15}|i\/web)\/status\/(\d{1,20})(?:\/(?:photo|video)\/\d+)?\/?$/);
    return match ? 'https://x.com/' + match[1] + '/status/' + match[2] : null;
}

function prepare({url, title, context}) {
    const link = new URL(url);
    if (!/^https?:$/.test(link.protocol) || link.username || link.password || link.href.length > 1800) {
        throw new Error('Choose a normal HTTP or HTTPS page with a shorter URL.');
    }
    const encoder = new TextEncoder();
    let remaining = 500;
    let label = '';
    for (const char of title?.trim() || link.hostname) {
        remaining -= encoder.encode(char).length;
        if (remaining < 0) break;
        label += char;
    }
    return {url: link.href, title: label, context: Array.from(context || '').slice(0, 4000).join('')};
}

if (typeof module !== 'undefined') module.exports = {prepare, postLink};
