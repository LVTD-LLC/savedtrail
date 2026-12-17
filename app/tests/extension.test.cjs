const test = require('node:test');
const assert = require('node:assert/strict');
const {prepare, postLink} = require('../../extension/model.js');

test('only canonical X permalinks, not lookalikes or nested routes', () => {
    assert.equal(postLink('https://mobile.twitter.com/Anne/status/123/photo/1?x=y'), 'https://x.com/Anne/status/123');
    for (const url of [undefined, '', 'not a URL', 'https://x.com.example/a/status/1','https://x.com/i/bookmarks','https://x.com/a/status/1/likes','https://a@x.com/a/status/1','javascript:alert(0)']) {
        assert.equal(postLink(url), null);
    }
});
test('capture validates URLs and respects SavedTrail byte and character limits', () => {
    for (const url of ['file:///etc/passwd','https://u:p@example.org','https://example.org/'+'a'.repeat(1800)]) {
        assert.throws(() => prepare({url}));
    }
    const item = prepare({url:'https://example.org', title:'🌍'.repeat(126), context:'x'.repeat(4001)});
    assert.equal(item.url,'https://example.org/');
    assert.equal(Buffer.byteLength(item.title),500);
    assert.equal(item.context.length,4000);
});
test('no browsing history, persistent X access or cookies', () => {
    const m = require('../../extension/manifest.json');
    assert.deepEqual(m.permissions, ['activeTab','scripting']);
    assert.deepEqual(m.host_permissions, ['https://savedtrail.com/*']);
});

const vm = require('node:vm');
const fs = require('node:fs');
async function collect(url, posts, highlighted = '') {
    const chrome = {runtime:{onMessage:{addListener() {}}},
        action: {onClicked: {addListener() {}}},
        scripting: {executeScript: async () => [{result: {url, title:'Example', posts, highlighted}}]}
    };
    const scope = vm.createContext({chrome, URL, prepare, postLink, importScripts() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    return scope.capture({id:1});
}

test('capture only the matching permalink, never a reply', async () => {
    const post = {url:'https://x.com/ann/status/8',text:'Hi 🌍'};
    const reply = {url:'https://x.com/bob/status/9',text:'other'};
    const [item, extra] = await collect(post.url + '?s=20', [reply, post]);
    assert.equal(item.context, post.text);
    assert.equal(item.url, post.url);
    assert.equal(extra, undefined);
});
test('bookmarks require selection, deduplicate by ID and exclude offsite links', async () => {
    const page = 'https://x.com/i/bookmarks/1234';
    const post = {url:'https://x.com/a/status/9',text:'hi'};
    await assert.rejects(collect(page, []), /Highlight/);
    const items = await collect(page, [post, post, {url:'https://evil.example/b/status/9'}], 'hi');
    assert.equal(items.length, 1);
    assert.equal(items[0].url,post.url);
});
test('normal URLs preserve highlights and ignore post-like cards', async () => {
    const [item] = await collect('https://example.org/', [], 'my quote');
    assert.equal(item.context, 'my quote');
    assert.equal(item.title, 'Example');
});

test('review opens locally even when library is offline and draft is consumed only once', async () => {
    let handler, clicked, opened;
    const runtime = {
        getURL: name => 'chrome-extension://test/' + name,
        onMessage: {addListener(fn) { handler = fn; }}
    };
    const chrome = {
        runtime, action:{onClicked:{addListener(fn) { clicked = fn; }}},
        tabs:{create({url}) { opened = url; }},
        scripting:{executeScript: async () => [{result:{url:'https://example.org/', highlighted:'private', posts:[]}}]}
    };
    const scope = vm.createContext({chrome, URL, prepare, postLink, importScripts() {}, crypto:require('node:crypto'), setTimeout() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    await clicked({url:'https://example.org/', title:'secret', id:1});
    assert.match(opened, /^chrome-extension:\/\/test\/review\.html#[0-9a-f-]+$/);
    const id = opened.split('#')[1];
    let result;
    handler(id, {url:'https://example.org/'}, () => assert.fail());
    handler(id, {url:opened}, r => result = r);
    assert.equal(result.items[0].context, 'private');
    handler(id, {url:opened}, r => result = r);
    assert.equal(result, null);
});
