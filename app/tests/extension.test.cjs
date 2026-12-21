const test = require('node:test');
const assert = require('node:assert/strict');
const {prepare, preparePost, postLink, redactLinks, redditSaved} = require('../../extension/model.js');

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
test('X import access is optional and no browsing history or webRequest permissions are required', () => {
    const m = require('../../extension/manifest.json');
    assert.deepEqual(m.permissions, ['activeTab','scripting','storage','alarms']);
    assert.deepEqual(m.optional_permissions, ['cookies','bookmarks']);
    assert.deepEqual(m.optional_host_permissions, ['https://x.com/*','https://api.x.com/*','https://abs.twimg.com/*','https://www.reddit.com/*']);
    assert.deepEqual(m.host_permissions, ['https://savedtrail.com/*']);
});

const vm = require('node:vm');
const fs = require('node:fs');
async function collect(url, posts, highlighted = '', historyTab = null) {
    const chrome = {runtime:{onMessage:{addListener() {}}},
        action: {onClicked: {addListener() {}}},
        scripting: {executeScript: async () => [{result: {url, title:'Example', posts, highlighted, historyTab}}]}
    };
    const scope = vm.createContext({chrome, URL, prepare, preparePost, postLink, redditSaved, importScripts() {}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/capture.js'), 'utf8'), scope);
    return scope.capture({id:1});
}

test('capture only the matching permalink, never a reply', async () => {
    const post = {url:'https://x.com/ann/status/8',text:'Hi 🌍',publishedAt:'2024-01-02T03:04:05Z'};
    const reply = {url:'https://x.com/bob/status/9',text:'other'};
    const [item, extra] = await collect(post.url + '?s=20', [reply, post]);
    assert.equal(item.post_id, '8');
    assert.deepEqual(Object.keys(item).sort(), ['post_id','published_at','url']);
    assert.deepEqual((await collect(post.url, [], 'collapsed'))[0], {url:post.url,post_id:'8'});
    assert.equal(item.published_at, '2024-01-02T03:04:05.000Z');
    assert.equal(item.saved_at, undefined);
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
    assert.deepEqual(items[0], {url:post.url,post_id:'9'});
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

test('X rows use only the post timestamp link and require a bookmark on the new feed', () => {
    const {readPost} = require('../../extension/model.js');
    const url = 'https://x.com/ann/status/8';
    const publishedAt = '2023-02-01T10:00:00Z';
    const nodes = {
        'a[id$="-time"][href*="/status/"]': {href:url,querySelector:()=>({dateTime:publishedAt})},
        '[id$="-text"]': {innerText:'Original'},
    };
    const row = {matches:()=>false, closest:()=>null, querySelector:s=>nodes[s]};
    assert.equal(readPost(row, true), null);
    nodes['[data-engagement-action="bookmark"] [aria-pressed="true"]'] = {};
    assert.deepEqual(readPost(row, true), {url,publishedAt});
    delete nodes['[id$="-text"]'];
    assert.deepEqual(readPost(row, true), {url,publishedAt});
    nodes['[id$="-promoted"]'] = {};
    assert.equal(readPost(row, true), null);
    nodes['a[href*="/status/"] time'] = {closest:()=>({href:url})};
    nodes['[data-testid="tweetText"]'] = {innerText:'Legacy'};
    assert.deepEqual(readPost({...row, matches:()=>true}, true), {url,publishedAt:undefined});
});

// The worker has no tabs API. The only tab interaction is a one-off snapshot
// of the History page the user invoked the extension on.
const asset = 'https://abs.twimg.com/x-web/x-web/assets/example.js';
const snapshot = {url:'https://x.com/i/history',assets:[asset,'https://evil.example/x.js']};
const grant = {origins:['https://api.x.com/*','https://abs.twimg.com/*'],permissions:['cookies']};
const startRun = {action:'start',tabId:1,grant};
function post(id, time = Date.UTC(2023,1,1)) {
    const tweet = {rest_id:String(id),core:{user_results:{result:{core:{screen_name:'ann'}}}},
        legacy:{full_text:'Short',created_at:'2022-01-01T00:00:00Z'},
        note_tweet:{note_tweet_results:{result:{text:'Longer'}}}};
    return {sort_index:String(BigInt(time)<<20n),content:{itemContent:{tweet_results:{result:{tweet}}}}};
}
function timeline(entries, cursor) {
    entries = entries.slice();
    if (cursor) entries.push({content:{cursor_type:'Bottom',value:cursor}});
    return {data:{bookmark_timeline_v2:{timeline:{instructions:[{__typename:'TimelineAddEntries',entries}]}}}};
}

function serviceWorker({session={},local={},source=snapshot,pages=[],write}={}) {
    const requested = [], saved = [], released = [], alarms = new Set(), snapshots = [];
    let listener, alarm;
    const runtime = {
        getURL:name=>'chrome-extension://test/'+name,
        onMessage:{addListener(fn) { listener=fn; }},
        onStartup:{addListener() {}},onInstalled:{addListener() {}}
    };
    const storage = data=>({
        get:async()=>structuredClone(data),
        set:async changes=>Object.assign(data,structuredClone(changes)),
        remove:async key=>delete data[key]
    });
    const chrome = {runtime,storage:{session:storage(session),local:storage(local)},
        action:{setBadgeText:async()=>{}},
        alarms:{create:async name=>alarms.add(name),clear:async name=>alarms.delete(name),
            onAlarm:{addListener(fn){alarm=fn;}}},
        permissions:{remove:async value=>released.push(value)},
        scripting:{executeScript:async ({target})=>{
            snapshots.push(target.tabId);
            if (!source) throw new Error('Original tab has closed');
            return [{result:source}];
        }},
        cookies:{get:async ({url,name})=>{
            assert.equal(url,'https://x.com/');
            assert.equal(name,'ct0');
            return {value:'test-csrf'};
        }}
    };
    const scope = vm.createContext({chrome,URL,URLSearchParams,AbortController,AbortSignal,TextEncoder,
        setTimeout:fn=>setImmediate(fn),clearTimeout,importScripts(){},
        fetch:async (url,options)=>{
            if (url === asset) {
                assert.equal(options.credentials,'omit');
                return new Response('AAAAAAAAAAAAAAAAAAAAANRILg'+'x'.repeat(78)+
                    ' id:"query-1",metadata:{},name:"BookmarkTimeline",operationKind:"query",text:null,providedVariables:{__relay_internal__pv__isloggedin:true}');
            }
            if (url === 'https://savedtrail.com/library/capture/x') {
                assert.equal(options.headers,undefined);
                assert.equal(options.redirect,'manual');
                const fields = Object.fromEntries(options.body);
                if (write) await write(fields);
                saved.push(fields);
                return Response.json({title:'OK',context:''});
            }
            const api = new URL(url);
            assert.equal(api.origin+api.pathname,'https://api.x.com/graphql/query-1/BookmarkTimeline');
            assert.equal(options.credentials,'include');
            assert.equal(options.redirect,'error');
            assert.equal(options.headers['x-csrf-token'],'test-csrf');
            const variables = JSON.parse(api.searchParams.get('variables'));
            assert.equal(variables.__relay_internal__pv__isloggedin,true);
            requested.push(variables.cursor);
            const page = pages.shift();
            if (!page) throw new Error('Unexpected request');
            return page instanceof Response ? page : Response.json(page);
        }});
    for (const script of ['worker','model','x-bookmarks','background']) {
        vm.runInContext(fs.readFileSync(require.resolve('../../extension/'+script+'.js'),'utf8'),scope);
    }
    const command=bookmarks=>new Promise(resolve=>listener({bookmarks},{url:runtime.getURL('review.html')},resolve));
    const done=()=>vm.runInContext('running?.done',scope);
    return {command,done,alarm,session,local,requested,saved,released,alarms,snapshots,listener,scope};
}

test('the service worker imports 100 bookmarks across overlapping pages without a tab or any scrolling',async()=>{
    const entries = Array.from({length:100},(_,i)=>post(i+1));
    const w=serviceWorker({pages:[timeline(entries.slice(0,52),'next'),timeline(entries.slice(51),'end'),timeline([],'end')]});
    assert.equal((await w.command(startRun)).ok,true);
    await w.done();
    assert.deepEqual(w.snapshots,[1]);
    assert.deepEqual(w.requested,[undefined,'next','end']);
    assert.equal(w.saved.length,100);
    assert.equal(w.saved[52].url,'https://x.com/ann/status/53');
    assert.equal(w.saved[52].post_id,'53');
    assert.deepEqual(Object.keys(w.saved[52]).sort(),['post_id','published_at','saved_at','url']);
    assert.equal(w.saved[52].published_at,'2022-01-01T00:00:00.000Z');
    assert.equal(w.saved[52].saved_at,'2023-02-01T00:00:00.000Z');
    assert.deepEqual(w.session.importStatus,{phase:'complete',message:'',confirmed:100,dated:100,pages:3});
    assert.equal(w.session.bookmarkJob,undefined);
    assert.deepEqual(w.released,[grant]);
    assert.equal(w.alarms.size,0);
    assert.deepEqual(w.local,{});
});

test('retry in a new worker without X open skips confirmed writes on a partially saved page',async()=>{
    const page=timeline([post(2),post(3)]);
    const w=serviceWorker({pages:[timeline([post(1)],'page-2'),page],write:async fields=>{
        if (fields.url.endsWith('/3')) throw new Error('Write failed');
    }});
    await w.command(startRun);
    await w.done();
    assert.equal(w.session.importStatus.phase,'failed');
    assert.equal(w.session.importStatus.confirmed,2);
    assert.equal(w.session.bookmarkJob.cursor,'page-2');
    assert.doesNotMatch(JSON.stringify(w.session),/test-csrf|Longer|Bearer/);
    const retry=serviceWorker({session:w.session,source:null,pages:[page]});
    await retry.command({action:'resume',grant});
    await retry.done();
    assert.deepEqual(retry.snapshots,[]);
    assert.deepEqual(retry.requested,['page-2']);
    assert.deepEqual(retry.saved.map(s=>s.url),['https://x.com/ann/status/3']);
    assert.equal(retry.session.importStatus.confirmed,3);
});

test('the restart alarm continues a saved cursor after suspension without the original tab',async()=>{
    const session={importStatus:{phase:'running'},bookmarkJob:{cursor:'two',cursors:['two'],pages:1,dated:1,ids:['1'],assets:[asset]}};
    const w=serviceWorker({session,local:{importGrant:grant},source:null,pages:[timeline([post(2)])]});
    await w.alarm({name:'savedtrail-bookmark-import'});
    await w.done();
    assert.deepEqual(w.requested,['two']);
    assert.deepEqual(w.snapshots,[]);
    assert.equal(w.session.importStatus.phase,'complete');
    assert.equal(w.session.importStatus.confirmed,2);
});

test('partial X responses, rate limits and cursor loops do not silently finish',async()=>{
    for (const response of [{...timeline([post(1)]),errors:[{}]}, {},new Response('',{status:429}),timeline([post(1)],'same')]) {
        const w=serviceWorker({pages:[timeline([post(1)],'same'),response]});
        await w.command(startRun);
        await w.done();
        assert.equal(w.session.importStatus.phase,'failed');
        assert.equal(w.saved.length,1);
        assert.equal(w.session.bookmarkJob.cursor,'same');
        assert.deepEqual(w.released,[grant]);
        await w.command({action:'stop'});
        assert.equal(w.session.bookmarkJob,undefined);
    }
});

test('worker ignores page messages and refuses folder, third-party and lookalike sources',async()=>{
    for (const url of ['https://x.com/i/bookmarks/4','https://evil.example/i/history','https://x.com.evil.example/i/history']){
        const w=serviceWorker({source:{...snapshot,url}});
        assert.equal(w.listener({bookmarks:startRun},{url},assert.fail),undefined);
        assert.equal(w.listener({items:[{title:'payload'}]},{url},assert.fail),undefined);
        await w.command(startRun);
        await w.done();
        assert.equal(w.session.importStatus.phase,'error');
        assert.deepEqual(w.released,[grant]);
        assert.deepEqual(w.requested,[]);
    }
});

test('bookmark dates reject future dates and dates before publication, and support legacy ordering',()=>{
    const {scope}=serviceWorker();
    const entries=[post(1),post(2,Date.now()+60000),post(3,Date.UTC(2020,1,1)),post(4)];
    entries[0].sortIndex=entries[0].sort_index;
    delete entries[0].sort_index;
    entries[3].sort_index='malformed';
    const {posts}=scope.bookmarkPage(timeline(entries));
    assert.deepEqual([...posts.values()].map(item=>item.saved_at),['2023-02-01T00:00:00.000Z',undefined,undefined,undefined]);
});

test('pause finishes the current write and resumes from the first unconfirmed bookmark',async()=>{
    let release, started;
    const pending = new Promise(resolve=>{release=resolve});
    const writing = new Promise(resolve=>{started=resolve});
    const page = timeline([post(1),post(2)]);
    const w=serviceWorker({pages:[page,page],write:async()=>{started();await pending;}});
    const [first,duplicate] = await Promise.all([w.command(startRun),w.command(startRun)]);
    assert.equal(first.ok,true);
    assert.match(duplicate.error,/already/);
    await writing;
    const pause=w.command({action:'pause'});
    release();
    await pause;
    assert.equal(w.session.importStatus.phase,'paused');
    assert.equal(w.session.importStatus.confirmed,1);
    assert.equal(w.alarms.size,0);
    assert.deepEqual(w.released,[grant]);
    await w.command({action:'resume',grant});
    await w.done();
    assert.deepEqual(w.saved.map(s=>s.url),['https://x.com/ann/status/1','https://x.com/ann/status/2']);
    assert.equal(w.session.importStatus.phase,'complete');
});

test('missing public X client metadata fails safely without tab creation or bookmark reads',async()=>{
    const w=serviceWorker({source:{url:snapshot.url,assets:['https://evil.example/x.js']}});
    await w.command(startRun);
    await w.done();
    assert.equal(w.session.importStatus.phase,'error');
    assert.equal(w.session.bookmarkJob,undefined);
    assert.deepEqual(w.released,[grant]);
    assert.deepEqual(w.requested,[]);
});

test('the progress popup on another tab never autosaves that page and requests only optional access on resume',async()=>{
    const buttons = [], messages = [], requests = [];
    function element() {
        return {append(){},setAttribute(){},replaceChildren(){buttons.length=0;},style:{}};
    }
    const main=element(), footer=element();
    const document={
        querySelector:name=>name==='main'?main:footer,
        createElement(tag){
            const node=element();
            if (tag==='button') buttons.push(node);
            return node;
        }
    };
    const manifest=require('../../extension/manifest.json');
    let change, captures=0;
    const chrome={
        tabs:{query:async()=>[{id:123,url:'https://example.org/'}]},
        runtime:{getManifest:()=>manifest,sendMessage:async msg=>{messages.push(msg);return {ok:true};}},
        permissions:{
            getAll:async()=>({origins:['https://x.com/*'],permissions:[]}),
            request:async value=>{requests.push(value);return true;}
        },
        storage:{
            session:{get:async()=>({importStatus:{phase:'running',confirmed:52,dated:42,message:''}})},
            onChanged:{addListener:fn=>{change=fn;}}
        }
    };
    const context=vm.createContext({chrome,document,redditSaved,capture:async()=>{captures++;return [];}});
    await vm.runInContext(fs.readFileSync(require.resolve('../../extension/review.js'),'utf8'),context);
    assert.deepEqual(buttons.map(b=>b.textContent),['Pause','Stop','Save this page']);
    await buttons[0].onclick();
    assert.equal(messages[0].bookmarks.action,'pause');
    assert.equal(requests.length,0);
    change({importStatus:{newValue:{phase:'paused',confirmed:52,dated:42,message:''}}},'session');
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(buttons[0].textContent,'Resume');
    await buttons[0].onclick();
    assert.equal(requests.length,1);
    assert.equal(messages[1].bookmarks.action,'resume');
    assert.deepEqual(messages[1].bookmarks.grant.origins,['https://api.x.com/*','https://abs.twimg.com/*']);
    assert.equal(captures,0);
});

test('X selection identifies rows without reading the post text, page title or highlighted passage', () => {
    const location = new URL('https://x.com/i/bookmarks');
    const href = 'https://x.com/ann/status/18446744073709551614';
    const row = {
        matches:()=>false, closest:()=>null,
        querySelector(selector) {
            if (selector.includes('aria-pressed')) return {};
            if (selector.includes('-time')) return {href};
            if (selector.includes('-text')) assert.fail('Read the post body');
            return null;
        }
    };
    const window = {getSelection:()=>({
        isCollapsed:false, rangeCount:1,
        getRangeAt:()=>({intersectsNode:node=>node===row}),
        toString:()=>assert.fail('Read the highlighted passage')
    })};
    const document = {querySelectorAll:()=>[row],get title(){assert.fail('Read the title')}};
    const scope = vm.createContext({location,document,window,URL});
    const run = script=>vm.runInContext(fs.readFileSync(require.resolve('../../extension/'+script+'.js'),'utf8'),scope);
    run('model');
    const result = run('read');
    assert.equal(result.highlighted,true);
    assert.deepEqual(JSON.parse(JSON.stringify(result.posts)),[{url:href}]);
});

test('bulk import keeps a bare ID without an author and skips malformed IDs',async()=>{
    const bare = {content:{item_content:{tweet_results:{result:{rest_id:'1851627802027758005'}}}}};
    const w=serviceWorker({pages:[timeline([post('0'), post('18446744073709551616'),bare])]});
    await w.command(startRun);
    await w.done();
    assert.deepEqual(w.saved,[{post_id:'1851627802027758005',url:'https://x.com/i/web/status/1851627802027758005'}]);
});

// Values created inside the vm context have another realm's prototypes.
const plain = value => JSON.parse(JSON.stringify(value));
function bookmarkScope(chrome, extra = {}) {
    const scope = vm.createContext({chrome, prepare, URL, TextEncoder, AbortSignal, Date, setTimeout, clearTimeout, ...extra});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/browser-bookmarks.js'), 'utf8'), scope);
    return scope;
}
const bookmarkTree = [{id:'0', title:'', children:[
    {id:'1', title:'Bookmarks bar', children:[
        {id:'5', title:'Example', url:'https://example.org/', dateAdded:Date.UTC(2020,0,2)},
        {id:'6', title:'Reading', children:[
            {id:'7', title:' Rust\n book ', children:[{id:'8', title:'', url:'https://doc.rust-lang.org/book/', dateAdded:1e15}]},
            {id:'9', title:'Bookmarklet', url:'javascript:alert(1)'},
            {id:'10', title:'Reset', url:'https://example.org/reset?token=abc'},
            {id:'11', title:'Settings', url:'chrome://settings/'}
        ]}
    ]},
    {id:'2', title:'Other bookmarks', children:[]}
]}];

test('Chrome bookmarks keep folder paths and dates and skip private or non-web links', () => {
    const {flattenBookmarks, pendingBookmarks, bookmarkFingerprint} = bookmarkScope(undefined);
    const {items, skipped} = flattenBookmarks(bookmarkTree, Date.UTC(2024,0,1));
    assert.equal(skipped, 3);
    assert.deepEqual(plain(items), [
        {id:'5', url:'https://example.org/', title:'Example', folders:[], saved_at:'2020-01-02T00:00:00.000Z'},
        {id:'8', url:'https://doc.rust-lang.org/book/', title:'doc.rust-lang.org', folders:['Reading','Rust book']}
    ]);
    const sent = {5:bookmarkFingerprint(items[0])};
    assert.deepEqual(plain(pendingBookmarks(items, sent).map(item => item.id)), ['8']);
    // A rename or a move changes the checksum, so the bookmark is sent again.
    assert.notEqual(bookmarkFingerprint({...items[0], title:'Renamed'}), sent[5]);
    assert.notEqual(bookmarkFingerprint({...items[0], folders:['Later']}), sent[5]);
});

function bookmarkChrome(tree, granted = true) {
    const local = {}, listeners = {}, removed = [];
    const event = name => ({addListener:fn => { listeners[name] = fn; }});
    const chrome = {
        runtime:{onMessage:event('message'), getURL:path => 'chrome-extension://id/' + path, onStartup:event('startup'), onInstalled:event('installed')},
        alarms:{onAlarm:event('alarm'), create:async name => { local.alarm = name; }, clear:async () => { delete local.alarm; }},
        permissions:{onAdded:event('added'), contains:async () => granted, remove:async value => { removed.push(value); }},
        storage:{local:{
            get:async keys => Object.fromEntries([].concat(keys).filter(key => key in local).map(key => [key, structuredClone(local[key])])),
            set:async values => { Object.assign(local, structuredClone(values)); },
            remove:async keys => { for (const key of [].concat(keys)) delete local[key]; }
        }},
        bookmarks:{getTree:async () => tree, onCreated:event('created'), onChanged:event('changed'), onMoved:event('moved'),
            onRemoved:event('removed'), onImportEnded:event('imported')}
    };
    const command = action => new Promise(resolve =>
        listeners.message({browserBookmarks:{action}}, {url:chrome.runtime.getURL('review.html')}, resolve));
    return {chrome, local, listeners, removed, command};
}

test('bookmark sync sends each bookmark once, resends changes and stops when turned off', async () => {
    const tree = structuredClone(bookmarkTree);
    const {chrome, local, listeners, removed, command} = bookmarkChrome(tree);
    const requests = [];
    let status = 200;
    const scope = bookmarkScope(chrome, {
        setTimeout:fn => setImmediate(fn), clearTimeout(){},
        fetch:async (url, options) => {
            requests.push({url, credentials:options.credentials, redirect:options.redirect, items:JSON.parse(options.body).items});
            return new Response('{}', {status});
        }});
    // Foreign pages cannot drive the sync.
    assert.equal(listeners.message({browserBookmarks:{action:'enable'}}, {url:'https://evil.example/'}, () => {}), undefined);
    assert.deepEqual(plain(await command('enable')), {ok:true});
    await scope.syncBookmarks();
    assert.equal(requests.length, 1);
    assert.equal(requests[0].url, 'https://savedtrail.com/library/capture/bookmarks');
    assert.equal(requests[0].credentials, 'include');
    assert.equal(requests[0].redirect, 'manual');
    assert.deepEqual(requests[0].items.map(item => item.id), ['5','8']);
    assert.equal(local.bookmarkSync.phase, 'idle');
    assert.equal(local.bookmarkSync.total, 2);
    assert.equal(local.bookmarkSync.skipped, 3);
    assert.equal(local.alarm, 'savedtrail-browser-bookmarks');

    // Nothing changed: the periodic run sends nothing.
    listeners.alarm({name:'savedtrail-browser-bookmarks'});
    await scope.syncBookmarks();
    assert.equal(requests.length, 1);

    // Renaming a folder resends only the bookmarks beneath it.
    tree[0].children[0].children[1].title = 'Read later';
    listeners.changed();
    await new Promise(resolve => setImmediate(resolve));
    await scope.syncBookmarks();
    assert.deepEqual(requests[1].items.map(item => [item.id, item.folders]), [['8',['Read later','Rust book']]]);

    // A failure keeps the confirmed checksums and reports why.
    status = 401;
    tree[0].children[0].children[0].title = 'Renamed';
    await scope.syncBookmarks();
    assert.equal(local.bookmarkSync.phase, 'failed');
    assert.match(local.bookmarkSync.message, /Sign in/);
    status = 200;
    assert.deepEqual(plain(await command('sync')), {ok:true});
    await scope.syncBookmarks();
    assert.deepEqual(requests.at(-1).items.map(item => item.title), ['Renamed']);
    assert.equal(local.bookmarkSync.phase, 'idle');

    assert.deepEqual(plain(await command('disable')), {ok:true});
    assert.deepEqual(plain(removed), [{permissions:['bookmarks']}]);
    assert.equal(local.bookmarkSync, undefined);
    assert.equal(local.bookmarkSent, undefined);
    const before = requests.length;
    await scope.syncBookmarks();
    assert.equal(requests.length, before);
});

test('bookmark sync needs the permission and splits a large tree into batches', async () => {
    const denied = bookmarkChrome([], false);
    bookmarkScope(denied.chrome, {fetch:async () => assert.fail('no request without permission')});
    assert.match((await denied.command('enable')).error, /Allow access/);
    assert.equal(denied.local.bookmarkSync, undefined);

    const many = [{id:'0', children:[{id:'1', title:'Bookmarks bar', children:Array.from({length:120}, (_, i) =>
        ({id:String(i + 10), title:'Page ' + i, url:'https://example.org/' + i}))}]}];
    const {chrome, command, local} = bookmarkChrome(many);
    const sizes = [];
    const scope = bookmarkScope(chrome, {fetch:async (url, options) => {
        sizes.push(JSON.parse(options.body).items.length);
        return new Response('{}');
    }});
    await command('enable');
    await scope.syncBookmarks();
    assert.deepEqual(sizes, [50,50,20]);
    assert.equal(Object.keys(local.bookmarkSent).length, 120);
});

test('the X import asks only for cookies and the popup explains bookmark sync status', () => {
    const review = fs.readFileSync(require.resolve('../../extension/review.js'), 'utf8');
    assert.match(review, /permissions:\['cookies'\]/);
    assert.doesNotMatch(review, /manifest\.optional_permissions/);
    const chrome = {storage:{onChanged:{addListener(){}}, local:{get:async () => ({})}}};
    const node = () => ({setAttribute(){}, replaceChildren(){}});
    const scope = vm.createContext({chrome, document:{querySelector:node, createElement:node}});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/sync.js'), 'utf8'), scope);
    assert.match(scope.syncSummary(undefined), /Folders become tags/);
    assert.equal(scope.syncSummary({enabled:true, phase:'running', synced:50, total:120}), 'Syncing Chrome bookmarks · 50 of 120');
    assert.equal(scope.syncSummary({enabled:true, phase:'idle', total:120, skipped:2}),
        'Chrome bookmarks synced · 120 links · 2 private or unsupported skipped');
    assert.match(scope.syncSummary({enabled:true, phase:'failed', message:'Sign in.'}), /paused\. Sign in\./);
});

// Reddit saved items: read the signed-in listing, send batches with text.
const savedUrl = 'https://www.reddit.com/user/ann/saved/';
function redditPost(id, extra = {}) {
    return {kind:'t3',data:{id,permalink:'/r/rust/comments/'+id+'/why_rust/',title:'Why Rust '+id,selftext:'Because **safety**.',
        is_self:true,url:'https://www.reddit.com/r/rust/comments/'+id+'/why_rust/',author:'ferris',subreddit:'rust',
        created_utc:1700000000,...extra}};
}
function redditComment(id) {
    return {kind:'t1',data:{id,permalink:'/r/rust/comments/1abc/why_rust/'+id+'/',link_title:'Why Rust',body:'Good point.',
        author:'crab-fan',subreddit:'rust',created_utc:1700000100}};
}
const listing = (children, after = null) => ({kind:'Listing',data:{children,after}});
function redditScope(extra = {}) {
    const scope = vm.createContext({URL,URLSearchParams,TextEncoder,AbortSignal,prepare,redactLinks,...extra});
    vm.runInContext(fs.readFileSync(require.resolve('../../extension/reddit-saved.js'),'utf8'),scope);
    return scope;
}

test('only the signed-in Saved page offers a Reddit import and is never bookmarked itself', async () => {
    assert.equal(redditSaved(savedUrl), 'ann');
    assert.equal(redditSaved('https://old.reddit.com/user/ann-b_1/saved'), 'ann-b_1');
    assert.equal(redditSaved('https://www.reddit.com/u/me/saved/?type=comments'), 'me');
    for (const url of [undefined, 'https://www.reddit.com/user/ann/', 'https://www.reddit.com/user/ann/saved/x',
        'https://www.reddit.com.example/user/ann/saved', 'http://www.reddit.com/user/ann/saved', 'https://www.reddit.com/r/saved/']) {
        assert.equal(redditSaved(url), null);
    }
    assert.equal((await collect(savedUrl, [], 'highlighted')).length, 0);
    assert.equal((await collect('https://www.reddit.com/r/rust/comments/1abc/why_rust/', [])).length, 1);
});

test('Reddit posts, link posts and comments keep text, author, community and date, without removed bodies', () => {
    const {savedPage} = redditScope();
    const page = savedPage(listing([
        redditPost('1abc'),
        redditPost('2def', {is_self:false,selftext:'',url:'https://example.org/article?token=secret'}),
        redditPost('3ghi', {is_self:false,selftext:'',url:'https://example.org/article'}),
        redditPost('4jkl', {selftext:'[removed]',author:'[deleted]'}),
        redditComment('k9xyz'),
        {kind:'t5',data:{id:'sub'}},
        redditPost('5mno', {permalink:'https://evil.example/r/rust/comments/5mno/x/'}),
        redditPost('6pqr', {permalink:'/r/rust/comments/6pqr/x/?session=1'}),
    ], 't3_4jkl'));
    assert.equal(page.next, 't3_4jkl');
    assert.deepEqual([...page.items.keys()], ['t3_1abc','t3_2def','t3_3ghi','t3_4jkl','t1_k9xyz']);
    assert.deepEqual({...page.items.get('t3_1abc')}, {id:'t3_1abc',url:'https://www.reddit.com/r/rust/comments/1abc/why_rust/',
        title:'Why Rust 1abc',content:'Because **safety**.',author:'ferris',subreddit:'rust',published_at:'2023-11-14T22:13:20.000Z'});
    assert.equal(page.items.get('t3_2def').content, '[private link]');
    assert.equal(page.items.get('t3_3ghi').content, 'https://example.org/article');
    assert.equal(page.items.get('t3_4jkl').content, '');
    assert.equal(page.items.get('t3_4jkl').author, undefined);
    const comment = page.items.get('t1_k9xyz');
    assert.equal(comment.url, 'https://www.reddit.com/r/rust/comments/1abc/why_rust/k9xyz/');
    assert.equal(comment.title, 'Comment on: Why Rust');
    assert.equal(comment.content, 'Good point.');
    for (const body of [null, {}, {kind:'Listing',data:{children:null}}, listing([], 'https://evil.example')]) {
        assert.throws(() => savedPage(body), /incomplete saved page/);
    }
});

test('Reddit batches stay under the item and byte limits', () => {
    const {redditBatches} = redditScope();
    const small = Array.from({length:120}, (_, i) => ({id:'t3_'+i,content:'x'}));
    assert.deepEqual(Array.from(redditBatches(small), batch => batch.length), [50,50,20]);
    const large = Array.from({length:10}, (_, i) => ({id:'t3_'+i,content:'é'.repeat(10000)}));
    const batches = redditBatches(large);
    assert.equal(Array.from(batches).flat().length, 10);
    assert.ok(batches.length > 1);
    for (const batch of batches) assert.ok(Buffer.byteLength(JSON.stringify({items:batch})) < 190 * 1024);
});

const redditGrant = {origins:['https://www.reddit.com/*'],permissions:[]};
function redditWorker({session={},pages=[],me,write,thread}={}) {
    const requested = [], batches = [], released = [], alarms = new Set(), threads = [];
    let listener, alarm;
    const runtime = {getURL:name=>'chrome-extension://test/'+name,onMessage:{addListener(fn) { listener=fn; }},
        onStartup:{addListener() {}},onInstalled:{addListener() {}}};
    const storage = data=>({get:async()=>structuredClone(data),set:async changes=>Object.assign(data,structuredClone(changes)),
        remove:async key=>delete data[key]});
    const local = {};
    const chrome = {runtime,storage:{session:storage(session),local:storage(local)},action:{setBadgeText:async()=>{}},
        alarms:{create:async name=>alarms.add(name),clear:async name=>alarms.delete(name),onAlarm:{addListener(fn){alarm=fn;}}},
        permissions:{remove:async value=>released.push(value)},
        // No tab is read and no cookie is requested for Reddit.
        scripting:{executeScript:async()=>{ throw new Error('Unexpected tab read'); }},
        cookies:{get:async()=>{ throw new Error('Unexpected cookie read'); }}};
    const scope = vm.createContext({chrome,URL,URLSearchParams,AbortController,AbortSignal,TextEncoder,Date,
        setTimeout:fn=>setImmediate(fn),clearTimeout,importScripts(){},
        fetch:async (url,options)=>{
            if (url === 'https://savedtrail.com/library/capture/reddit') {
                assert.equal(options.redirect,'manual');
                assert.equal(options.headers['content-type'],'application/json');
                const {items} = JSON.parse(options.body);
                if (write) await write(items);
                batches.push(items);
                return Response.json({saved:items.length,added:items.length,skipped:0});
            }
            const api = new URL(url);
            assert.equal(api.origin,'https://www.reddit.com');
            assert.equal(options.credentials,'include');
            assert.equal(options.redirect,'error');
            assert.equal(options.method,undefined);
            if (api.pathname === '/api/me.json') {
                requested.push('me');
                return Response.json(me ?? {});
            }
            if (api.pathname !== '/user/ann/saved.json') {
                assert.match(api.pathname,/^\/r\/rust\/comments\/\w+\/why_rust\/\.json$/);
                assert.equal(api.searchParams.get('sort'),'top');
                assert.equal(api.searchParams.get('raw_json'),'1');
                threads.push(api.pathname.split('/')[4]);
                const reply = thread ? thread(api.pathname.split('/')[4]) : [listing([]),listing([])];
                return reply instanceof Response ? reply : Response.json(reply);
            }
            assert.equal(api.searchParams.get('limit'),'100');
            assert.equal(api.searchParams.get('raw_json'),'1');
            requested.push(api.searchParams.get('after'));
            const page = pages.shift();
            if (!page) throw new Error('Unexpected request');
            return page instanceof Response ? page : Response.json(page);
        }});
    for (const script of ['worker','model','x-bookmarks','reddit-saved','background']) {
        vm.runInContext(fs.readFileSync(require.resolve('../../extension/'+script+'.js'),'utf8'),scope);
    }
    const command=bookmarks=>new Promise(resolve=>listener({bookmarks},{url:runtime.getURL('review.html')},resolve));
    const done=()=>vm.runInContext('running?.done',scope);
    return {command,done,alarm:()=>alarm({name:'savedtrail-bookmark-import'}),session,local,requested,batches,released,alarms,threads};
}
const startReddit = {action:'start',tabId:1,grant:redditGrant,source:'reddit',user:'ann'};

test('the service worker imports Reddit saved items across pages in listing order without reading a tab or cookie',async()=>{
    const posts = Array.from({length:130},(_,i)=>redditPost('p'+i));
    const w=redditWorker({pages:[listing(posts.slice(0,100),'t3_p99'),listing([...posts.slice(99),redditComment('k1')])]});
    assert.equal((await w.command(startReddit)).ok,true);
    await w.done();
    assert.deepEqual(w.requested,[null,'t3_p99']);
    // Comments are read ten posts at a time, then written and checkpointed.
    assert.deepEqual(w.batches.map(batch=>batch.length),[...Array(13).fill(10),1]);
    assert.equal(w.threads.length,130);
    assert.deepEqual(w.threads.slice(0,2),['p0','p1']);
    const sent = w.batches.flat();
    assert.equal(sent[0].id,'t3_p0');
    assert.equal(sent[130].id,'t1_k1');
    assert.deepEqual(Object.keys(sent[0]).sort(),['author','content','id','published_at','saved_at','subreddit','title','url']);
    // Newest saves come first and keep that order in Library.
    const times = sent.map(item=>Date.parse(item.saved_at));
    assert.ok(times.every((time,i)=>i === 0 || time === times[i-1]-1));
    assert.ok(times[0] <= Date.now());
    assert.deepEqual(w.session.importStatus,{phase:'complete',message:'',confirmed:131,dated:0,pages:2,source:'reddit'});
    assert.equal(w.session.bookmarkJob,undefined);
    assert.deepEqual(w.released,[redditGrant]);
    assert.equal(w.alarms.size,0);
});

test('a Reddit import resumes after a failed write, skips confirmed items and survives worker suspension',async()=>{
    const posts = Array.from({length:60},(_,i)=>redditPost('p'+i));
    let fail = true;
    const first=redditWorker({pages:[listing(posts,'t3_p59')],write:async items=>{
        if (items[0].id === 't3_p50' && fail) throw new Error('offline');
    }});
    await first.command(startReddit);
    await first.done();
    assert.equal(first.session.importStatus.phase,'failed');
    assert.equal(first.session.importStatus.confirmed,50);
    assert.equal(first.session.importStatus.source,'reddit');
    assert.deepEqual(first.released,[redditGrant]);
    fail = false;
    // A new worker has only session storage, not the Reddit tab.
    const second=redditWorker({session:first.session,pages:[listing(posts,'t3_p59'),listing([redditPost('p60')])]});
    assert.equal((await second.command({action:'resume',grant:redditGrant})).ok,true);
    await second.done();
    assert.deepEqual(second.batches.map(batch=>batch.map(item=>item.id)),
        [posts.slice(50).map(post=>'t3_'+post.data.id),['t3_p60']]);
    assert.equal(second.session.importStatus.phase,'complete');
    assert.equal(second.session.importStatus.confirmed,61);

    const suspended=redditWorker({session:{bookmarkJob:{source:'reddit',user:'ann',started:Date.now(),cursor:'t3_p59',
        cursors:['t3_p59'],ids:['t3_p0'],dated:0,pages:1},importStatus:{phase:'running'}},pages:[listing([redditPost('p61')])]});
    await suspended.alarm();
    await suspended.done();
    assert.deepEqual(suspended.requested,['t3_p59']);
    assert.equal(suspended.session.importStatus.confirmed,2);
});

test('Reddit sign-in problems, rate limits and repeated pages stop without finishing',async()=>{
    for (const [page,message] of [
        [new Response('',{status:403}),/Reddit sign-in/],
        [new Response('',{status:429}),/rate limit/],
        [Response.json({error:404}),/incomplete saved page/],
    ]) {
        const w=redditWorker({pages:[page]});
        await w.command(startReddit);
        await w.done();
        assert.equal(w.session.importStatus.phase,'failed');
        assert.match(w.session.importStatus.message,message);
        assert.equal(w.batches.length,0);
    }
    const loop=redditWorker({pages:[listing([redditPost('a')],'t3_a'),listing([redditPost('b')],'t3_a')]});
    await loop.command(startReddit);
    await loop.done();
    assert.match(loop.session.importStatus.message,/repeated a page/);
    // Without a name in the address, ask Reddit who is signed in.
    const anonymous=redditWorker({me:{}});
    await anonymous.command({...startReddit,user:'me'});
    await anonymous.done();
    assert.deepEqual(anonymous.requested,['me']);
    assert.deepEqual(anonymous.session.importStatus,
        {phase:'error',message:'Sign in to Reddit, then start the import.',confirmed:0,dated:0,pages:0,source:'reddit'});
    const named=redditWorker({me:{data:{name:'ann'}},pages:[listing([])]});
    await named.command({...startReddit,user:undefined});
    await named.done();
    assert.deepEqual(named.requested,['me',null]);
    assert.equal(named.session.importStatus.phase,'complete');
});

test('the popup on the Reddit Saved page asks only for reddit.com and ignores an earlier X result',async()=>{
    const buttons = [], messages = [], requests = [];
    const element = () => ({append(){},setAttribute(){},replaceChildren(){buttons.length=0;},style:{}});
    const main=element(), footer=element();
    const info = [];
    const document={querySelector:name=>name==='main'?main:footer,
        createElement(tag){
            const node=element();
            if (tag==='button') buttons.push(node);
            if (tag==='p') info.push(node);
            return node;
        }};
    const manifest=require('../../extension/manifest.json');
    const chrome={
        tabs:{query:async()=>[{id:7,url:savedUrl}]},
        action:{getBadgeText:async()=>'',setBadgeText:async()=>{}},
        runtime:{getManifest:()=>manifest,sendMessage:async msg=>{messages.push(msg);return {ok:true};}},
        permissions:{getAll:async()=>({origins:[],permissions:[]}),request:async value=>{requests.push(value);return true;}},
        storage:{session:{get:async()=>({importStatus:{phase:'complete',confirmed:9,dated:9,message:''}})},
            onChanged:{addListener(){}}}
    };
    const context=vm.createContext({chrome,document,redditSaved,capture:async()=>[]});
    await vm.runInContext(fs.readFileSync(require.resolve('../../extension/review.js'),'utf8'),context);
    await new Promise(resolve=>setImmediate(resolve));
    assert.match(info[0].textContent,/Reddit saved posts with their top comments/);
    assert.match(footer.textContent,/never reads Reddit cookies/);
    assert.deepEqual(buttons.map(b=>b.textContent),['Start background import']);
    await buttons[0].onclick();
    assert.deepEqual(JSON.parse(JSON.stringify(requests)),[{permissions:[],origins:['https://www.reddit.com/*']}]);
    assert.deepEqual(JSON.parse(JSON.stringify(messages[0].bookmarks)),
        {action:'start',tabId:7,grant:{origins:['https://www.reddit.com/*'],permissions:[]},source:'reddit',user:'ann'});
});

function redditReply(author, body, score, replies = [], extra = {}) {
    return {kind:'t1',data:{author,body,score,replies:replies.length ? listing(replies) : '',...extra}};
}
const redditThread = comments => [listing([redditPost('1abc')]),listing(comments)];

test('Reddit comments keep order, authors, scores and quoted replies, and stop before the text limit', () => {
    const {redditComments} = redditScope();
    const thread = redditThread([
        redditReply('AutoModerator','Rules reminder',1,[],{stickied:true}),
        redditReply('alice','Ownership\nmatters.',120,[
            redditReply('bob','Agreed, see https://example.org/a?token=secret',1,[redditReply('carol','Deep',3)]),
            {kind:'more',data:{count:40}},
        ]),
        redditReply('[deleted]','[removed]',5,[redditReply('dave','Orphaned reply',2)]),
        redditReply('erin','Second thread',-4),
    ]);
    assert.equal(redditComments(thread, 5000), [
        '**u/alice** · 120 points\n\nOwnership\nmatters.',
        '> **u/bob** · 1 point\n>\n> Agreed, see [private link]',
        '> > **u/carol** · 3 points\n> >\n> > Deep',
        '**u/dave** · 2 points\n\nOrphaned reply',
        '**u/erin** · -4 points\n\nSecond thread',
    ].join('\n\n'));
    assert.equal(redditComments(thread, 60), '**u/alice** · 120 points\n\nOwnership\nmatters.');
    assert.equal(redditComments(thread, 10), '');
    for (const body of [null, {}, [listing([])], [listing([]),{kind:'t3'}], {error:403}]) assert.equal(redditComments(body, 5000), '');
});

test('saved posts gain their comments, saved comments are left alone and an unreadable thread is skipped',async()=>{
    const posts = [redditPost('a1'),redditPost('b2'),redditComment('k1'),redditPost('c3',{selftext:'x'.repeat(10000)})];
    const w=redditWorker({pages:[listing(posts)],thread:id=>id === 'b2' ? new Response('',{status:403}) :
        redditThread([redditReply('alice','y'.repeat(1900),7),redditReply('bob','Short',2)])});
    await w.command(startReddit);
    await w.done();
    assert.deepEqual(w.threads,['a1','b2','c3']);
    const [a,b,k,c] = w.batches.flat();
    assert.equal(a.content,'Because **safety**.\n\n## Comments\n\n**u/alice** · 7 points\n\n'+'y'.repeat(1900)+'\n\n**u/bob** · 2 points\n\nShort');
    assert.equal(b.content,'Because **safety**.');
    assert.equal(k.content,'Good point.');
    assert.ok(c.content.endsWith('**u/bob** · 2 points\n\nShort'));
    assert.ok([...c.content].length <= 20000);
    assert.equal(a.thread,undefined);
    assert.equal(w.session.importStatus.phase,'complete');

    const limited=redditWorker({pages:[listing([redditPost('a1')])],thread:()=>new Response('',{status:429})});
    await limited.command(startReddit);
    await limited.done();
    assert.equal(limited.session.importStatus.phase,'failed');
    assert.match(limited.session.importStatus.message,/rate limit/);
    assert.equal(limited.batches.length,0);
});
