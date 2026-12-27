/* Bookmark file to CSV converter at /tools/bookmarks-html-to-csv.
   Everything happens in this page: the file is never sent, stored or logged. */
(function () {
    'use strict';

    var ENTITIES = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: ' ' };

    // Exporters escape only these. Chrome leaves "&" alone in addresses, so an
    // address such as ?a=1&copy=2 must stay as it is.
    function decode(text) {
        return text.replace(/&(?:#(\d{1,7})|#x([0-9a-f]{1,6})|([a-z]+));/gi, function (match, decimal, hex, name) {
            if (name) return Object.hasOwn(ENTITIES, name.toLowerCase()) ? ENTITIES[name.toLowerCase()] : match;
            var code = decimal ? parseInt(decimal, 10) : parseInt(hex, 16);
            return code > 0 && code <= 0x10ffff ? String.fromCodePoint(code) : match;
        });
    }

    function plain(html) {
        return decode(html.replace(/<[^>]*>/g, '')).replace(/\s+/g, ' ').trim();
    }

    function attributes(source) {
        var found = {}, pattern = /([^\s"'>\/=]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+)))?/g, match;
        while ((match = pattern.exec(source))) {
            var name = match[1].toLowerCase();
            // Icons are long and unused.
            if (name !== 'icon' && !(name in found)) found[name] = decode(match[2] ?? match[3] ?? match[4] ?? '');
        }
        return found;
    }

    // Browsers write seconds. Some other apps write milliseconds or microseconds.
    function date(value) {
        var number = Number(value);
        if (!(number > 0)) return null;
        var parsed = new Date(number > 1e14 ? number / 1000 : number > 1e11 ? number : number * 1000);
        return isNaN(parsed) ? null : parsed;
    }

    // Read the bookmark file format every browser exports: nested <DL> lists, with
    // the folder name in an <H3> before its list.
    function parse(html) {
        var rows = [], folders = [], pending = null, last = null;
        var pattern = /<!--[\s\S]*?-->|<(\/?)(dl|h3|a|dd)\b((?:"[^"]*"|'[^']*'|[^'">])*)>/gi, match;
        function textUntil(end) {
            end.lastIndex = pattern.lastIndex;
            var stop = end.exec(html);
            return html.slice(pattern.lastIndex, stop ? stop.index : html.length);
        }
        while ((match = pattern.exec(html))) {
            var tag = (match[2] || '').toLowerCase(), closing = match[1] === '/';
            if (tag === 'h3' && !closing) {
                pending = plain(textUntil(/<\/h3\s*>|<dl\b/gi));
                last = null;
            } else if (tag === 'dl') {
                if (closing) folders.pop();
                else folders.push(pending);
                pending = last = null;
            } else if (tag === 'a' && !closing) {
                var found = attributes(match[3]);
                if (!found.href) continue;
                last = {
                    title: plain(textUntil(/<\/a\s*>|<d[tl]\b/gi)),
                    url: found.href.trim(),
                    folder: folders.filter(Boolean).join(' > '),
                    added: date(found.add_date),
                    tags: (found.tags || '').split(',').map(function (tag) { return tag.trim(); }).filter(Boolean).join(', '),
                    notes: ''
                };
                rows.push(last);
            } else if (tag === 'dd' && !closing && last) {
                last.notes = plain(textUntil(/<(?:\/?d[tdl]|hr)\b/gi));
            }
        }
        var seen = new Map();
        rows.forEach(function (row) { seen.set(row.url, (seen.get(row.url) || 0) + 1); });
        rows.forEach(function (row) { row.repeated = seen.get(row.url) > 1; });
        return rows;
    }

    // Local time as 2024-03-05 14:22:01, which sorts as text and which spreadsheets read as a date.
    function timestamp(value) {
        if (!value) return '';
        function two(number) { return String(number).padStart(2, '0'); }
        return value.getFullYear() + '-' + two(value.getMonth() + 1) + '-' + two(value.getDate()) + ' ' +
            two(value.getHours()) + ':' + two(value.getMinutes()) + ':' + two(value.getSeconds());
    }

    function cell(value) {
        // A spreadsheet can run text that starts with these characters as a formula.
        if (/^[=+\-@\t\r]/.test(value)) value = "'" + value;
        return /[",\r\n]/.test(value) ? '"' + value.replace(/"/g, '""') + '"' : value;
    }

    function csv(rows) {
        var columns = [
            ['Title', function (row) { return row.title; }],
            ['URL', function (row) { return row.url; }],
            ['Folder', function (row) { return row.folder; }],
            ['Date added', function (row) { return timestamp(row.added); }]
        ];
        if (rows.some(function (row) { return row.tags; })) columns.push(['Tags', function (row) { return row.tags; }]);
        if (rows.some(function (row) { return row.notes; })) columns.push(['Notes', function (row) { return row.notes; }]);
        var lines = [columns.map(function (column) { return column[0]; }).join(',')];
        rows.forEach(function (row) {
            lines.push(columns.map(function (column) { return cell(column[1](row)); }).join(','));
        });
        // The byte order mark tells Excel that the file is UTF-8.
        return '\ufeff' + lines.join('\r\n') + '\r\n';
    }

    function filter(rows, query, repeatedOnly) {
        var words = query.toLowerCase().split(/\s+/).filter(Boolean);
        return rows.filter(function (row) {
            if (repeatedOnly && !row.repeated) return false;
            var text = [row.title, row.url, row.folder, row.tags, row.notes, timestamp(row.added)].join(' ').toLowerCase();
            return words.every(function (word) { return text.includes(word); });
        });
    }

    if (typeof module !== 'undefined') {
        module.exports = { parse: parse, csv: csv, filter: filter, timestamp: timestamp };
        return;
    }

    var root = document.querySelector('[data-bookmarks-csv]');
    if (!root) return;
    function part(name) { return root.querySelector('[data-' + name + ']'); }
    var input = part('file'), status = part('status'), results = part('results'), search = part('search');
    var repeated = part('repeated'), repeatedLabel = part('repeated-label'), download = part('download');
    var body = part('rows'), shown = part('shown');
    var SHOWN = 200, rows = [], matches = [], opened = 0;

    function count(number, word) { return number.toLocaleString('en') + ' ' + word + (number === 1 ? '' : 's'); }

    function render() {
        matches = filter(rows, search.value, repeated.checked);
        body.replaceChildren.apply(body, matches.slice(0, SHOWN).map(function (row) {
            var line = document.createElement('tr');
            var title = document.createElement('td'), name = document.createElement('span'), link;
            name.textContent = row.title || 'No title';
            // Only web addresses become links: a bookmarklet must never run here.
            if (/^https?:\/\//i.test(row.url)) {
                link = document.createElement('a');
                link.href = row.url;
                link.target = '_blank';
                link.rel = 'noopener noreferrer';
            } else {
                link = document.createElement('span');
            }
            link.textContent = row.url.length > 120 ? row.url.slice(0, 120) + '…' : row.url;
            title.append(name, link);
            line.append(title);
            [row.folder, timestamp(row.added).slice(0, 10)].forEach(function (text) {
                var column = document.createElement('td');
                column.textContent = text;
                line.append(column);
            });
            return line;
        }));
        shown.textContent = !matches.length ? 'Nothing matches. Try fewer words.' :
            matches.length > SHOWN ? 'Showing the first ' + SHOWN + ' of ' + count(matches.length, 'bookmark') + '. The CSV has all of them.' : '';
        download.textContent = 'Download CSV (' + count(matches.length, 'bookmark') + ')';
        download.disabled = !matches.length;
    }

    function fail(message) {
        rows = [];
        results.hidden = true;
        status.textContent = message;
    }

    async function open(file) {
        if (!file) return;
        var turn = ++opened, text;
        status.textContent = 'Reading ' + file.name + '…';
        try {
            text = await file.text();
        } catch (_) {
            if (turn === opened) fail('Your browser could not read this file. Export your bookmarks again and choose the new file.');
            return;
        }
        // A second file chosen meanwhile wins.
        if (turn !== opened) return;
        rows = parse(text);
        if (!rows.length) {
            fail('There are no bookmarks in ' + file.name + '. Choose the HTML file your browser made when you exported your bookmarks.');
            return;
        }
        var links = new Set(rows.filter(function (row) { return row.repeated; }).map(function (row) { return row.url; })).size;
        search.value = '';
        repeated.checked = false;
        repeatedLabel.hidden = !links;
        status.textContent = file.name + ' has ' + count(rows.length, 'bookmark') + '.' +
            (links ? ' ' + count(links, 'link') + (links === 1 ? ' is' : ' are') + ' saved more than once.' : '');
        results.hidden = false;
        render();
    }

    input.addEventListener('change', function () { open(input.files[0]); });
    // Let the same file be chosen again after it changed on disk.
    input.addEventListener('click', function () { input.value = ''; });
    search.addEventListener('input', render);
    repeated.addEventListener('change', render);
    download.addEventListener('click', function () {
        var address = URL.createObjectURL(new Blob([csv(matches)], { type: 'text/csv;charset=utf-8' }));
        var link = document.createElement('a');
        link.href = address;
        link.download = 'bookmarks.csv';
        link.click();
        setTimeout(function () { URL.revokeObjectURL(address); }, 10000);
    });
    ['dragover', 'dragleave', 'drop'].forEach(function (type) {
        root.addEventListener(type, function (event) {
            event.preventDefault();
            root.classList.toggle('is-over', type === 'dragover');
            if (type === 'drop') open(event.dataTransfer.files[0]);
        });
    });
    root.classList.add('is-ready');
})();
