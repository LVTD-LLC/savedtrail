/* YouTube playlist export at /tools/youtube-playlist-export.
   Reads the list the visitor copied from YouTube and pasted here. Nothing is
   fetched, and the list never reaches our server, analytics or error reports. */
(function () {
    'use strict';
    var LENGTH = /^\d+(:\d\d){1,2}$/;

    function clean(text) {
        return String(text || '').replace(/\s+/g, ' ').trim();
    }

    function address(href) {
        try { return new URL(href, 'https://www.youtube.com/'); } catch (_) { return null; }
    }

    function onYouTube(url) {
        return /^https?:$/.test(url.protocol) && /^((www|m|music)\.)?youtube\.com$/.test(url.hostname);
    }

    function videoId(url) {
        var id = '';
        if (onYouTube(url)) id = url.pathname === '/watch' ? url.searchParams.get('v') : (url.pathname.match(/^\/(?:shorts|live)\/([^/]+)/) || [])[1];
        else if (url.hostname === 'youtu.be') id = url.pathname.slice(1);
        return /^[\w-]{11}$/.test(id || '') ? id : '';
    }

    // Links in page order, as { href, text }. A playlist page links each video twice
    // (its length, then its title), followed by the channel. The page also has a
    // "Play all" link without a position, and recommendations from outside the list.
    function read(links) {
        var found = links.map(function (link) {
            var url = address(link.href), id = url && videoId(url);
            return {
                id: id, text: clean(link.text), list: id && url.searchParams.get('list') || '',
                position: id && Number(url.searchParams.get('index')) || 0,
                channel: !!url && !id && onYouTube(url) && /^\/(@|channel\/|c\/|user\/)/.test(url.pathname)
            };
        });
        var sizes = {}, main = '';
        found.forEach(function (link) {
            if (link.list && link.position) sizes[link.list] = (sizes[link.list] || 0) + 1;
        });
        Object.keys(sizes).forEach(function (list) { if (!main || sizes[list] > sizes[main]) main = list; });

        var rows = [], known = new Map(), current = null;
        found.forEach(function (link) {
            if (link.channel) {
                if (current && current.title && !current.channel) current.channel = link.text;
                return;
            }
            if (!link.id) return;
            if (main && !(link.list === main && link.position)) { current = null; return; }
            // A playlist can hold the same video twice, at two positions.
            var key = link.id + ' ' + link.position;
            current = known.get(key);
            if (!current) {
                current = { position: link.position, title: '', channel: '', length: '', url: 'https://www.youtube.com/watch?v=' + link.id };
                known.set(key, current);
                rows.push(current);
            }
            // The title comes after the length, and can itself be a time or a number.
            if (!link.text) return;
            if (!current.length && LENGTH.test(link.text)) current.length = link.text;
            // Beside a playing video, the links hold only this number and the length.
            else if (current.length || link.text !== String(link.position)) current.title = link.text;
        });
        rows.forEach(function (row, index) { if (!row.position) row.position = index + 1; });
        return rows;
    }

    // What to say when a paste has no usable list.
    function problem(rows, text) {
        if (rows.length) return 'This copy has video links but no titles. Copy the playlist’s own page, not the list beside a playing video.';
        var url = /^\S+$/.test(text.trim()) && address(text.trim());
        if (url && (onYouTube(url) || url.hostname === 'youtu.be')) {
            return 'That is only the address, and this page cannot open it for you. Open the playlist on YouTube, select everything, copy it and paste it here.';
        }
        return 'No YouTube videos found. Copy the playlist’s page on YouTube itself. A plain-text copy has no links to read.';
    }

    function cell(value) {
        value = String(value);
        // A spreadsheet can run text that starts with these characters as a formula.
        if (/^[=+\-@\t\r]/.test(value)) value = "'" + value;
        return /[",;\r\n]/.test(value) ? '"' + value.replace(/"/g, '""') + '"' : value;
    }

    var COLUMNS = [['Position', 'position'], ['Title', 'title'], ['Channel', 'channel'], ['Length', 'length'], ['URL', 'url']];

    function csv(rows) {
        var lines = [COLUMNS.map(function (column) { return column[0]; }).join(',')];
        rows.forEach(function (row) {
            lines.push(COLUMNS.map(function (column) { return cell(row[column[1]]); }).join(','));
        });
        // The byte order mark tells Excel that the file is UTF-8.
        return '\ufeff' + lines.join('\r\n') + '\r\n';
    }

    function plain(rows) {
        return rows.map(function (row) {
            return row.position + '. ' + row.title + (row.channel ? ' (' + row.channel + ')' : '') + ' ' + row.url + '\n';
        }).join('');
    }

    function filter(rows, query) {
        var words = query.toLowerCase().split(/\s+/).filter(Boolean);
        return rows.filter(function (row) {
            var text = (row.title + ' ' + row.channel).toLowerCase();
            return words.every(function (word) { return text.includes(word); });
        });
    }

    if (typeof module !== 'undefined') {
        module.exports = { read: read, problem: problem, csv: csv, plain: plain, filter: filter };
        return;
    }

    var root = document.querySelector('[data-youtube-playlist]');
    if (!root) return;
    function part(name) { return root.querySelector('[data-' + name + ']'); }
    var paste = part('paste'), status = part('status'), results = part('results');
    var search = part('search'), body = part('rows'), shown = part('shown');
    var buttons = root.querySelectorAll('[data-download]');
    var SHOWN = 200, rows = [], matches = [];

    function count(number) { return number.toLocaleString('en') + (number === 1 ? ' video' : ' videos'); }

    function render() {
        matches = filter(rows, search.value);
        body.replaceChildren.apply(body, matches.slice(0, SHOWN).map(function (row) {
            var line = document.createElement('tr'), first = document.createElement('td');
            var name = document.createElement('a'), channel = document.createElement('span');
            name.href = row.url;
            name.target = '_blank';
            name.rel = 'noopener noreferrer';
            name.textContent = row.title;
            channel.textContent = row.channel;
            first.append(name, channel);
            line.append(first);
            [row.length, row.position].forEach(function (value) {
                var column = document.createElement('td');
                column.textContent = value;
                line.append(column);
            });
            return line;
        }));
        shown.textContent = !matches.length ? 'Nothing matches. Try fewer words.' :
            matches.length > SHOWN ? 'Showing the first ' + SHOWN + ' of ' + count(matches.length) + '. The file has all of them.' :
            'Showing ' + count(matches.length) + '.';
        buttons.forEach(function (button) { button.disabled = !matches.length; });
    }

    paste.addEventListener('paste', function (event) {
        event.preventDefault();
        var html = event.clipboardData.getData('text/html'), text = event.clipboardData.getData('text/plain');
        // A parsed document that is never shown loads no images and runs no scripts.
        var links = Array.from(new DOMParser().parseFromString(html, 'text/html').querySelectorAll('a[href]'), function (link) {
            return { href: link.getAttribute('href'), text: link.textContent };
        });
        var all = read(links);
        if (!all.some(function (row) { return row.title; })) {
            // An earlier list stays usable after a paste that did not work.
            status.textContent = problem(all, text) + (rows.length ? ' The list from before is still below.' : '');
            return;
        }
        all.forEach(function (row) { row.title = row.title || row.url; });
        rows = all;
        search.value = '';
        results.hidden = false;
        render();
        status.textContent = 'Found ' + count(rows.length) + '. If YouTube shows a higher number, scroll to the end of the playlist and copy again. Hidden videos are not in the copy.';
    });
    // The box only takes a paste. Typed text would look like it did something.
    paste.addEventListener('input', function () {
        paste.value = '';
        status.textContent = 'This box only takes a copied YouTube page. Copy the playlist’s page, then paste it here.';
    });
    search.addEventListener('input', render);
    buttons.forEach(function (button) {
        button.addEventListener('click', function () {
            var asText = button.dataset.download === 'txt';
            var file = new Blob([asText ? plain(matches) : csv(matches)], { type: (asText ? 'text/plain' : 'text/csv') + ';charset=utf-8' });
            var link = document.createElement('a'), location = URL.createObjectURL(file);
            link.href = location;
            link.download = 'youtube-playlist' + (asText ? '.txt' : '.csv');
            link.click();
            setTimeout(function () { URL.revokeObjectURL(location); }, 10000);
        });
    });
    root.classList.add('is-ready');
})();
