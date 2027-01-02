const {test} = require('node:test');
const assert = require('node:assert/strict');
const submit = require('../../scripts/publish-chrome.cjs');
const {version} = require('../../extension/manifest.json');

function revision(crxVersion, state = 'PUBLISHED') {
  return {state, distributionChannels: [{crxVersion}]};
}
const current = {publishedItemRevisionStatus: revision('0.1.9')};
const zip = Buffer.from('fake ZIP');
function release(...responses) {
  const calls = [];
  const result = submit('publisher', 'fake', zip, async (url, options) => {
    calls.push({url, ...options});
    assert.equal(options.headers.Authorization, 'Bearer fake');
    assert.equal(options.redirect, 'error');
    return Response.json(responses.shift());
  }, async () => {});
  return {result, calls};
}

test('published and pending versions do not change the listing', async () => {
  for (const status of [
    {publishedItemRevisionStatus: revision(version)},
    {publishedItemRevisionStatus: revision('65535.0')},
    {...current, submittedItemRevisionStatus: revision(version, 'PENDING_REVIEW')},
  ]) {
    const {result, calls} = release(status);
    assert.match(await result, /Already/);
    assert.equal(calls.length, 1);
    assert.equal(calls[0].method, 'GET');
  }
});

test('a new Chrome version uploads the ZIP and requests standard review after processing', async () => {
  const {result, calls} = release(current, {uploadState: 'IN_PROGRESS'},
    {lastAsyncUploadState: 'SUCCEEDED'}, {state: 'PENDING_REVIEW'});
  assert.equal(await result, 'PENDING_REVIEW');
  const item = '/v2/publishers/publisher/items/gnijbfgbelkppajeeemjecmpcjmknoid';
  assert.deepEqual(calls.map(c => new URL(c.url).pathname), [
    item + ':fetchStatus', '/upload' + item + ':upload', item + ':fetchStatus', item + ':publish',
  ]);
  assert.equal(calls[1].body, zip);
  assert.equal(calls[1].headers['Content-Type'], 'application/zip');
  assert.equal(calls[3].body, '{}');
});

test('conflicting submissions and failed or mismatched uploads never publish', async () => {
  for (const responses of [
    [{...current, submittedItemRevisionStatus: revision('0.1.10', 'STAGED')}],
    [{...current, submittedItemRevisionStatus: revision(version, 'REJECTED')}],
    [current, {uploadState: 'FAILED'}],
    [current, {uploadState: 'SUCCEEDED', crxVersion: '0.1.1'}],
  ]) {
    const {result, calls} = release(...responses);
    await assert.rejects(result, /dashboard|upload/i);
    assert.ok(!calls.some(c => c.url.endsWith(':publish')));
  }
});

const {createHash} = require('node:crypto');
const {authorize, configure} = require('../../scripts/setup-chrome.cjs');
const {refresh, scope} = require('../../scripts/chrome-oauth.cjs');

test('local Chrome setup uses a loopback callback, one state and PKCE', async () => {
  let opened;
  const url = new Promise(resolve => { opened = resolve; });
  const result = authorize('client', opened);
  const auth = new URL(await url);
  assert.equal(auth.origin, 'https://accounts.google.com');
  const params = auth.searchParams;
  assert.equal(params.get('scope'), 'https://www.googleapis.com/auth/chromewebstore');
  assert.equal(params.get('access_type'), 'offline');
  assert.equal(params.get('code_challenge_method'), 'S256');
  const callback = new URL(params.get('redirect_uri'));
  assert.equal(callback.hostname, '127.0.0.1');
  callback.searchParams.set('code', 'fake-code');
  assert.equal((await fetch(callback)).status, 400);
  callback.searchParams.set('state', params.get('state'));
  assert.equal((await fetch(callback)).status, 200);
  const grant = await result;
  assert.equal(grant.code, 'fake-code');
  assert.equal(grant.redirect_uri, params.get('redirect_uri'));
  assert.equal(createHash('sha256').update(grant.code_verifier).digest('base64url'), params.get('code_challenge'));
});

test('setup verifies the refreshed token against SavedTrail before saving GitHub secrets', async () => {
  const saved = {};
  const calls = [];
  const client = {client_id:'client', client_secret:'secret'};
  const grant = {code:'fake-code', code_verifier:'verifier', redirect_uri:'http://127.0.0.1:1234/'};
  const save = (name, value) => { saved[name] = value; };
  async function request(url, options) {
    assert.deepEqual(saved, {});
    assert.equal(options.redirect, 'error');
    calls.push(url);
    if (url === 'https://oauth2.googleapis.com/token') {
      const fields = Object.fromEntries(options.body);
      if (fields.grant_type === 'authorization_code') {
        assert.deepEqual(fields, {grant_type:'authorization_code', ...client, ...grant});
        return Response.json({access_token:'first', refresh_token:'refresh', scope});
      }
      assert.deepEqual(fields, {grant_type:'refresh_token', ...client, refresh_token:'refresh'});
      return Response.json({access_token:'second', scope});
    }
    assert.equal(options.method, 'GET');
    assert.equal(options.headers.Authorization, 'Bearer second');
    assert.equal(url, 'https://chromewebstore.googleapis.com/v2/publishers/publisher/items/gnijbfgbelkppajeeemjecmpcjmknoid:fetchStatus');
    return Response.json(current);
  }
  await assert.rejects(configure(client, grant, 'publisher', save, async () => Response.json({access_token:'first'})), /refresh token/);
  await assert.rejects(configure(client, grant, 'publisher', save, (url, opts) =>
    opts.method === 'GET' ? new Response('private response', {status:403}) : request(url, opts)), /HTTP 403/);
  assert.deepEqual(saved, {});
  calls.length = 0;
  await configure(client, grant, 'publisher', save, request);
  assert.equal(calls.length, 3);
  assert.deepEqual(saved, {CWS_CLIENT_ID:'client', CWS_CLIENT_SECRET:'secret', CWS_REFRESH_TOKEN:'refresh'});
});

test('OAuth fails closed on incomplete secrets, unrelated scopes or malformed responses', async () => {
  const env = {CWS_CLIENT_ID:'client', CWS_CLIENT_SECRET:'secret', CWS_REFRESH_TOKEN:'refresh'};
  await assert.rejects(refresh({}, assert.fail), /Missing Chrome/);
  for (const response of [new Response('private token', {status:400}), new Response('private token'),
    Response.json({access_token:'private token',scope:scope + ' another'})]) {
    await assert.rejects(refresh(env, async () => response), error => {
      assert.doesNotMatch(error.message, /private token/);
      return true;
    });
  }
});
