const {readFileSync} = require('node:fs');
const {setTimeout: wait} = require('node:timers/promises');
const {version} = require('../extension/manifest.json');

const {refresh} = require('./chrome-oauth.cjs');
const store = 'https://chromewebstore.googleapis.com';
const extension = 'gnijbfgbelkppajeeemjecmpcjmknoid';

// Chrome compares up to four integer components, treating missing ones as zero.
function comparable(value) {
  if (!/^\d+(\.\d+){0,3}$/.test(value)) throw Error('Invalid Chrome version');
  return value.split('.').map(part => part.padStart(5, '0')).join('').padEnd(20, '0');
}

function storeClient(publisher, token, request = fetch) {
  if (!publisher || !token) throw Error('Missing Chrome Web Store credentials');
  const item = '/v2/publishers/' + encodeURIComponent(publisher) + '/items/' + extension;
  return async function call(action, body) {
    const headers = {Authorization: 'Bearer ' + token};
    if (body) headers['Content-Type'] = action === 'upload' ? 'application/zip' : 'application/json';
    const url = store + (action === 'upload' ? '/upload' : '') + item + ':' + action;
    const response = await request(url, {
      method: body ? 'POST' : 'GET', headers, body, redirect: 'error', signal: AbortSignal.timeout(30000),
    });
    if (!response.ok) throw Error('Chrome Web Store ' + action + ' failed (HTTP ' + response.status + ')');
    return response.json().catch(() => { throw Error('Invalid Chrome Web Store response'); });
  };
}

async function submit(publisher, token, zip, request = fetch, sleep = wait) {
  const call = storeClient(publisher, token, request);
  const status = await call('fetchStatus');
  const live = status.publishedItemRevisionStatus;
  const submitted = status.submittedItemRevisionStatus;
  if (status.warned || status.takenDown || !live?.distributionChannels?.length) {
    throw Error('Check the existing listing in the Chrome Web Store dashboard');
  }
  if (live.distributionChannels.some(c => comparable(c.crxVersion) >= comparable(version))) {
    return 'Already published this version or newer';
  }
  if (submitted) {
    const same = submitted.distributionChannels?.some(c => c.crxVersion === version);
    if (same && ['PENDING_REVIEW', 'STAGED'].includes(submitted.state)) return 'Already submitted';
    if (same || !['REJECTED', 'CANCELLED'].includes(submitted.state)) {
      throw Error('Check the existing submission in the Chrome Web Store dashboard');
    }
  }
  if (status.lastAsyncUploadState === 'IN_PROGRESS') throw Error('Another upload is in progress');
  const upload = await call('upload', zip);
  if (upload.crxVersion && upload.crxVersion !== version) throw Error('Unexpected uploaded version');
  let state = upload.uploadState;
  for (let i = 0; state === 'IN_PROGRESS' && i < 24; i++) {
    await sleep(5000);
    state = (await call('fetchStatus')).lastAsyncUploadState;
  }
  if (state !== 'SUCCEEDED') throw Error('Chrome upload did not finish successfully');
  const result = await call('publish', '{}');
  if (!['PENDING_REVIEW', 'PUBLISHED', 'STAGED'].includes(result.state)) {
    throw Error('Check submission status in the Chrome Web Store dashboard');
  }
  return result.state;
}

module.exports = submit;
module.exports.storeClient = storeClient;
if (require.main === module) {
  const zip = readFileSync('savedtrail-' + version + '.zip');
  refresh(process.env)
    .then(token => submit(process.env.CWS_PUBLISHER_ID, token, zip))
    .then(status => console.log('Chrome', version, status))
    .catch(error => { console.error(error.message); process.exitCode = 1; });
}
