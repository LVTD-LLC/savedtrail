const assert = require('node:assert/strict');
const { test } = require('node:test');
const { read, problem, csv, plain, filter } = require('../assets/youtube-playlist.js');

const id = letter => letter.repeat(11);
const watch = (letter, index, list = 'PL1') => `https://www.youtube.com/watch?v=${id(letter)}&list=${list}${index ? '&index=' + index : ''}&pp=iAQB`;
const video = (letter, index, title, length = '9:52', list) => [{ href: watch(letter, index, list), text: length }, { href: watch(letter, index, list), text: title }];
const channel = (name, handle = name) => ({ href: 'https://www.youtube.com/@' + handle, text: name });

test('reads a playlist page and leaves out everything around the list', () => {
    const rows = read([
        { href: 'https://www.youtube.com/', text: 'Home' }, channel('by Owner', 'owner'),
        { href: watch('a'), text: 'Play all the videos in this list' },
        ...video('a', 1, ' First\n video '), channel('One'),
        ...video('b', 2, 'Second video', '1:36:00'), channel('Two'),
        { href: `https://www.youtube.com/watch?v=${id('c')}`, text: 'A recommended video' }, channel('Other'),
        ...video('d', 1, 'From another list', '1:00', 'PL2'),
    ]);
    assert.deepEqual(rows, [
        { position: 1, title: 'First video', channel: 'One', length: '9:52', url: `https://www.youtube.com/watch?v=${id('a')}` },
        { position: 2, title: 'Second video', channel: 'Two', length: '1:36:00', url: `https://www.youtube.com/watch?v=${id('b')}` },
    ]);
});

test('keeps titles that look like a length or a position', () => {
    const rows = read([...video('a', 1, '4:33', '10:00'), channel('Cage'), ...video('b', 2, '2', '3:00'), channel('Y'),
        { href: watch('c', 3), text: 'LIVE' }, { href: watch('c', 3), text: 'Up' }]);
    assert.deepEqual(rows.map(row => [row.title, row.length, row.channel]), [['4:33', '10:00', 'Cage'], ['2', '3:00', 'Y'], ['Up', '', '']]);
});

test('keeps a video that is in the playlist twice, and does not borrow a channel', () => {
    const rows = read([...video('a', 1, 'Same'), ...video('a', 5, 'Same'), { href: `https://youtu.be/${id('z')}`, text: 'Elsewhere' }, channel('Other')]);
    assert.deepEqual(rows.map(row => [row.position, row.channel]), [[1, ''], [5, '']]);
});

test('numbers links that have no position', () => {
    const rows = read([{ href: `/watch?v=${id('a')}`, text: 'One' }, { href: `https://youtu.be/${id('b')}?t=3`, text: 'Two' },
        { href: `https://m.youtube.com/shorts/${id('c')}`, text: 'Three' }]);
    assert.deepEqual(rows.map(row => [row.position, row.title, row.url.slice(-11)]), [[1, 'One', id('a')], [2, 'Two', id('b')], [3, 'Three', id('c')]]);
});

test('ignores links that only look like YouTube videos', () => {
    assert.deepEqual(read([{ href: `https://youtube.com.evil.example/watch?v=${id('a')}`, text: 'x' }, { href: `javascript:alert("/watch?v=${id('a')}")`, text: 'x' },
        { href: 'https://www.youtube.com/watch?v=short', text: 'x' }, { href: 'https://[', text: 'x' }]), []);
});

test('says what went wrong with a paste', () => {
    assert.match(problem([], ' https://www.youtube.com/playlist?list=WL '), /only the address/);
    assert.match(problem([], 'First video\n9:52'), /No YouTube videos/);
    assert.match(problem([], ''), /No YouTube videos/);
    const beside = read([{ href: watch('a', 1), text: '1' }, { href: watch('a', 1), text: '9:52' }]);
    assert.equal(beside[0].title, '');
    assert.match(problem(beside, 'x'), /no titles/);
});

test('writes CSV that spreadsheets read as text, and a plain list', () => {
    const rows = read([...video('a', 1, '=SUM(1), "quoted"'), channel('@Handle', 'handle'), ...video('b', 2, 'No channel')]);
    assert.equal(csv(rows), '\ufeffPosition,Title,Channel,Length,URL\r\n' +
        `1,"'=SUM(1), ""quoted""",'@Handle,9:52,https://www.youtube.com/watch?v=${id('a')}\r\n` +
        `2,No channel,,9:52,https://www.youtube.com/watch?v=${id('b')}\r\n`);
    assert.equal(plain(rows), `1. =SUM(1), "quoted" (@Handle) https://www.youtube.com/watch?v=${id('a')}\n2. No channel https://www.youtube.com/watch?v=${id('b')}\n`);
});

test('filters by every word in the title or channel', () => {
    const rows = read([...video('a', 1, 'Starliner briefing'), channel('NASA'), ...video('b', 2, 'Starliner explained'), channel('Someone')]);
    const titles = query => filter(rows, query).map(row => row.title);
    assert.deepEqual(titles(' nasa STAR '), ['Starliner briefing']);
    assert.equal(titles('').length, 2);
    assert.deepEqual(titles('psyche'), []);
});
