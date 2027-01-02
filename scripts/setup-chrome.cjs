// Run locally once per OAuth grant. The browser sends the code to a temporary
// loopback listener. Only gh receives the credentials, over stdin.
const {execFileSync, spawn} = require('node:child_process');
const {randomBytes, createHash} = require('node:crypto');
const {readFileSync} = require('node:fs');
const {createServer} = require('node:http');
const {scope, exchange, refresh} = require('./chrome-oauth.cjs');
const {storeClient} = require('./publish-chrome.cjs');

const target = ['--repo', 'LVTD-LLC/savedtrail', '--env', 'chrome-web-store'];

function authorize(clientId, open) {
  const state = randomBytes(32).toString('base64url');
  const verifier = randomBytes(32).toString('base64url');
  return new Promise((resolve, reject) => {
    let redirect;
    const server = createServer((req, res) => {
      res.setHeader('Cache-Control', 'no-store');
      res.setHeader('Referrer-Policy', 'no-referrer');
      res.setHeader('Connection', 'close');
      const url = URL.parse(req.url, redirect);
      if (!url || req.method !== 'GET' || req.headers.host !== redirect.host || url.origin !== redirect.origin ||
          url.pathname !== '/' || url.searchParams.get('state') !== state) {
        res.writeHead(400).end('Invalid callback.');
        return;
      }
      const code = url.searchParams.get('code');
      res.end(code ? 'Google sign-in complete. Check the terminal for the result.' : 'Access cancelled.');
      server.close();
      if (!code) return reject(Error('Google authorization cancelled'));
      resolve({code, code_verifier: verifier, redirect_uri: redirect.href});
    });
    const timer = setTimeout(() => {
      server.close();
      reject(Error('Sign-in timed out. Run setup again.'));
    }, 300000);
    server.on('close', () => clearTimeout(timer));
    server.on('error', error => { clearTimeout(timer); reject(error); });
    server.listen(0, '127.0.0.1', () => {
      redirect = new URL('http://127.0.0.1:' + server.address().port);
      const params = new URLSearchParams({
        client_id: clientId, scope, state, response_type: 'code', access_type: 'offline',
        prompt: 'select_account consent', redirect_uri: redirect.href, code_challenge_method: 'S256',
        code_challenge: createHash('sha256').update(verifier).digest('base64url'),
      });
      Promise.resolve().then(() => open('https://accounts.google.com/o/oauth2/v2/auth?' + params))
        .catch(() => {
          server.close();
          reject(Error('Could not open your browser. Run setup on your desktop.'));
        });
    });
  });
}

async function configure(client, grant, publisher, save, request = fetch) {
  const {client_id, client_secret} = client;
  const tokens = await exchange({grant_type: 'authorization_code', client_id, client_secret, ...grant}, request);
  if (!tokens.refresh_token) throw Error('Google did not issue a refresh token. Check offline access.');
  const secrets = {CWS_CLIENT_ID: client_id, CWS_CLIENT_SECRET: client_secret, CWS_REFRESH_TOKEN: tokens.refresh_token};
  const token = await refresh(secrets, request);
  const status = await storeClient(publisher, token, request)('fetchStatus');
  if (!status.publishedItemRevisionStatus) throw Error('Cannot confirm the published SavedTrail listing.');
  for (const [name, value] of Object.entries(secrets)) save(name, value);
}

async function readLine() {
  const input = require('node:readline').createInterface({input:process.stdin, terminal:false});
  for await (const line of input) return line;
}

async function main() {
  if (process.argv.length !== 3) throw Error('Pass one Desktop app JSON file as the argument.');
  let client;
  try {
    const data = process.argv[2] === '-' ? await readLine() : readFileSync(process.argv[2], 'utf8');
    client = JSON.parse(data).installed;
  } catch { /* Do not print JSON parse errors containing credentials. */ }
  if (!client?.client_id || !client.client_secret) throw Error('Download the Desktop app JSON from Google.');
  const publisher = execFileSync('gh', ['variable', 'get', 'CWS_PUBLISHER_ID', ...target], {encoding:'utf8'}).trim();
  if (!publisher) throw Error('Set the publisher ID in the GitHub environment first.');
  console.log('Use a Google account that can publish SavedTrail. This step will only read the listing.');
  const grant = await authorize(client.client_id, url => new Promise((resolve, reject) => {
    const opener = spawn(process.platform === 'darwin' ? 'open' : 'xdg-open', [url], {stdio:'ignore'});
    opener.once('error', reject);
    opener.once('exit', status => status === 0 ? resolve() : reject());
    opener.unref();
  }));
  await configure(client, grant, publisher, (name, value) => {
    execFileSync('gh', ['secret', 'set', name, ...target], {input: value, stdio:['pipe','ignore','ignore']});
  });
  console.log('Verified the refresh token and SavedTrail listing. Saved three GitHub secrets.');
}

module.exports = {authorize, configure};
if (require.main === module) main().catch(error => {
  console.error(error.message);
  process.exitCode = 1;
});
