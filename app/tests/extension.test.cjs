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
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/capture.js'), 'utf8'), scope);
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

test('toolbar action opens the bundled popup without creating a review tab', () => {
    const m = require('../../extension/manifest.json');
    assert.equal(m.action.default_popup, 'review.html');
    assert.ok(fs.existsSync(require.resolve('../../extension/' + m.action.default_popup)));
});

test('autosave serializes the initial capture and coalesces rapid edits after popup closes', async () => {
    let listener;
    const calls = [];
    const chrome = {runtime:{
        getURL:name => 'chrome-extension://test/' + name,
        onMessage:{addListener(fn) { listener = fn; }}
    }};
    const scope = vm.createContext({chrome, setTimeout, clearTimeout});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    scope.submit = async (fields) => { calls.push(fields); return fields; };
    const sender = {url:chrome.runtime.getURL('review.html')};
    const save = data => new Promise(resolve => listener(data, sender, resolve));
    const first = save({items:[{title:'Initial'}]});
    const early = save({items:[{edit_title:'In'}],editId:'a'});
    const last = save({items:[{edit_title:'Final'}],editId:'a'});
    assert.equal((await early).superseded,true);
    await Promise.all([first,last]);
    assert.deepEqual(calls,[{title:'Initial'},{edit_title:'Final'}]);
});

test('worker saves without a tab and does not follow sign-in redirects', async () => {
    const chrome = {runtime:{onMessage:{addListener(){}}}};
    const requests = [];
    const scope = vm.createContext({chrome, URLSearchParams, AbortSignal,
        fetch: async (url, opts) => {
            requests.push({url, opts});
            return requests.length === 1
                ? Response.json({title:'Mine',context:'Saved'})
                : {type:'opaqueredirect',ok:false};
        }});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    const item = await scope.submit({url:'https://example.org/',title:'A&B'});
    assert.equal(item.context, 'Saved');
    const {url,opts} = requests[0];
    assert.equal(url, 'https://savedtrail.com/library/capture');
    assert.equal(opts.credentials, 'include');
    assert.equal(opts.redirect, 'manual');
    assert.equal(opts.method, 'POST');
    assert.equal(opts.body.get('title'), 'A&B');
    await assert.rejects(scope.submit({title:'Test'}), /Sign in/);
});
