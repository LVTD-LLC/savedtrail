const test = require('node:test');
const assert = require('node:assert/strict');
const {prepare, preparePost, postLink} = require('../../extension/model.js');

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
test('X access is optional and no browsing history or cookie permissions are required', () => {
    const m = require('../../extension/manifest.json');
    assert.deepEqual(m.permissions, ['activeTab','scripting','storage']);
    assert.deepEqual(m.optional_host_permissions, ['https://x.com/*']);
    assert.deepEqual(m.host_permissions, ['https://savedtrail.com/*']);
});

const vm = require('node:vm');
const fs = require('node:fs');
async function collect(url, posts, highlighted = '', historyTab = null) {
    const chrome = {runtime:{onMessage:{addListener() {}}},
        action: {onClicked: {addListener() {}}},
        scripting: {executeScript: async () => [{result: {url, title:'Example', posts, highlighted, historyTab}}]}
    };
    const scope = vm.createContext({chrome, URL, prepare, preparePost, postLink, importScripts() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/capture.js'), 'utf8'), scope);
    return scope.capture({id:1});
}

test('capture only the matching permalink, never a reply', async () => {
    const post = {url:'https://x.com/ann/status/8',text:'Hi 🌍'};
    const reply = {url:'https://x.com/bob/status/9',text:'other'};
    const [item, extra] = await collect(post.url + '?s=20', [reply, post]);
    assert.equal(item.content, post.text);
    assert.equal(item.context, '');
    assert.equal(item.url, post.url);
    assert.equal(extra, undefined);
});
test('bookmarks offer history mode without a selection, deduplicate by ID and exclude offsite links', async () => {
    const page = 'https://x.com/i/bookmarks/1234';
    const post = {url:'https://x.com/a/status/9',text:'hi'};
    assert.equal((await collect(page, [])).length, 0);
    const items = await collect(page, [post, post, {url:'https://evil.example/b/status/9'}], 'hi');
    assert.equal(items.length, 1);
    assert.equal(items[0].url,post.url);
    assert.equal(items[0].content,post.text);
    assert.equal(items[0].context,'');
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
    const scope = vm.createContext({chrome, importScripts() {}, setTimeout, clearTimeout});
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
    const scope = vm.createContext({chrome, importScripts() {}, URLSearchParams, AbortSignal,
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

test('X history can only create bookmarks from a top-level X bookmarks page, without returning private notes', async () => {
    let listener;
    const calls = [];
    const chrome = {runtime:{
        getURL:name => 'chrome-extension://test/' + name,
        onMessage:{addListener(fn) { listener = fn; }}
    }};
    const scope = vm.createContext({chrome, URL, setTimeout, clearTimeout, postLink, preparePost, prepare, async addBookmarkDates() {}, importScripts() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    scope.submit = async fields => { calls.push(fields); return {title:'private', context:'private'}; };
    const sender = {url:'https://x.com/i/bookmarks/1234',frameId:0,tab:{id:5}};
    const post = {url:'https://x.com/ann/status/123?utm=test', text:'original tweet', edit_context:'overwrite', saved_at:'2020-01-01T00:00:00Z'};
    for (const other of [{...sender,frameId:1},{...sender,url:'https://x.com/home'},
        {...sender,url:'https://x.com.evil.example/i/bookmarks'}]) {
        assert.notEqual(listener({history:[post]}, other, assert.fail),true);
    }
    assert.notEqual(listener({history:[{url:'https://example.org'}]},sender,assert.fail),true);
    assert.notEqual(listener({history:[post],editId:'bad'},sender,assert.fail),true);
    const reply = await new Promise(resolve => {
        assert.equal(listener({history:[post]},sender,resolve),true);
    });
    assert.equal(JSON.stringify(reply),'{"confirmed":1,"dated":0}');
    assert.equal(calls.length,1);
    assert.equal(calls[0].url,'https://x.com/ann/status/123');
    assert.equal(calls[0].content,'original tweet');
    assert.equal(calls[0].context,'');
    assert.equal(calls[0].edit_context,undefined);
    assert.equal(calls[0].saved_at,undefined);
});

test('history import acknowledges only the committed prefix of a failed batch', async () => {
    let listener;
    const chrome = {runtime:{
        getURL:name => 'chrome-extension://test/' + name,
        onMessage:{addListener(fn) { listener = fn; }}
    }};
    const scope = vm.createContext({chrome, URL, postLink, preparePost, prepare, async addBookmarkDates() {}, importScripts() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    let writes = 0;
    scope.submit = async () => { if (++writes === 2) throw new Error('test failure'); };
    const sender = {url:'https://x.com/i/bookmarks',frameId:0,tab:{id:5}};
    const history = [1,2,3].map(id => ({url:'https://x.com/u/status/'+id,text:'post'}));
    const reply = await new Promise(resolve => listener({history},sender,resolve));
    assert.equal(reply.confirmed, 1);
    assert.equal(writes, 2);
});

test('only a top-level X history tab can request a delayed worker reply without saving', () => {
    let listener, fire, delay, reply;
    const chrome = {runtime:{
        getURL:name => 'chrome-extension://test/' + name,
        onMessage:{addListener(fn) { listener = fn; }}
    }};
    const scope = vm.createContext({chrome, URL, importScripts() {}, setTimeout(fn, ms) { fire = fn; delay = ms; }});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    const sender = {url:'https://x.com/i/history', frameId:0, tab:{id:5}};
    const request = {historyTick:true};
    assert.equal(listener(request, {...sender, frameId:1}, assert.fail), undefined);
    assert.equal(listener(request, {...sender, url:'https://x.com/home'}, assert.fail), undefined);
    assert.equal(fire, undefined);
    assert.equal(listener(request, sender, value=>{ reply = value; }), true);
    assert.equal(reply, undefined);
    assert.equal(delay, 500);
    fire();
    assert.equal(reply, true);
});

test('X History never saves the container URL, even while the selected tab is unknown', async () => {
    const url = 'https://x.com/i/history';
    assert.equal((await collect(url, [], '', 'bookmarks')).length, 0);
    await assert.rejects(collect(url, [], '', 'likes'), /Bookmarks/);
    assert.equal((await collect(url, [])).length, 0);
    const post = {url:'https://x.com/ann/status/8',text:'Hi'};
    assert.equal((await collect(url, [post], 'Hi')).length, 0);
    assert.equal((await collect(url, [post], 'Hi', 'bookmarks'))[0].url, post.url);
    await assert.rejects(collect(url, [post], 'Hi', 'likes'), /Bookmarks/);
});

test('X History recognizes repeated tab labels and gives Likes precedence', () => {
    const {selectedHistoryTab} = require('../../extension/model.js');
    const tabs = (...labels) => ({querySelectorAll: () => labels.map(textContent => ({textContent, getAttribute: () => null}))});
    assert.equal(selectedHistoryTab(tabs('BookmarksBookmarks')), 'bookmarks');
    assert.equal(selectedHistoryTab(tabs('Bookmarks', 'LikesLikes')), 'likes');
    assert.equal(selectedHistoryTab(tabs('History')), null);
});

test('X rows use the post timestamp and text, require a bookmark on the new feed and accept media only', () => {
    const {readPost} = require('../../extension/model.js');
    const url = 'https://x.com/ann/status/8';
    const nodes = {
        'a[id$="-time"][href*="/status/"]': {href:url},
        '[id$="-text"]': {innerText:'Original'},
    };
    const row = {matches:()=>false, closest:()=>null, querySelector:s=>nodes[s]};
    assert.equal(readPost(row, true), null);
    nodes['[data-engagement-action="bookmark"] [aria-pressed="true"]'] = {};
    assert.deepEqual(readPost(row, true), {url, text:'Original'});
    delete nodes['[id$="-text"]'];
    assert.equal(readPost(row, true), null);
    nodes['[id$="-attachments"],[data-testid="tweetPhoto"],video,[data-testid="card.wrapper"]'] = {};
    assert.deepEqual(readPost(row, true), {url, text:''});
    nodes['[id$="-promoted"]'] = {};
    assert.equal(readPost(row, true), null);
    nodes['a[href*="/status/"] time'] = {closest:()=>({href:url})};
    nodes['[data-testid="tweetText"]'] = {innerText:'Legacy'};
    assert.deepEqual(readPost({...row, matches:()=>true}, true), {url, text:'Legacy'});
});

// Drive the actual injected session with a controllable clock, recycled rows
// and worker acknowledgements. No network or browser permissions required.
function historySession(ids, tab = 'bookmarks') {
    const controls = [], listeners = {}, batches = [], scrolls = [], events = [];
    let tick, acknowledge, wake;
    const element = () => ({
        isConnected:true, setAttribute() {}, style:{}, append() {}, attachShadow:element,
        remove() { this.isConnected = false; }
    });
    const document = {body:element(), hidden:true, addEventListener() {}, removeEventListener() {}, dispatchEvent(event) { events.push(event); }, createElement(tag) {
        const node = element();
        if (tag === 'button') controls.push(node);
        return node;
    }};
    const feed = {ids, tab, pages:0, limit:Infinity};
    const scope = vm.createContext({
        document, Event, URL, postLink, innerHeight:1000, location:new URL('https://x.com/i/history?savedtrail_sync=test'),
        window:{
            scrollY:0,
            dispatchEvent(event) { events.push(event); },
            addEventListener(type, fn) { listeners[type] = fn; },
            removeEventListener(type) { delete listeners[type]; },
            scrollBy({top}) { scrolls.push(top); this.scrollY = Math.max(0,Math.min(feed.limit,this.scrollY+top)); }
        },
        MutationObserver:class { observe() {} disconnect() {} },
        setTimeout(fn) { tick = fn; }, clearTimeout() { tick = null; },
        selectedHistoryTab:()=>feed.tab,
        postRows:()=>feed.ids.map(id=>({id, getBoundingClientRect:()=>({width:400,height:120,top:50,bottom:170})})),
        readPost:row=>row.id && ({url:'https://x.com/ann/status/'+row.id,text:'Sample'}),
        chrome:{runtime:{getURL:file=>'chrome-extension://test/'+file,
            onMessage:{
                addListener(fn) { feed.report = fn; },
                removeListener() { delete feed.report; }
            },
            sendMessage({history, historyTick, historyEnd, historyPage, confirmed, dated}) {
            if (historyPage) {
                feed.pages++;
                if (!feed.getPage) throw new Error('test unavailable timeline metadata');
                return Promise.resolve(feed.getPage());
            }
            if (historyEnd) {
                feed.end = historyEnd;
                feed.summary = {confirmed, dated};
                return Promise.resolve();
            }
            if (historyTick && !feed.useWorker) throw new Error('test page timer fallback');
            if (historyTick) return new Promise(resolve=>{ wake = resolve; });
            batches.push(Array.from(history, post=>post.url.split('/').pop()));
            return new Promise(resolve=>{ acknowledge = resolve; });
        }}}
    });
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/history.js'), 'utf8'), scope);
    return {
        feed, document, listeners, batches, scrolls, events, toggle:controls[0], stop:controls[1],
        advance(n=1) {
            for (let i=0; i<n; i++) {
                const next = tick;
                tick = null;
                next?.();
            }
        },
        async wake() { const reply = wake; wake = null; reply(true); await new Promise(resolve=>setImmediate(resolve)); },
        async confirm(confirmed, dated = 0) { acknowledge({confirmed,dated}); await new Promise(resolve=>setImmediate(resolve)); }
    };
}

test('backfill waits for saves and partially mounted rows, deduplicates overlaps and waits through a slow feed', async () => {
    const s = historySession([1, 2]);
    s.advance(40);
    assert.deepEqual(s.scrolls, []);
    await s.confirm(2,1);
    s.advance();
    assert.ok(s.scrolls[0] > 0 && s.scrolls[0] < 1000);
    s.feed.ids = [];
    s.advance(8);
    assert.equal(s.scrolls.length, 1);
    s.feed.ids = [2, null];
    s.advance(2);
    assert.equal(s.scrolls.length, 1);
    s.feed.ids = [2, 3];
    s.advance();
    assert.deepEqual(s.batches, [['1','2'], ['3']]);
    await s.confirm(1);
    s.feed.limit = 700;
    s.advance(40);
    assert.ok(s.scrolls.some(step => step < 0));
    assert.equal(s.feed.end, undefined);
    s.feed.ids = [4];
    s.advance();
    assert.deepEqual(s.batches[2],['4']);
});

test('a permanently blank feed pauses for retry and never reports completion', async () => {
    const s = historySession([]);
    s.advance(220);
    assert.equal(s.feed.end,undefined);
    assert.equal(s.toggle.textContent,'Retry');
    let status;
    s.feed.report({historyStatus:true},{url:'chrome-extension://test/review.html'},message=>{status=message});
    assert.match(status,/unconfirmed/);
    const attempts = s.feed.pages;
    s.advance(80);
    assert.equal(s.feed.pages,attempts);
    s.toggle.onclick();
    s.feed.ids = [1];
    s.advance();
    assert.deepEqual(s.batches,[['1']]);
});

test('cursor recovery waits for the last save, deduplicates overlaps and verifies the end', async () => {
    const s = historySession([52]);
    s.feed.limit = 0;
    const posts = ids => ids.map(id=>({url:'https://x.com/ann/status/'+id,text:'Test'}));
    const pages = [{state:'more',posts:posts([52,53,54])},{state:'failed'},{state:'end',posts:posts([54,55])}];
    s.feed.getPage = () => pages.shift();
    await s.confirm(1,1);
    s.advance(12);
    await new Promise(resolve=>setImmediate(resolve));
    s.advance(40);
    assert.deepEqual(s.batches,[['52'],['53','54']]);
    assert.equal(s.feed.pages,1);
    await s.confirm(2,1);
    s.advance(4);
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(s.toggle.textContent,'Retry');
    assert.equal(s.feed.end,undefined);
    s.toggle.onclick();
    s.advance(4);
    await new Promise(resolve=>setImmediate(resolve));
    s.advance(40);
    assert.deepEqual(s.batches[2],['55']);
    assert.equal(s.feed.end,undefined);
    await s.confirm(1);
    s.advance();
    assert.equal(s.feed.end,'complete');
    assert.deepEqual(s.feed.summary,{confirmed:4,dated:2});
});

test('partial save pauses scrolling, retries only unsaved posts and honors Finish while saving', async () => {
    const s = historySession([1, 2, 3]);
    await s.confirm(1);
    s.advance(40);
    assert.equal(s.toggle.textContent, 'Retry');
    s.toggle.onclick();
    assert.deepEqual(s.batches, [['1','2','3'], ['2','3']]);
    s.stop.onclick();
    assert.equal(s.stop.disabled, true);
    await s.confirm(2);
    s.feed.ids = [4];
    s.advance(40);
    assert.deepEqual(s.scrolls, []);
    assert.equal(s.batches.length, 2);
    assert.equal(s.stop.textContent, 'Close');
    assert.equal(s.stop.disabled, false);
});

test('a hidden tab advances on worker replies, notifies the feed and still stops on Likes', async () => {
    const s = historySession([1]);
    await s.confirm(1);
    s.feed.useWorker = true;
    s.advance();
    assert.equal(s.scrolls.length, 1);
    assert.equal(s.events[0].type, 'scroll');
    assert.equal(s.events[0].bubbles, true);
    s.feed.ids = [1, 2];
    await s.wake();
    assert.deepEqual(s.batches, [['1'], ['2']]);
    await s.wake();
    assert.equal(s.scrolls.length, 1);
    await s.confirm(1);
    await s.wake();
    assert.equal(s.scrolls.length, 2);
    s.feed.tab = 'likes';
    s.feed.ids = [3];
    await s.wake();
    assert.equal(s.batches.length, 2);
    assert.deepEqual(s.listeners, {});
});

test('a tab switch cannot resume a paused import and leaving the feed stops the session', async () => {
    const s = historySession([1]);
    await s.confirm(1);
    s.toggle.onclick();
    s.document.hidden = true;
    s.advance(40);
    assert.deepEqual(s.scrolls, []);
    s.document.hidden = false;
    s.toggle.onclick();
    s.advance();
    assert.equal(s.scrolls.length, 0);
    s.document.hidden = true;
    s.advance();
    assert.equal(s.scrolls.length, 1);
    assert.equal(s.events.length, 1);
    s.feed.tab = 'likes';
    s.feed.ids = [2];
    s.advance();
    s.feed.tab = 'bookmarks';
    s.advance();
    assert.equal(s.batches.length, 1);
    assert.deepEqual(s.listeners, {});

    assert.equal(s.feed.end, 'cancel');
    const unknown = historySession([1], null);
    assert.deepEqual(unknown.batches, []);
    assert.deepEqual(unknown.listeners, {});
});

test('X client-side navigation uses the current tab route but never changes origin or sends notes', async () => {
    let listener;
    const chrome = {runtime:{
        getURL:name => 'chrome-extension://test/' + name,
        onMessage:{addListener(fn) { listener = fn; }}
    }};
    const requests = [];
    const scope = vm.createContext({chrome, URL, postLink, preparePost, async addBookmarkDates() {}, importScripts() {}, URLSearchParams, AbortSignal,
        fetch:async (url, opts) => {
            requests.push({url, fields:opts.body});
            return Response.json({title:'Mine', context:'private'});
        }});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/worker.js'), 'utf8'), scope);
    const sender = {url:'https://x.com/home', frameId:0, tab:{id:5,url:'https://x.com/i/history'}};
    const message = {history:[{url:'https://x.com/ann/status/8',text:'🌍'.repeat(10000)}]};
    for (const other of [{...sender,url:'https://evil.example/home'},
        {...sender,url:'https://x.com/i/history',tab:{id:5,url:'https://x.com/home'}}]) {
        assert.notEqual(listener(message,other,assert.fail), true);
    }
    const save = () => new Promise(resolve=>listener(message,sender,resolve));
    assert.deepEqual(JSON.parse(JSON.stringify(await save())), {confirmed:1,dated:0});
    assert.equal(requests.length,1);
    assert.equal(requests[0].url,'https://savedtrail.com/library/capture/content');
    assert.equal(requests[0].fields.get('content'), message.history[0].text);
    assert.equal(requests[0].fields.get('context'), '');
    for (const [status, reason] of [[404,/update/], [403,/HTTP 403/], [401,/Sign in/]]) {
        scope.fetch = async () => new Response('private response', {status});
        const result = await save();
        assert.equal(result.confirmed, 0);
        assert.match(result.error, reason);
        assert.doesNotMatch(result.error, /private/);
    }
});

test('X bookmark order yields a save date only for plausible timestamps and matching posts', () => {
    const {datesFromTimeline} = require('../../extension/bookmark-dates.js');
    const ms = Date.parse('2023-02-01T12:34:56.123Z');
    const index = time => String((BigInt(time) << 20n) + 999999n);
    function entry(rest_id, sortIndex, created_at = '2022-01-01T00:00:00Z') {
        const tweet = {rest_id, legacy:{created_at}};
        return {sortIndex, content:{itemContent:{tweet_results:{result:{tweet}}}}};
    }
    const entries = [
        entry('123',index(ms)), entry('124',index(Date.now()+60000)),
        entry('125',index(ms),'2024-01-01T00:00:00Z'), entry('126','not a number'),
        entry('127',undefined), entry('128',index(ms),'invalid'), {content:{}}
    ];
    const dates = new Map();
    datesFromTimeline({home:{timeline:{instructions:[{entries}]}}}, dates);
    assert.equal(dates.size,0);
    datesFromTimeline({bookmark_timeline_v2:{timeline:{instructions:[{entries}]}}}, dates);
    assert.deepEqual([...dates], [['123',ms]]);
});

function backgroundSession() {
    const removed = [], released = [], registered = [], session = {};
    let onRemoved;
    const source = {url:'https://x.com/i/history', historyTab:'bookmarks'};
    const helper = {id:2, status:'complete'};
    const chrome = {
        storage:{session:{
            get:async () => ({...session}),
            set:async changes => Object.assign(session,changes),
            remove:async key => delete session[key]
        }},
        permissions:{remove:async access => released.push(...access.origins)},
        tabs:{
            onRemoved:{addListener(fn) { onRemoved = fn; }},
            create:async options => Object.assign(helper, options),
            get:async id => { assert.equal(id,helper.id); return helper; },
            remove:async id => { removed.push(id); onRemoved(id); }
        },
        scripting:{
            registerContentScripts:async scripts => registered.push(...scripts),
            unregisterContentScripts:async () => {},
            executeScript:async ({target,files,world,args,func}) => {
                if (target.tabId === 1) {
                    assert.deepEqual([...files], ['model.js','read.js']);
                    return [{result:source}];
                }
                assert.equal(target.tabId,helper.id);
                if (world === 'MAIN') {
                    assert.deepEqual([...target.documentIds],['helper-document']);
                    return [{result:func(...args)}];
                }
                assert.deepEqual([...files],['model.js','history.js']);
                return [{result:true}];
            }
        },
        runtime:{onMessage:{addListener() {}}}
    };
    const window = {savedTrailBookmarkDates:new Map([['9', Date.UTC(2023,1,1)],['11',Date.now()+60000]])};
    const scope = vm.createContext({chrome,window,URL,crypto,importScripts() {},setTimeout:fn=>fn()});
    for (const script of ['worker','background']) {
        vm.runInContext(fs.readFileSync(require.resolve('../../extension/'+script+'.js'),'utf8'),scope);
    }
    return {scope,helper,source,session,removed,released,registered};
}

test('the worker owns a single inactive helper, accepts its dates and closes only that tab', async () => {
    const {scope,helper,session,removed,released,registered} = backgroundSession();
    const [first,second] = await Promise.all([1,2].map(()=>scope.startImport({tabId:1,release:true})));
    assert.equal(first.started,true);
    assert.match(second.error,/already/);
    assert.equal(helper.active,false);
    assert.match(helper.url,/^https:\/\/x\.com\/i\/history\?savedtrail_sync=.+/);
    assert.deepEqual([...registered[0].matches],[helper.url]);
    assert.equal(registered[0].runAt,'document_start');
    const sender = {tab:helper,url:helper.url,documentId:'helper-document'};
    const items = [9,10,11].map(id=>({url:'https://x.com/person/status/'+id}));
    await assert.rejects(scope.addBookmarkDates({...sender,tab:{id:1}},items),/ended/);
    await scope.addBookmarkDates(sender,items);
    assert.deepEqual(items.map(item=>item.saved_at),['2023-02-01T00:00:00.000Z',undefined,undefined]);
    await scope.endImport(1,true);
    assert.equal(session.importTab.id,2);
    await scope.endImport(helper.id,true,{confirmed:3,dated:1});
    assert.equal(session.importTab,undefined);
    assert.deepEqual(session.lastImport,{confirmed:3,dated:1});
    assert.deepEqual(removed,[2]);
    assert.deepEqual(released,['https://x.com/*']);
    await assert.rejects(scope.addBookmarkDates(sender,items),/ended/);
});

test('cleanup leaves a foreground or repurposed tab and existing site access alone', async () => {
    for (const change of [{active:true},{url:'https://x.com/home'},{pendingUrl:'https://example.org/'}]) {
        const {scope,helper,removed,released} = backgroundSession();
        assert.equal((await scope.startImport({tabId:1,release:false})).started,true);
        Object.assign(helper,change);
        await scope.endImport(helper.id,true);
        assert.deepEqual(removed,[]);
        assert.deepEqual(released,[]);
    }
    const {scope,source,registered,released} = backgroundSession();
    source.historyTab = 'likes';
    assert.match((await scope.startImport({tabId:1,release:true})).error,/Bookmarks/);
    assert.deepEqual(registered,[]);
    assert.deepEqual(released,['https://x.com/*']);
});

test('History reads server-rendered bookmark dates and later BookmarkTimeline pages', async () => {
    const {datesFromPage} = require('../../extension/bookmark-dates.js');
    const ms = Date.UTC(2023,1,1);
    const sort_index = String(BigInt(ms) << 20n);
    const data = entries => ({bookmark_timeline_v2:{timeline:{instructions:[{entries}]}}});
    const initial = JSON.stringify(data([
        {entry_id:'tweet-111',sort_index},
        {entry_id:'tweet-222'}, {entry_id:'cursor-bottom-1',sort_index},
        {entry_id:'tweet-2000000000000000000',sort_index}
    ]));
    const dates = new Map();
    datesFromPage(initial.replace('bookmark_timeline_v2','home'),dates);
    assert.equal(dates.size,0);
    datesFromPage(JSON.stringify(initial),dates);
    assert.deepEqual([...dates],[['111',ms]]);

    const window = {fetch:async url=>({url,ok:true,clone:()=>({json:async()=>({data:data([
        {sort_index,content:{itemContent:{tweet_results:{result:{rest_id:'333'}}}}}
    ])})})})};
    const scope = vm.createContext({window,URL,location:new URL('https://x.com/i/history'),
        document:{addEventListener() {}},XMLHttpRequest:class {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/bookmark-dates.js'),'utf8'),scope);
    await window.fetch('https://api.x.com/graphql/id/Likes');
    await window.fetch('https://example.org/graphql/id/BookmarkTimeline');
    assert.equal(window.savedTrailBookmarkDates.size,0);
    await window.fetch('https://api.x.com/graphql/id/BookmarkTimeline?variables=example');
    assert.equal(window.savedTrailBookmarkDates.get('333'),ms);
});

test('a stalled timeline follows only X bookmark cursors, keeping GET settings and rejecting partial responses', async () => {
    const calls = [];
    const page = (id, cursor) => {
        const post = {rest_id:id,core:{user_results:{result:{core:{screen_name:'ann'}}}},
            legacy:{full_text:'Short'},note_tweet:{note_tweet_results:{result:{text:'Longer'}}}};
        const entries = [{content:{itemContent:{tweet_results:{result:post}}}}];
        if (cursor) entries.push({content:{cursor_type:'Bottom',value:cursor}});
        return {data:{bookmark_timeline_v2:{timeline:{instructions:[{__typename:'TimelineAddEntries',entries}]}}}};
    };
    const original = new URL('https://api.x.com/graphql/test/BookmarkTimeline?features=example');
    original.searchParams.set('variables',JSON.stringify({count:20,cursor:'first'}));
    const replies = [page('52','older'),{...page('999'),errors:[{}]},page('53','last'),page('54')];
    const window = {fetch:async (input,opts)=>{
        const request = new Request(input,opts);
        calls.push(request);
        const body = replies.shift();
        return {url:request.url,ok:true,clone:()=>({json:async()=>body}),json:async()=>body};
    }};
    const scope = vm.createContext({window,URL,Request,AbortSignal,location:new URL('https://x.com/i/history'),
        document:{addEventListener() {}},XMLHttpRequest:class {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/bookmark-dates.js'),'utf8'),scope);
    await window.fetch(original.href,{credentials:'include'});
    await new Promise(resolve=>setImmediate(resolve));
    window.savedTrailRendered(['52']);
    assert.equal((await window.savedTrailBookmarkPage()).state,'failed');
    const recovered = await window.savedTrailBookmarkPage();
    assert.equal(recovered.state,'more');
    assert.deepEqual(JSON.parse(JSON.stringify(recovered.posts)),[{url:'https://x.com/ann/status/53',text:'Longer'}]);
    const last = await window.savedTrailBookmarkPage();
    assert.equal(last.state,'end');
    assert.equal(last.posts[0].url,'https://x.com/ann/status/54');
    assert.equal((await window.savedTrailBookmarkPage()).state,'end');
    assert.equal(calls.length,4);
    for (const [i,request] of calls.entries()) {
        const url = new URL(request.url);
        assert.equal(url.origin+url.pathname,original.origin+original.pathname);
        assert.equal(url.searchParams.get('features'),'example');
        assert.equal(request.method,'GET');
        assert.equal(request.credentials,'include');
        if (i) assert.equal(request.redirect,'error');
        assert.deepEqual(JSON.parse(url.searchParams.get('variables')),
            {count:20,cursor:['first','older','older','last'][i]});
    }
});

test('X rate limits pause the run and a late page cannot save after switching feeds', async () => {
    const s = historySession([]);
    s.feed.getPage = () => ({state:'limited'});
    s.advance(12);
    await new Promise(resolve=>setImmediate(resolve));
    s.advance(120);
    assert.equal(s.feed.pages,1);
    assert.equal(s.feed.end,undefined);
    assert.equal(s.toggle.textContent,'Retry');
    let reply;
    s.feed.getPage = () => new Promise(resolve=>{reply=resolve});
    s.toggle.onclick();
    s.advance(12);
    s.feed.tab = 'likes';
    s.advance();
    reply({state:'end',posts:[{url:'https://x.com/ann/status/53',text:'Test'}]});
    await new Promise(resolve=>setImmediate(resolve));
    assert.deepEqual(s.batches,[]);
    assert.equal(s.feed.end,'cancel');
});
