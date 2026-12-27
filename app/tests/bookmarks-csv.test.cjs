const assert = require('node:assert/strict');
const { test } = require('node:test');
const { parse, csv, filter, timestamp } = require('../assets/bookmarks-csv.js');

// Written the way Chrome's bookmark_html_writer.cc does it: only quotes are escaped
// in addresses, and "Other bookmarks" are at the top level without a folder.
const chrome = [
    '<!DOCTYPE NETSCAPE-Bookmark-file-1>',
    '<!-- This is an automatically generated file.',
    '     It will be read and overwritten.',
    '     DO NOT EDIT! -->',
    '<META HTTP-EQUIV="Content-Type" CONTENT="text/html; charset=UTF-8">',
    '<TITLE>Bookmarks</TITLE>',
    '<H1>Bookmarks</H1>',
    '<DL><p>',
    '    <DT><H3 ADD_DATE="1700000000" LAST_MODIFIED="1709648521" PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3>',
    '    <DL><p>',
    '        <DT><A HREF="https://example.com/a?x=1&copy=2" ADD_DATE="1709648521" ICON="data:image/png;base64,iVBORw0KGgo=">Tom &amp; Jerry &lt;b&gt; &quot;quoted&quot;, etc</A>',
    '        <DT><H3 ADD_DATE="1700000000" LAST_MODIFIED="0">R&amp;D</H3>',
    '        <DL><p>',
    '            <DT><A HREF="https://example.org/wal" ADD_DATE="1709648521">Crème brûlée 雪</A>',
    '            <DT><H3 ADD_DATE="1700000000" LAST_MODIFIED="0">Empty</H3>',
    '            <DL><p>',
    '            </DL><p>',
    '        </DL><p>',
    '        <DT><A HREF="javascript:alert(&quot;hi&quot;)" ADD_DATE="0">=SUM(A1)</A>',
    '    </DL><p>',
    '    <DT><A HREF="https://example.org/wal" ADD_DATE="1700000000"></A>',
    '</DL><p>',
].join('\r\n');

test('reads titles, addresses, nested folders and dates from a Chrome file', () => {
    const rows = parse(chrome);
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

test('reads Firefox tags, separators and escaped addresses, and notes from other apps', () => {
    const rows = parse(`<H1>Bookmarks Menu</H1>
<DL><p>
    <DT><A HREF="https://example.com/?a=1&amp;b=2" ADD_DATE="1709648521" SHORTCUTURL="k" TAGS="rust,web dev">One</A>
    <DD>A note &amp; more
    <HR>    <DT><H3 UNFILED_BOOKMARKS_FOLDER="true">Other Bookmarks</H3>
    <DL><p>
        <DT><A HREF='https://example.com/two' ADD_DATE="1709648521000">Two</A>
    </DL><p>
</DL>`);
    assert.deepEqual(rows.map(row => [row.url, row.folder, row.tags, row.notes]), [
        ['https://example.com/?a=1&b=2', '', 'rust, web dev', 'A note & more'],
        ['https://example.com/two', 'Other Bookmarks', '', ''],
    ]);
    assert.equal(rows[1].added.getTime(), rows[0].added.getTime(), 'milliseconds are accepted');
    assert.match(csv(rows), /^\ufeffTitle,URL,Folder,Date added,Tags,Notes\r\n/);
});

test('writes a CSV that spreadsheets read as text', () => {
    const lines = csv(parse(chrome)).split('\r\n');
    assert.equal(lines[0], '\ufeffTitle,URL,Folder,Date added');
    assert.equal(lines[1].startsWith('"Tom & Jerry <b> ""quoted"", etc",https://example.com/a?x=1&copy=2,Bookmarks bar,2024-03-05 '), true);
    assert.equal(lines[3], '\'=SUM(A1),"javascript:alert(""hi"")",Bookmarks bar,');
    assert.equal(lines.length, 6);
});

test('filters by every word across title, address, folder and date', () => {
    const rows = parse(chrome);
    assert.equal(filter(rows, 'r&d crème', false).length, 1);
    assert.equal(filter(rows, timestamp(rows[0].added).slice(0, 7), false).length, 2);
    assert.equal(filter(rows, 'WAL', true).length, 2);
    assert.equal(filter(rows, '', false).length, 4);
    assert.equal(filter(rows, 'nothing-like-this', false).length, 0);
});

test('files without bookmarks give no rows', () => {
    for (const text of ['', 'hello', '{"roots":{}}', '<a name="top">x</a>', '<DL><p></DL></DL></DL>']) assert.deepEqual(parse(text), []);
});
