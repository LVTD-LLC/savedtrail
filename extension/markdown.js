// Run in the isolated world on demand. Walk the live DOM read-only, without
// serializing the page, loading resources or reading form values.
function pageMarkdown() {
    const skip = [
        'script, style, noscript, template, svg, canvas, iframe, object, embed, audio, video',
        'nav, aside, footer, dialog, [role="navigation"], [role="banner"], [role="complementary"]',
        '[role="dialog"], [role="contentinfo"], [role="menu"], [role="toolbar"]',
        'form, input, button, select, textarea, [role="textbox"], [contenteditable]:not([contenteditable="false"])',
        '[hidden], [inert], [aria-hidden="true"]'
    ].join(', ');
    function excluded(node) {
        if (node.matches(skip)) return true;
        const style = getComputedStyle(node);
        return style.display === 'none' || style.visibility === 'hidden' ||
            style.contentVisibility === 'hidden' || style.opacity === '0';
    }

    // Prefer a single article over the surrounding site. On a feed keep the
    // main column instead of arbitrarily selecting the first story.
    const main = document.querySelector('main, [role="main"]') ||
        document.querySelector('[itemprop="articleBody"], .post-content, .entry-content');
    const articles = (main || document).querySelectorAll('article, [role="article"]');
    const article = articles.length === 1 ? articles[0] : null;
    const blocks = new Set(['p','section','div','article','main','header','figure','figcaption',
        'address','details','summary','dl','dt','dd','table','caption','ul','ol']);
    const tables = new Set(['table','tbody','thead','tfoot','tr']);
    const emphasis = {strong:'**', b:'**', em:'*', i:'*', del:'~~', s:'~~'};

    // Bound work even on very large or deeply nested pages. The server
    // accepts 10,000 Unicode characters, including the Markdown syntax.
    const limit = 10000;
    let nodes = 20000;
    let remaining = 2 * limit;
    function text(value, literal = false) {
        const clean = value.slice(0, remaining + limit).replaceAll('\0', '');
        const part = (literal ? clean : clean.replace(/\s+/g, ' ')).slice(0, remaining);
        remaining -= part.length;
        return literal ? part : part.replace(/[\\`*_[\]<>]/g, '\\$&');
    }
    function destination(raw) {
        if (!raw || raw.length > 1800 || !URL.canParse(raw, document.baseURI)) return '';
        const url = new URL(raw, document.baseURI);
        if (!/^https?:$/.test(url.protocol) || url.username || url.password || url.href.length > 1800) return '';
        const href = url.href.replaceAll('(', '%28').replaceAll(')', '%29');
        return href.length <= remaining ? text(href, true) : '';
    }
    function children(node, depth, literal) {
        const tag = node.localName;
        const list = tag === 'ul' || tag === 'ol';
        let number = tag === 'ol' ? node.start : 1;
        const parts = [];
        for (let child = node.firstChild; child && nodes > 0 && remaining > 0; child = child.nextSibling) {
            nodes--;
            if (tag === 'details' && !node.open && child.localName !== 'summary') continue;
            const part = render(child, depth + 1, literal);
            if (literal || child.localName === 'br') {
                parts.push(part);
            } else if (child.nodeType === Node.TEXT_NODE && (list || tables.has(tag)) && !part.trim()) {
                continue; // HTML indentation between rows or list items.
            } else if (list && child.localName === 'li') {
                const marker = tag === 'ol' ? number++ + '. ' : '- ';
                const item = part.trim().replace(/\n(?=.)/g, '\n' + ' '.repeat(marker.length));
                if (item) parts.push(marker + item + '\n');
            } else if (tag === 'tr' && (child.localName === 'th' || child.localName === 'td')) {
                parts.push('| ' + part.trim().replace(/\s+/g, ' ').replaceAll('|', '\\|') + ' ');
            } else if (part) {
                // Merge whitespace only at boundaries, never inside code.
                const last = parts.at(-1) || '';
                if (part.startsWith('\n') && last) {
                    parts[parts.length - 1] = last.trimEnd();
                    parts.push(part);
                } else {
                    const next = last.endsWith('\n') || last.endsWith(' ') ? part.trimStart() : part;
                    if (next) parts.push(next);
                }
            }
        }
        return parts.join('');
    }

    function render(node, depth = 0, literal = false) {
        if (depth > 100) return '';
        if (node.nodeType === Node.TEXT_NODE) return text(node.data, literal);
        if (node.nodeType !== Node.ELEMENT_NODE || excluded(node)) return '';
        const tag = node.localName;
        if (tag === 'br') return literal ? '\n' : '  \n';
        if (tag === 'header' && !node.closest('main, article, [role="main"], [role="article"]')) return '';
        const code = tag === 'pre' || tag === 'code';
        const body = children(node, depth, literal || code);
        if (literal) return body;
        if (tag === 'img') {
            const alt = text(node.getAttribute('alt') || '').trim();
            const src = alt && destination(node.currentSrc || node.getAttribute('src'));
            return src ? '![' + alt + '](' + src + ')' : alt;
        }
        if (tag === 'hr') return '\n\n---\n\n';
        const value = body.trim();
        if (!value) return body;
        if (code) {
            let width = tag === 'pre' ? 3 : 1;
            for (const match of body.matchAll(/`+/g)) width = Math.max(width, match[0].length + 1);
            const fence = '`'.repeat(width);
            if (tag === 'pre') return '\n\n' + fence + '\n' + body.trimEnd() + '\n' + fence + '\n\n';
            const pad = value.startsWith('`') || value.endsWith('`') ? ' ' : '';
            return fence + pad + value + pad + fence;
        }
        if (tag === 'a') {
            const href = destination(node.getAttribute('href'));
            return href ? '[' + value + '](' + href + ')' : body;
        }
        if (Object.hasOwn(emphasis, tag)) {
            const mark = emphasis[tag];
            return (body.startsWith(' ') ? ' ' : '') + mark + value + mark + (body.endsWith(' ') ? ' ' : '');
        }
        if (/^h[1-6]$/.test(tag)) return '\n\n' + '#'.repeat(Number(tag[1])) + ' ' + value + '\n\n';
        if (tag === 'blockquote') return '\n\n> ' + value.replaceAll('\n', '\n> ') + '\n\n';
        if (tag === 'tr') {
            const divider = node.rowIndex === 0 ? '| --- '.repeat(node.cells.length) + '|\n' : '';
            return value + ' |\n' + divider;
        }
        if (blocks.has(tag)) return '\n\n' + value + '\n\n';
        return body;
    }

    for (const root of new Set([article, main, document.body])) {
        if (!root) continue;
        let ancestor = root.parentElement;
        while (ancestor && !excluded(ancestor) && !ancestor.matches('details:not([open])')) {
            ancestor = ancestor.parentElement;
        }
        if (ancestor) continue;
        const result = render(root).trim();
        if (result) return Array.from(result.slice(0, 2 * limit)).slice(0, limit).join('').toWellFormed();
    }
    return '';
}
