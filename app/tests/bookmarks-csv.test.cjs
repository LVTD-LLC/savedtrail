const assert = require('node:assert/strict');
const { test } = require('node:test');
const { read, csv, filter, timestamp } = require('../assets/bookmarks-csv.js');

// Just enough of the DOM for read(): elements with parents, siblings and text.
function el(tag, attributes, ...children) {
    const node = {
        tagName: tag, nodeName: tag, parentElement: null,
        childNodes: children.map(child => typeof child === 'string' ? { nodeName: '#text', textContent: child } : child),
        getAttribute: name => attributes[name] ?? null,
        get textContent() { return this.childNodes.map(child => child.textContent).join(''); },
        get elements() { return this.childNodes.filter(child => child.tagName); },
        get lastElementChild() { return this.elements.at(-1) ?? null; },
        get previousElementSibling() { return sibling(this, -1); },
        get nextElementSibling() { return sibling(this, 1); },
        querySelectorAll() {
            return this.elements.flatMap(child => [
                ...(child.tagName === 'A' && child.getAttribute('href') !== null ? [child] : []), ...child.querySelectorAll(),
            ]);
        },
    };
    node.elements.forEach(child => { child.parentElement = node; });
    return node;
}
function sibling(node, step) {
    const all = node.parentElement?.elements ?? [];
    return all[all.indexOf(node) + step] ?? null;
}
const link = (href, title, attributes = {}) => el('DT', {}, el('A', { href, ...attributes }, title));
const folder = (name, ...items) => el('DT', {}, el('H3', {}, name), el('DL', {}, el('P', {}), ...items));

// The shape a browser gives Chrome's export. "Other bookmarks" are at the top level without a folder.
const page = () => read(el('BODY', {}, el('H1', {}, 'Bookmarks'), el('DL', {}, el('P', {}),
    folder('Bookmarks bar',
        link('https://example.com/a?x=1&copy=2', ' Tom & Jerry\n <b> "quoted", etc ', { add_date: '1709648521' }),
        folder('R&D', link('https://example.org/wal', 'Crème brûlée 雪', { add_date: '1709648521' }), folder('Empty')),
        link('javascript:alert("hi")', '=SUM(A1)', { add_date: '0' })),
    link('https://example.org/wal', '', { add_date: '1700000000' }))));

test('reads titles, addresses, nested folders and dates', () => {
    const rows = page();
    assert.deepEqual(rows.map(row => [row.title, row.url, row.folder]), [
        ['Tom & Jerry <b> "quoted", etc', 'https://example.com/a?x=1&copy=2', 'Bookmarks bar'],
        ['Crème brûlée 雪', 'https://example.org/wal', 'Bookmarks bar > R&D'],
        ['=SUM(A1)', 'javascript:alert("hi")', 'Bookmarks bar'],
        ['', 'https://example.org/wal', ''],
    ]);
    assert.equal(rows[0].added.toISOString(), '2024-03-05T14:22:01.000Z');
    assert.equal(rows[2].added, null, 'a missing date stays empty instead of becoming 1970');
    assert.deepEqual(rows.map(row => row.repeated), [false, true, false, true]);
});

test('reads tags, notes, folder notes and other date styles', () => {
    const rows = read(el('BODY', {}, el('DL', {},
        link('https://example.com/one', 'One', { add_date: '1709648521', tags: 'rust,web dev' }),
        el('DD', {}, 'A note, see ', el('A', { href: 'https://example.com/inside-note' }, 'this')),
        el('DT', {}, el('H3', {}, 'Old')),
        el('DD', {}, 'About the folder', el('DL', {}, link('https://example.com/two', 'Two', { time_added: '1709648521000' }))))));
    assert.deepEqual(rows.map(row => [row.url, row.folder, row.tags, row.notes]), [
        ['https://example.com/one', '', 'rust, web dev', 'A note, see this'],
        ['https://example.com/two', 'Old', '', ''],
    ]);
    assert.equal(rows[1].added.getTime(), rows[0].added.getTime());
    assert.match(csv(rows), /^\ufeffTitle,URL,Folder,Date added,Tags,Notes\r\n/);
});

test('writes a CSV that spreadsheets read as text', () => {
    const lines = csv(page()).split('\r\n');
    assert.equal(lines[0], '\ufeffTitle,URL,Folder,Date added');
    assert.ok(lines[1].startsWith('"Tom & Jerry <b> ""quoted"", etc",https://example.com/a?x=1&copy=2,Bookmarks bar,2024-03-05 '));
    assert.equal(lines[3], '\'=SUM(A1),"javascript:alert(""hi"")",Bookmarks bar,');
    assert.equal(lines.length, 6);
});

test('filters by every word across title, address, folder and date', () => {
    const rows = page();
    assert.equal(filter(rows, 'r&d crème', false).length, 1);
    assert.equal(filter(rows, timestamp(rows[0].added).slice(0, 7), false).length, 2);
    assert.equal(filter(rows, 'WAL', true).length, 2);
    assert.equal(filter(rows, '', false).length, 4);
    assert.equal(filter(rows, 'nothing-like-this', false).length, 0);
});

test('a file without links gives no rows', () => {
    assert.deepEqual(read(el('BODY', {}, 'hello', el('A', { name: 'top' }, 'x'))), []);
});
