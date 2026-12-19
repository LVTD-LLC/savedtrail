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
