const assert = require('node:assert/strict');
const { test } = require('node:test');
const { username, read, link, csv, markdown, filter } = require('../assets/github-stars.js');

const star = (name, repo = {}, starred_at = '2024-03-05T23:30:00Z') => ({
    starred_at,
    repo: { id: name, full_name: name, html_url: 'https://github.com/' + name, description: null, topics: [], language: null,
        stargazers_count: 0, pushed_at: '2026-11-30T01:02:03Z', archived: false, ...repo },
});

test('finds the username in what people paste', () => {
    for (const text of ['octocat', ' @octocat ', 'https://github.com/octocat', 'github.com/octocat?tab=stars',
        'https://www.github.com/octocat/', 'https://github.com/stars/octocat/lists/rust', 'https://github.com/orgs/octocat/repositories']) assert.equal(username(text), 'octocat');
    assert.equal(username('mona_corp'), 'mona_corp');
    for (const text of ['', ' ', '../user', 'a b', 'octo%2Fcat', 'https://example.com/octocat', 'é']) assert.equal(username(text), '');
});

test('reads stars and skips ones without a repository', () => {
    const rows = read([star('a/b', { description: ' two\n lines ', topics: ['x', 'y'], language: 'Rust', stargazers_count: 7, archived: true }), { starred_at: 'x', repo: null }, null]);
    assert.deepEqual(rows, [{ id: 'a/b', name: 'a/b', url: 'https://github.com/a/b', description: 'two lines', topics: 'x, y',
        language: 'Rust', stars: 7, pushed: '2026-11-30', archived: 'yes', starred: '2024-03-05' }]);
});

test('follows only addresses of the GitHub API', () => {
    const header = '<https://api.github.com/user/1/starred?page=2>; rel="next", <https://api.github.com/user/1/starred?page=9>; rel="last"';
    assert.equal(link(header, 'next'), 'https://api.github.com/user/1/starred?page=2');
    assert.equal(link(header, 'last'), 'https://api.github.com/user/1/starred?page=9');
    assert.equal(link('<https://evil.example/>; rel="next"', 'next'), '');
    assert.equal(link(null, 'next'), '');
});

test('writes CSV that spreadsheets read as text', () => {
    const file = csv(read([star('a/b', { description: '=1+1, "quoted"', topics: ['x', 'y'], stargazers_count: 0 })]));
    assert.equal(file, '\ufeffRepository,URL,Description,Topics,Language,Stars,Starred on,Last push,Archived\r\n' +
        'a/b,https://github.com/a/b,"\'=1+1, ""quoted""","x, y",,0,2024-03-05,2026-11-30,no\r\n');
});

test('writes a Markdown list without turning descriptions into markup', () => {
    assert.equal(markdown(read([star('a/b_c', { description: 'A <b>[x](y)</b> #tag %%x%% &lt;' }), star('d/e', {}, null)])),
        '- [a/b\\_c](https://github.com/a/b_c): A \\<b\\>\\[x\\](y)\\</b\\> \\#tag \\%\\%x\\%\\% \\&lt; (starred 2024-03-05)\n- [d/e](https://github.com/d/e)\n');
});

test('filters by every word in any field', () => {
    const rows = read([star('a/wal', { description: 'Postgres tool', language: 'Rust' }), star('a/web', { topics: ['postgres'] }, '2025-01-01T00:00:00Z')]);
    const names = query => filter(rows, query).map(row => row.name);
    assert.deepEqual(names(' POSTGRES  rust '), ['a/wal']);
    assert.deepEqual(names('2025-01'), ['a/web']);
    assert.deepEqual(names(''), ['a/wal', 'a/web']);
    assert.deepEqual(names('nothing'), []);
});
