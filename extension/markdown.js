// Run in the isolated world on demand. Walk the live DOM read-only, without
// serializing the page, loading resources or reading form values.
function pageMarkdown(page = location) {
    const wiki = /(^|\.)wikipedia\.org$/.test(page.hostname);
    const paper = page.hostname === 'arxiv.org' && page.pathname.startsWith('/abs/');
    const discussion = page.hostname === 'news.ycombinator.com' && page.pathname === '/item';
    const skip = [
        'script, style, noscript, template, svg, canvas, iframe, object, embed, audio, video',
        'nav, aside, footer, dialog, [role="navigation"], [role="banner"], [role="complementary"]',
        '[role="dialog"], [role="contentinfo"], [role="menu"], [role="toolbar"]',
        'form, input, button, select, textarea, [role="textbox"], [contenteditable]:not([contenteditable="false"])',
        '[hidden], [inert], [aria-hidden="true"], [role="button"], [role="search"]',
        '.sidebar, .breadcrumb, .breadcrumbs, .site-header, .site-footer, .social-share, .table-of-contents',
        ...(wiki ? ['.mw-editsection, .infobox, .navbox, .reference, .reflist, .mw-references-wrap, section[aria-labelledby="References"], #References, .noprint, .shortdescription'] : []),
        ...(paper ? ['.descriptor, .mobile-submission-download, .metatable'] : [])
    ].join(', ');
    function excluded(node) {
        if (node.matches(skip)) return true;
        const style = getComputedStyle(node);
        return style.display === 'none' || style.visibility === 'hidden' ||
            style.contentVisibility === 'hidden' || style.opacity === '0';
    }

    // Prefer a single article over the surrounding site. On a feed keep the
    // main column instead of arbitrarily selecting the first story.
    const bodies = document.querySelectorAll('[itemprop="articleBody"], .post-content, .entry-content');
    const main = (wiki && document.querySelector('.mw-parser-output')) ||
        (paper && document.querySelector('#abs')) ||
        (bodies.length === 1 && bodies[0]) ||
        document.querySelector('main, [role="main"]');
    const articles = (main || document).querySelectorAll('article, [role="article"]');
    const article = articles.length === 1 ? articles[0] : null;
    const blocks = new Set(['p','section','div','article','main','header','figure','figcaption',
        'address','details','summary','dl','dt','dd','table','caption','ul','ol']);
    const tables = new Set(['table','tbody','thead','tfoot','tr']);
    // Only make a Markdown table when there is a real header row.
    // Older blogs often wrap the entire article in nested table cells.
    function dataRow(node) {
        if (node.localName !== 'tr') return false;
        const table = node.closest('table');
        const header = table?.rows[0];
        return header && header.cells.length >= 2 && header.cells.length <= 32 &&
            header.cells.length === node.cells.length && !table.matches('[role="presentation"], [role="none"]') &&
            (header.parentElement.localName === 'thead' || Array.from(header.cells).every(cell => cell.localName === 'th'));
    }
    const emphasis = {strong:'**', b:'**', em:'*', i:'*', del:'~~', s:'~~'};

    // Bound work even on very large or deeply nested pages. The server
    // accepts 10,000 Unicode characters, including the Markdown syntax.
    const limit = 10000;
    let nodes = 20000;
    let remaining = 2 * limit;
    function text(value, literal = false) {
        const clean = redactLinks(value.slice(0, remaining + limit).replaceAll('\0', ''));
        const part = (literal ? clean : clean.replace(/\s+/g, ' ')).slice(0, remaining);
        remaining -= part.length;
        return literal ? part : part.replace(/[\\`*_[\]<>]/g, '\\$&');
    }
    function destination(raw) {
        if (!raw || raw.length > 1800 || !URL.canParse(raw, document.baseURI)) return '';
        const url = new URL(raw, document.baseURI);
        if (!/^https?:$/.test(url.protocol) || privateLink(url) || url.href.length > 1800) return '';
        const href = url.href.replaceAll('(', '%28').replaceAll(')', '%29');
        if (href.length > remaining) return '';
        remaining -= href.length;
        return href;
    }
    function children(node, depth, literal) {
        const tag = node.localName;
        const row = dataRow(node);
        const list = tag === 'ul' || tag === 'ol';
        let number = tag === 'ol' ? node.start : 1;
        const parts = [];
        for (let child = node.firstChild; child && nodes > 0 && remaining > 0; child = child.nextSibling) {
            nodes--;
            if (tag === 'details' && !node.open && child.localName !== 'summary') continue;
            const part = render(child, depth + 1, literal);
            if (!literal && child.localName === 'br' && part && parts.at(-1) === '  \n') {
                parts[parts.length - 1] = '\n\n';
            } else if (literal || child.localName === 'br') {
                parts.push(part);
            } else if (child.nodeType === Node.TEXT_NODE && (list || tables.has(tag)) && !part.trim()) {
                continue; // HTML indentation between rows or list items.
            } else if (list && child.localName === 'li') {
                const marker = tag === 'ol' ? number++ + '. ' : '- ';
                const item = part.trim().replace(/\n(?=.)/g, '\n' + ' '.repeat(marker.length));
                if (item) parts.push(marker + item + '\n');
            } else if (row && (child.localName === 'th' || child.localName === 'td')) {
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
            // Read only the reference. Never request an image during capture.
            // Skip icons, tracking pixels, signed URLs and off-site hosts.
            const small = [node.naturalWidth, node.naturalHeight, node.getAttribute('width'), node.getAttribute('height')]
                .some(size => size > 0 && size < 48);
            if (!small && page.protocol === 'https:') {
                for (const raw of [node.currentSrc, node.getAttribute('data-src'), node.getAttribute('src')]) {
                    if (!raw || raw.length > 1800 || !URL.canParse(raw, document.baseURI)) continue;
                    const url = new URL(raw, document.baseURI);
                    if (url.origin !== page.origin || url.port || url.search || url.hash ||
                        !/\.(?:webp|png|jpe?g|gif|avif)$/i.test(url.pathname)) continue;
                    const src = destination(raw);
                    if (src) return '![' + alt + '](' + src + ')';
                }
            }
            return alt && alt !== document.title ? alt : '';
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
            const raw = node.getAttribute('href');
            if (raw?.startsWith('#') || (paper && node.closest('.authors'))) return body;
            const href = destination(raw);
            return href ? '[' + value + '](' + href + ')' : body;
        }
        if (Object.hasOwn(emphasis, tag)) {
            const mark = emphasis[tag];
            return (body.startsWith(' ') ? ' ' : '') + mark + value + mark + (body.endsWith(' ') ? ' ' : '');
        }
        if (tag === 'h1' && (paper || document.title === value || document.title.startsWith(value + ' | '))) return '';
        if (paper && node.matches('blockquote.abstract')) return '\n\n## Abstract\n\n' + value + '\n\n';
        if (/^h[1-6]$/.test(tag)) return '\n\n' + '#'.repeat(Number(tag[1])) + ' ' + value + '\n\n';
        if (tag === 'blockquote') return '\n\n> ' + value.replaceAll('\n', '\n> ') + '\n\n';
        if (dataRow(node)) {
            const divider = node.rowIndex === 0 ? '| --- '.repeat(node.cells.length) + '|\n' : '';
            return value + ' |\n' + divider;
        }
        if (tag === 'td' || tag === 'th' || tag === 'tr') return '\n\n' + value + '\n\n';
        if (blocks.has(tag)) return '\n\n' + value + '\n\n';
        return body;
    }

    function readable(root) {
        if (!root) return '';
        for (let parent = root.parentElement; parent; parent = parent.parentElement) {
            if (excluded(parent) || parent.matches('details:not([open])')) return '';
        }
        return render(root).trim();
    }
    function clip(result) {
        if (result.length <= limit) return result.toWellFormed();
        const chars = Array.from(result.slice(0, 2 * (limit + 1)));
        if (chars.length <= limit) return result.toWellFormed();
        // Prefer a complete paragraph to cutting through a link or sentence.
        const prefix = chars.slice(0, limit - 3).join('');
        const end = prefix.lastIndexOf('\n\n');
        if (end > prefix.length * 0.8) return prefix.slice(0, end).replace(/\n\n---$/, '').trimEnd().toWellFormed() + '\n\n…';
        return chars.slice(0, limit).join('').toWellFormed();
    }

    // Story and comment text are interleaved with signed action links on HN.
    if (discussion && document.querySelector('.fatitem, .comment-tree')) {
        const parts = [readable(document.querySelector('.fatitem .toptext'))];
        for (const row of document.querySelectorAll('.comment-tree .comtr')) {
            if (nodes-- <= 0 || remaining <= 0) break;
            const comment = readable(row.querySelector('.commtext'));
            if (!comment) continue;
            const author = readable(row.querySelector('.hnuser, .comhead a[href^="user?id="]'));
            parts.push(author ? '**' + author + '**  \n' + comment : comment);
        }
        return clip(parts.filter(Boolean).join('\n\n---\n\n'));
    }
    for (const root of new Set([article, main, document.body])) {
        const result = readable(root);
        if (result) return clip(result);
    }
    return '';
}
