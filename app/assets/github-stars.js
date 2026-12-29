/* GitHub stars export at /tools/github-stars-export.
   The browser asks GitHub's public API directly: the username and the list
   never reach our server, analytics or error reports. */
(function () {
    'use strict';
    var API = 'https://api.github.com/';

    // Accepts octocat, @octocat, and the profile or stars address of octocat.
    function username(text) {
        var name = text.trim().replace(/^(https?:\/\/)?(www\.)?github\.com\//i, '').replace(/^(stars|orgs)\//i, '')
            .replace(/^@/, '').replace(/[/?#].*$/, '');
        return /^[a-z0-9][a-z0-9_-]{0,99}$/i.test(name) ? name : '';
    }

    function clean(text) {
        return String(text || '').replace(/\s+/g, ' ').trim();
    }

    // One page of the API's answer. A repository can be missing from a star.
    function read(stars) {
        return stars.filter(function (star) { return star && star.repo && star.repo.full_name; }).map(function (star) {
            var repo = star.repo;
            return {
                id: repo.id,
                name: repo.full_name,
                url: repo.html_url,
                description: clean(repo.description),
                topics: (repo.topics || []).join(', '),
                language: repo.language || '',
                stars: repo.stargazers_count,
                pushed: (repo.pushed_at || '').slice(0, 10),
                archived: repo.archived ? 'yes' : 'no',
                // GitHub's dates are UTC. Keeping them makes every download agree.
                starred: (star.starred_at || '').slice(0, 10)
            };
        });
    }

    function link(header, name) {
        var match = (header || '').match(new RegExp('<([^>]+)>; rel="' + name + '"'));
        return match && match[1].startsWith(API) ? match[1] : '';
    }

    function cell(value) {
        value = String(value === undefined || value === null ? '' : value);
        // A spreadsheet can run text that starts with these characters as a formula.
        if (/^[=+\-@\t\r]/.test(value)) value = "'" + value;
        return /[",;\r\n]/.test(value) ? '"' + value.replace(/"/g, '""') + '"' : value;
    }

    var COLUMNS = [
        ['Repository', 'name'], ['URL', 'url'], ['Description', 'description'], ['Topics', 'topics'],
        ['Language', 'language'], ['Stars', 'stars'], ['Starred on', 'starred'], ['Last push', 'pushed'], ['Archived', 'archived']
    ];

    function csv(rows) {
        var lines = [COLUMNS.map(function (column) { return column[0]; }).join(',')];
        rows.forEach(function (row) {
            lines.push(COLUMNS.map(function (column) { return cell(row[column[1]]); }).join(','));
        });
        // The byte order mark tells Excel that the file is UTF-8.
        return '\ufeff' + lines.join('\r\n') + '\r\n';
    }

    // Some note apps also read #tags, %%comments%% and ==highlights==.
    function markdown(rows) {
        return rows.map(function (row) {
            var text = row.description.replace(/[\\`*_[\]<>#|~$&%=]/g, '\\$&');
            return '- [' + row.name.replace(/_/g, '\\_') + '](' + row.url + ')' + (text ? ': ' + text : '') +
                (row.starred ? ' (starred ' + row.starred + ')' : '') + '\n';
        }).join('');
    }

    function filter(rows, query) {
        var words = query.toLowerCase().split(/\s+/).filter(Boolean);
        return rows.filter(function (row) {
            var text = [row.name, row.description, row.topics, row.language, row.starred].join(' ').toLowerCase();
            return words.every(function (word) { return text.includes(word); });
        });
    }

    if (typeof module !== 'undefined') {
        module.exports = { username: username, read: read, link: link, csv: csv, markdown: markdown, filter: filter };
        return;
    }

    var root = document.querySelector('[data-github-stars]');
    if (!root) return;
    function part(name) { return root.querySelector('[data-' + name + ']'); }
    var form = part('form'), input = part('user'), status = part('status'), more = part('more');
    var results = part('results'), search = part('search'), body = part('rows'), shown = part('shown');
    var buttons = root.querySelectorAll('[data-download]');
    var SHOWN = 200, user = '', rows = [], known = new Set(), matches = [], next = '', turn = 0;

    function count(number, one, many) { return number.toLocaleString('en') + ' ' + (number === 1 ? one : many); }

    function render() {
        matches = filter(rows, search.value);
        body.replaceChildren.apply(body, matches.slice(0, SHOWN).map(function (row) {
            var line = document.createElement('tr'), first = document.createElement('td');
            var name = document.createElement('a'), text = document.createElement('span');
            name.href = row.url;
            name.target = '_blank';
            name.rel = 'noopener noreferrer';
            name.textContent = row.name;
            text.textContent = row.description.length > 200 ? row.description.slice(0, 200) + '…' : row.description;
            first.append(name, text);
            line.append(first);
            [row.language, row.starred].forEach(function (value) {
                var column = document.createElement('td');
                column.textContent = value;
                line.append(column);
            });
            return line;
        }));
        shown.textContent = !matches.length ? 'Nothing matches. Try fewer words.' :
            matches.length > SHOWN ? 'Showing the first ' + SHOWN + ' of ' + count(matches.length, 'repository', 'repositories') + '. The file has all of them.' :
            'Showing ' + count(matches.length, 'repository', 'repositories') + '.';
        buttons.forEach(function (button) { button.disabled = !matches.length; });
    }

    function wait(milliseconds) {
        return new Promise(function (resolve) { setTimeout(resolve, milliseconds); });
    }

    // GitHub sometimes fails on a large page and answers the second time.
    async function ask(url) {
        for (var attempt = 0; ; attempt++) {
            var answer = await fetch(url, { headers: { Accept: 'application/vnd.github.star+json' }, credentials: 'omit' });
            if (answer.status < 500 || attempt === 2) return answer;
            await wait(1000 * (attempt + 1));
        }
    }

    function problem(answer) {
        if (answer.status === 404) return 'GitHub has no user called ' + user + '. Check the spelling.';
        if (answer.status === 403 || answer.status === 429) {
            var reset = answer.headers.get('x-ratelimit-remaining') === '0' && Number(answer.headers.get('x-ratelimit-reset'));
            return 'GitHub’s limit for your internet connection is used up. Try again ' + (reset ?
                'after ' + new Date(reset * 1000 + 60000).toLocaleTimeString([], { hour: 'numeric', minute: '2-digit' }) : 'in a few minutes') + '.';
        }
        return 'GitHub did not answer as expected (error ' + answer.status + '). Try again in a minute.';
    }

    // Loads from `next` until the last page. What is already loaded stays usable
    // when GitHub stops answering, and the button continues from there.
    async function load() {
        var mine = ++turn, about = '', trouble = '';
        // Hiding a focused button would send keyboard users back to the top.
        if (document.activeElement === more) status.focus();
        more.hidden = true;
        while (next) {
            status.textContent = rows.length ? 'Loaded ' + rows.length.toLocaleString('en') + about + ' stars…' : 'Asking GitHub…';
            var answer, stars;
            try {
                answer = await ask(next);
                stars = answer.ok ? read(await answer.json()) : [];
            } catch (_) {
                answer = null;
            }
            // A newer request wins.
            if (mine !== turn) return;
            if (!answer) { trouble = 'Your browser could not get the list from GitHub. Check your connection and try again.'; break; }
            if (!answer.ok) { trouble = problem(answer); break; }
            // Starring something meanwhile moves the pages, which repeats a repository.
            stars.forEach(function (row) {
                if (!known.has(row.id)) { known.add(row.id); rows.push(row); }
            });
            var last = link(answer.headers.get('link'), 'last');
            if (last) about = ' of about ' + (Number(new URL(last).searchParams.get('page')) * 100).toLocaleString('en');
            next = link(answer.headers.get('link'), 'next');
        }
        results.hidden = !rows.length;
        more.hidden = !(trouble && rows.length);
        if (rows.length) render();
        status.textContent = trouble ? (rows.length ? 'Loaded ' + count(rows.length, 'star', 'stars') + ' so far. ' : '') + trouble :
            rows.length ? 'Loaded ' + count(rows.length, 'public star', 'public stars') + ' of ' + user + '.' :
            'GitHub shows no public stars for ' + user + '. If the profile is private, GitHub hides them.';
    }

    form.addEventListener('submit', function (event) {
        event.preventDefault();
        var name = username(input.value);
        if (!name) {
            status.textContent = 'Type a GitHub username, such as octocat.';
            input.focus();
            return;
        }
        // The same name again continues an unfinished list instead of dropping it.
        if (name.toLowerCase() === user.toLowerCase() && next && rows.length) { load(); return; }
        user = name;
        rows = [];
        known = new Set();
        search.value = '';
        results.hidden = true;
        next = API + 'users/' + user + '/starred?sort=created&direction=desc&per_page=100';
        load();
    });
    more.addEventListener('click', load);
    search.addEventListener('input', render);
    buttons.forEach(function (button) {
        button.addEventListener('click', function () {
            var asMarkdown = button.dataset.download === 'md';
            var file = new Blob([asMarkdown ? markdown(matches) : csv(matches)], { type: (asMarkdown ? 'text/markdown' : 'text/csv') + ';charset=utf-8' });
            var address = URL.createObjectURL(file), anchor = document.createElement('a');
            anchor.href = address;
            anchor.download = 'github-stars-' + user + (asMarkdown ? '.md' : '.csv');
            anchor.click();
            setTimeout(function () { URL.revokeObjectURL(address); }, 10000);
        });
    });
    root.classList.add('is-ready');
})();
