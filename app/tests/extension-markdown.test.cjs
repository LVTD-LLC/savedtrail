const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const os = require('node:os');
const path = require('node:path');
const vm = require('node:vm');
const {spawnSync} = require('node:child_process');

const script = file => fs.readFileSync(require.resolve('../../extension/' + file), 'utf8');

test('capture sends Markdown separately from the highlight and survives a failed conversion or injection', async () => {
    const url = 'https://example.org/post';
    const tab = {id:123, title:'Example', url};
    let injected;
    const chrome = {scripting:{executeScript:async ({files}) => {
        injected = vm.createContext({location:new URL(url), document:{title:tab.title},
            window:{getSelection:()=> 'quote'}, URL});
        let result;
        for (const file of files) result = vm.runInContext(script(file), injected);
        return [{result}];
    }}};
    const popup = vm.createContext({chrome, URL, TextEncoder});
    vm.runInContext(script('model.js'), popup);
    vm.runInContext(script('capture.js'), popup);
    const [item] = await popup.capture(tab);
    assert.equal(typeof injected.pageMarkdown, 'function');
    assert.deepEqual({...item}, {url,title:tab.title,context:'quote'});
    injected.pageMarkdown = () => '# Title\n\nFull **page**';
    const result = vm.runInContext(script('read.js'), injected);
    chrome.scripting.executeScript = async () => [{result}];
    const [page] = await popup.capture(tab);
    assert.deepEqual({...page}, {...item, content:'# Title\n\nFull **page**'});
    chrome.scripting.executeScript = async () => { throw new Error('Restricted'); };
    const [link] = await popup.capture(tab);
    assert.deepEqual({...link}, {url,title:tab.title,context:''});
    await assert.rejects(popup.capture({url:'chrome://settings/'}));
});

test('private URLs stay out of the bookmark address, title and selection', () => {
    const {prepare} = require('../../extension/model.js');
    for (const suffix of ['?auth=private','#access_token=private','?X-Amz-Signature=private','?api_key=private']) {
        assert.throws(()=>prepare({url:'https://example.org/'+suffix}), /private/);
    }
    const text = 'Read https://example.org/hide?id=3&auth=private';
    const result = prepare({url:'https://example.org/?id=3',title:text,context:text});
    assert.equal(result.title,'Read [private link]');
    assert.equal(result.context,'Read [private link]');
});

test('X and Twitter skip page conversion even on ordinary profile pages', () => {
    for (const host of ['x.com', 'mobile.twitter.com']) {
        let converted = false;
        const scope = vm.createContext({location:new URL('https://' + host + '/example'),
            document:{title:'Profile'}, window:{getSelection:()=>null}, URL,
            pageMarkdown:()=>{converted=true;return 'Feed';}});
        vm.runInContext(script('model.js'), scope);
        const result = vm.runInContext(script('read.js'), scope);
        assert.equal(converted, false);
        assert.equal(result.content, '');
    }
});

test('worker submits Markdown once and retries a rejected large form as a link', async () => {
    const chrome = {runtime:{onMessage:{addListener(){}}}};
    const requests = [];
    const scope = vm.createContext({chrome, importScripts(){}, URLSearchParams, AbortSignal,
        fetch:async (url, opts) => {
            requests.push({url, fields:Object.fromEntries(opts.body)});
            return requests.length === 2 ? new Response(null,{status:413}) : Response.json({title:'Mine',context:'quote'});
        }});
    vm.runInContext(script('worker.js'),scope);
    const link = {url:'https://example.org/',title:'Example',context:'quote'};
    const fields = {...link,content:'# A & B\n\n[source](https://example.org/a?x=1&y=2)'};
    const url = 'https://savedtrail.com/library/capture';
    assert.equal((await scope.submit(fields)).contentSkipped, undefined);
    assert.equal((await scope.submit(fields)).contentSkipped, true);
    const capture = {url:url+'/content',fields:{...fields,page_markdown:'true'}};
    assert.deepEqual(requests,[capture,capture,{url,fields:link}]);
});

