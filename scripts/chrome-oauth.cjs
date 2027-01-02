// Google credentials stay in this process. Never include a response body in CI logs.
const scope = 'https://www.googleapis.com/auth/chromewebstore';

async function exchange(fields, request = fetch) {
  const response = await request('https://oauth2.googleapis.com/token', {
    method: 'POST', body: new URLSearchParams(fields),
    redirect: 'error', signal: AbortSignal.timeout(15000),
  });
  if (!response.ok) throw Error('Google OAuth failed (HTTP ' + response.status + '). Check the Chrome credentials.');
  const result = await response.json().catch(() => null);
  if (!result?.access_token || (result.scope && result.scope !== scope)) {
    throw Error('Expected Google access for the Chrome Web Store only');
  }
  return result;
}

async function refresh({CWS_CLIENT_ID, CWS_CLIENT_SECRET, CWS_REFRESH_TOKEN}, request = fetch) {
  if (!CWS_CLIENT_ID || !CWS_CLIENT_SECRET || !CWS_REFRESH_TOKEN) {
    throw Error('Missing Chrome OAuth secrets. See extension/README.md.');
  }
  const result = await exchange({
    grant_type: 'refresh_token', client_id: CWS_CLIENT_ID,
    client_secret: CWS_CLIENT_SECRET, refresh_token: CWS_REFRESH_TOKEN,
  }, request);
  return result.access_token;
}

module.exports = {scope, exchange, refresh};
