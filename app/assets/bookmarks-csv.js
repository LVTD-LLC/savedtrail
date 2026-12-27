/* Bookmark file to CSV converter at /tools/bookmarks-html-to-csv.
   Everything happens in this page: the file is never sent, stored or logged. */
(function () {
    'use strict';

    function clean(text) {
        return (text || '').replace(/\s+/g, ' ').trim();
    }

    // Browsers write seconds. Some other apps write milliseconds or microseconds.
    function date(value) {
        var number = Number(value);
        if (!(number > 0)) return null;
        var parsed = new Date(number > 1e14 ? number / 1000 : number > 1e11 ? number : number * 1000);
        return isNaN(parsed) ? null : parsed;
    }

    // The nearest list or note around an element.
    function container(element) {
        var parent = element.parentElement;
        while (parent && parent.tagName !== 'DL' && parent.tagName !== 'DD') parent = parent.parentElement;
        return parent;
    }

    // A folder is an <H3> followed by its <DL>. Older files put a note, which
    // then holds the list, between the two.
    function heading(list) {
        var before = list.previousElementSibling;
        while (before && before.tagName === 'P') before = before.previousElementSibling;
        if (!before && list.parentElement && list.parentElement.tagName === 'DD') {
            before = list.parentElement.previousElementSibling;
            if (before && before.tagName === 'DT') before = before.lastElementChild;
        }
        return before && before.tagName === 'H3' ? clean(before.textContent) : '';
    }

    function note(link) {
        var item = link.parentElement, next = item && item.tagName === 'DT' ? item.nextElementSibling : null;
        if (!next || next.tagName !== 'DD') return '';
        return clean(Array.from(next.childNodes).filter(function (node) { return node.nodeName !== 'DL'; })
            .map(function (node) { return node.textContent; }).join(''));
    }

    // Read the format browsers export: nested <DL> lists of <A> links. Takes the
    // parsed document, so any file the browser can read as HTML works.
    function read(page) {
        var paths = new Map(), rows = [];
        function path(list) {
            if (!list) return '';
            if (!paths.has(list)) {
                var outer = path(container(list)), name = list.tagName === 'DL' ? heading(list) : '';
                paths.set(list, outer && name ? outer + ' > ' + name : outer || name);
            }
            return paths.get(list);
        }
        page.querySelectorAll('a[href]').forEach(function (link) {
            var around = container(link), url = link.getAttribute('href').trim();
            // Links written inside a note are part of the note.
            if (!url || (around && around.tagName === 'DD')) return;
            rows.push({
                title: clean(link.textContent),
                url: url,
                folder: path(around),
                added: date(link.getAttribute('add_date') || link.getAttribute('time_added')),
                tags: (link.getAttribute('tags') || '').split(',').map(clean).filter(Boolean).join(', '),
                notes: note(link)
            });
        });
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
        module.exports = { read: read, csv: csv, filter: filter, timestamp: timestamp };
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
            var title = document.createElement('td'), address = document.createElement('span'), name;
            // Only web addresses become links: a bookmarklet must never run here.
            if (/^https?:\/\//i.test(row.url)) {
                name = document.createElement('a');
                name.href = row.url;
                name.target = '_blank';
                name.rel = 'noopener noreferrer';
            } else {
                name = document.createElement('span');
            }
            name.textContent = row.title || 'No title';
            address.textContent = row.url.length > 120 ? row.url.slice(0, 120) + '…' : row.url;
            title.append(name, address);
            line.append(title);
            [row.folder, timestamp(row.added).slice(0, 10)].forEach(function (text) {
                var column = document.createElement('td');
                column.textContent = text;
                line.append(column);
            });
            return line;
        }));
        shown.textContent = !matches.length ? 'Nothing matches. Try fewer words.' :
            matches.length > SHOWN ? 'Showing the first ' + SHOWN + ' of ' + count(matches.length, 'bookmark') + '. The CSV has all of them.' :
            'Showing ' + count(matches.length, 'bookmark') + '.';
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
        var turn = ++opened, found;
        status.textContent = 'Reading ' + file.name + '…';
        try {
            // A parsed page is inert: its scripts do not run and its images do not load.
            found = read(new DOMParser().parseFromString(await file.text(), 'text/html'));
        } catch (_) {
            if (turn === opened) fail('Your browser could not read this file. Export your bookmarks again and choose the new file.');
            return;
        }
        // A second file chosen meanwhile wins.
        if (turn !== opened) return;
        rows = found;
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