test('editing a note never resubmits the page text', async () => {
    const item = {url:'https://example.org/',title:'Example',context:'',content:'# Title'};
    const messages = [], fields = {};
    const document = {
        querySelector:()=>({append(){}}),
        createElement:tag=>fields[tag]={append(){}}
    };
    const chrome = {
        tabs:{query:async()=>[{}]}, storage:{session:{get:async()=>({})}},
        runtime:{sendMessage:async msg=>{messages.push(msg);return {saved:[item]};}}
    };
    const scope = vm.createContext({chrome,document,TextEncoder,crypto,capture:async()=>[item]});
    await vm.runInContext(script('review.js'),scope);
    fields.textarea.value = 'My note';
    await fields.section.oninput({target:fields.textarea});
    assert.equal(messages[0].items[0].content,'# Title');
    assert.equal(messages[1].items[0].edit_context,'My note');
    assert.equal('content' in messages[1].items[0],false);
});

test('Chromium extracts readable Markdown from the rendered page, with no form values or hidden content', t => {
    const browser = ['google-chrome','chromium'].find(name => spawnSync(name,['--version']).status === 0);
    if (!browser) return t.skip('Chromium or Chrome required for DOM test');
    const dir = fs.mkdtempSync(path.join(os.tmpdir(),'savedtrail-markdown-'));
    t.after(()=>fs.rmSync(dir,{recursive:true,force:true}));
    const file = path.join(dir,'page.html');
    fs.writeFileSync(file, `<!doctype html><meta charset="utf-8"><base href="https://example.org/a/">
        <style>.private {display:none}</style>
        <main>Other stories<article><header><h1>Field notes</h1></header>
        <p>Read <strong>this</strong> <em>now</em>. <a href="../one(2)">Source</a></p>
        <nav>Menu</nav><aside>Ads</aside><footer>Footer</footer>
        <span class="private">Private</span><p hidden>Hidden</p><p aria-hidden="true">Hidden</p>
        <form>Accounts<input value="secret"></form><textarea>Draft</textarea>
        <div contenteditable>Draft</div><button>Share</button>
        <p><a href="javascript:void(0)">Plain</a> <a href="https://a:b@example.org/">label</a></p>
        <ol start="3"><li>Three</li><li>Four<ul><li>Nested</li></ul></li></ol>
        <blockquote>Quoted<br>line</blockquote>
        <pre><code>let a = 1;\n  a++;</code></pre>
        <table><tr><th>One</th><th>Two</th></tr><tr><td>1</td><td>2</td></tr></table>
        </article></main>
        <script>
        ${script('model.js')}
        ${script('markdown.js')}
        document.querySelector('article').insertAdjacentHTML('beforeend','<p>Loaded later</p>');
        const article = pageMarkdown();
        document.body.innerHTML = '<header>Menu</header><div>Fallback text</div>';
        const fallback = pageMarkdown();
        document.body.innerHTML = '<main><article>One</article><article>Two</article></main>';
        const feed = pageMarkdown();
        document.body.innerHTML = '<div hidden><article>Secret</article></div>';
        const hidden = pageMarkdown();
        function sample(url, html) {
            document.body.innerHTML = html;
            document.querySelector('base').href = url;
            return pageMarkdown(new URL(url));
        }
        const layout = sample('https://example.org/blog', '<table><tr><td><table><tr><td>First<br><br>Second <a href="#n">1</a></td></tr></table></td></tr></table>');
        const wiki = sample('https://en.wikipedia.org/wiki/Test', '<main>Languages<div class="mw-parser-output"><table class="infobox"><tr><td>Author</td></tr></table><p>Lead<sup class="reference">1</sup></p><h2>History<span class="mw-editsection">edit</span></h2></div></main>');
        const paper = sample('https://arxiv.org/abs/1', '<main>Subject<div id="abs"><h1>Title</h1><div class="authors"><a href="/search">Jane</a></div><blockquote class="abstract"><span class="descriptor">Abstract:</span>Findings</blockquote></div>Tools</main>');
        const thread = sample('https://news.ycombinator.com/item?id=9', '<div class="fatitem">menu<div class="toptext">Question</div></div><div class="comment-tree"><div class="comtr"><span class="comhead"><a href="user?id=ada">ada</a></span><a href="/hide?auth=private">hide</a><div class="commtext">Answer</div></div></div>');
        const links = sample('https://example.org/', '<p><a href="/account?%61uth=private">Profile</a> <a href="/out?next=%2Fhide%3Fauth%3Dprivate">Hide</a> <a href="/logout">Logout</a> <a href="/doc?id=5">Paper</a> <img src="/image?sig=private" alt="View"> https://example.org/?TOKEN=private</p>');
        const figures = sample('https://example.org/post', '<figure><a href="/plot.webp"><img src="/plot.webp" width="3082" height="2507" alt="Mistral diagram"></a><figcaption>Figure 1</figcaption></figure><p><img data-src="chart.png" loading="lazy" alt="Chart"></p><img src="/beacon.png" width="1" height="1"><img src="https://tracker.example/track.jpg"><img src="/secret.png?sig=private"><img src="data:image/svg+xml,bad">');
        const clipped = sample('https://example.org/', '<p>'+'x'.repeat(9800)+'</p><p><a href="/'+'a'.repeat(500)+'">Long link</a></p>');
        document.body.textContent = '\\0' + '🌍'.repeat(10001);
        const long = pageMarkdown();
        document.body.textContent = encodeURIComponent(JSON.stringify({article,fallback,feed,hidden,layout,wiki,paper,thread,links,figures,clipped,
            length:[...long].length, intact:long === '🌍'.repeat(10000)}));
        </script>`);
    // Ubuntu's hosted runners restrict unprivileged user namespaces. Only
    // use this flag for the isolated local fixture on a disposable runner.
    const hosted = process.env.RUNNER_ENVIRONMENT === 'github-hosted' && process.env.RUNNER_OS === 'Linux';
    const run = spawnSync(browser,[...(hosted ? ['--no-sandbox'] : []),'--headless','--disable-background-networking','--disable-gpu',
        '--no-first-run','--user-data-dir='+path.join(dir,'profile'),'--dump-dom','file://'+file],
        {encoding:'utf8',timeout:15000,env:{...process.env,XDG_CONFIG_HOME:dir}});
    assert.equal(run.status,0,run.stderr);
    const result = JSON.parse(decodeURIComponent(run.stdout.match(/<body>([^<]+)/)[1]));
    assert.equal(result.article, [
        '# Field notes', 'Read **this** *now*. [Source](https://example.org/one%282%29)',
        'Plain label', '3. Three\n4. Four\n\n   - Nested', '> Quoted  \n> line', '```\nlet a = 1;\n  a++;\n```',
        '| One | Two |\n| --- | --- |\n| 1 | 2 |', 'Loaded later'
    ].join('\n\n'));
    assert.equal(result.fallback,'Fallback text');
    assert.equal(result.feed,'One\n\nTwo');
    assert.equal(result.hidden,'');
    assert.equal(result.layout,'First\n\nSecond 1');
    assert.equal(result.wiki,'Lead\n\n## History');
    assert.equal(result.paper,'Jane\n\n## Abstract\n\nFindings');
    assert.equal(result.thread,'Question\n\n---\n\n**[ada](https://news.ycombinator.com/user?id=ada)**  \nAnswer');
    assert.equal(result.links,'Profile Hide Logout [Paper](https://example.org/doc?id=5) View \\[private link\\]');
    assert.equal(result.figures,'[![Mistral diagram](https://example.org/plot.webp)](https://example.org/plot.webp)\n\nFigure 1\n\n![Chart](https://example.org/chart.png)');
    assert.equal(result.clipped,'x'.repeat(9800)+'\n\n…');
    assert.equal(result.length,10000);
    assert.ok(result.intact);
});
