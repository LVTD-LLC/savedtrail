# SavedTrail for Chrome (unpacked beta)

Sign in at https://savedtrail.com/library. In desktop Chrome, open
`chrome://extensions`, enable Developer mode, click **Load unpacked** and
select the directory containing manifest.json. Pin the extension. No build,
developer account, API key or X password required.

- On an HTTP(S) page click SavedTrail or use Alt+Shift+S (Option+Shift+S on Mac) to save immediately. Remap at `chrome://extensions/shortcuts`. Highlight a passage
  first to include it as context. Chrome restricts injection on some sites.
- On an X post the extension saves its permalink and ID, even when the text is collapsed.
- To backfill all bookmarks, sign in to X, open
  [History → Bookmarks](https://x.com/i/history) and clear any text selection.
  Click SavedTrail, choose **Start background import** and approve temporary
  access. Once the popup shows **Importing X bookmarks**, you can close the
  page and popup. The extension service worker fetches the bookmark timeline
  directly. It never opens a helper tab or scrolls a page. Keep Chrome running
  and stay signed in to the same X and SavedTrail accounts.
- Open SavedTrail from any tab to check progress, **Pause**, **Resume** or
  **Stop**. If the import is interrupted, fix the sign-in or connection issue
  and resume. Wait before retrying a rate limit. Stop discards the checkpoint
  and keeps saved bookmarks. Use **Save this page** for an ordinary capture
  while the progress panel is open.
- Progress counts confirmed links, including existing library entries. Each
  page must finish saving before the worker requests the next. If Chrome
  suspends the worker, a periodic alarm can resume from its last checkpoint.
  Restarting Chrome or reloading the extension clears the checkpoint. Repeating
  a backfill is safe for existing URLs. X can change its web client. If the
  extension cannot identify the feed, stop and reload History before retrying.
- To save specific posts, highlight text across up to 20 bookmarks and
  invoke SavedTrail. The selection identifies the posts and stays in Chrome.
- Chrome sends the post ID, URL and available dates. Once the links are saved,
  the server continues processing even after Chrome closes. SavedTrail sends
  each numeric ID to FxTwitter for public text, author, date, attachment links
  and available image descriptions and X articles. Only successfully parsed
  posts appear in Library. Photos load inline through SavedTrail on demand;
  media files are not archived or OCRed. Run another import to
  retry unavailable posts or fill in older partial captures.
- During background imports, SavedTrail estimates the bookmark time from X’s
  timeline ordering when possible. It rejects dates before the post was
  published or in the future. New bookmarks without a usable date get the
  import time. Re-imports keep the earliest date and preserve your notes.
- For ordinary saves, the popup shows the saved title and context.
  Titles are clipped to 500 UTF-8 bytes, context to 4,000 characters.
  Reopening a saved URL restores the existing title and notes. Edit either
  field to autosave it; clearing context removes the note. Wait for Saved
  before closing if you need confirmation. X posts appear under X. Other new links appear under Manual.
  If prompted to sign in, return to the original page and try again.

The toolbar action grants access to the current tab. A full backfill also
requests optional access to x.com, api.x.com, abs.twimg.com and the Chrome
cookies API. Chrome scopes cookie access to permitted hosts. The worker only
requests X’s `ct0` anti-CSRF cookie and uses it only on X bookmark requests.
Chrome supplies the signed-in session. The worker reads the public X web
client files as text to identify the bookmark query. No remote code is run.
Only bookmark fields go to SavedTrail. No credentials are stored or logged.

Bookmark IDs, pagination cursors, public script URLs and progress stay in
extension session memory. The worker stores the list of newly granted
permissions locally so it can relinquish them on pause, failure, completion,
cancellation or the next browser startup. Previously granted permissions
are left alone.

The extension uses ongoing permission on savedtrail.com to submit to
`/library/capture` or `/library/capture/x`. Deploy the server with migration
0029 before loading 0.1.17. Check sensitive URLs and private text before invoking the extension. Saved content becomes
searchable by your connected agents.

Run `node --test app/tests/extension.test.cjs` from the repo root.
To package, zip the manifest, HTML, JavaScript and icons at the ZIP root.

## Chrome releases

Increase `version` in `manifest.json` for each release. After a successful
production deployment, CI attaches the ZIP to the Actions run. A version
change on `main` submits the update for normal review. Google publishes it
after approval. Pull requests cannot submit it. To retry, run CI manually
on `main`. This also runs checks and deploys the server. An existing review
of another version can block submission. Resolve it in the store dashboard.

### Set up or renew publishing access

1. In GitHub, create the `chrome-web-store` environment. Allow deployments
   only from the `main` branch. Set the environment variable
   `CWS_PUBLISHER_ID` to the ID from **Publisher → Settings**.
2. Enable the [Chrome Web Store API](https://developer.chrome.com/docs/webstore/using-api/)
   in the Google Cloud project for publishing. Use an OAuth audience that
   permits long-term access. Google expires Chrome refresh tokens after
   seven days for [external projects in Testing](https://support.google.com/cloud/answer/15549945).
3. In Google Auth Platform, open **Clients → Create client**. Select
   **Desktop app**. Download the JSON file to a location outside this repo.
4. On Linux or macOS with Node.js 24+ and the GitHub CLI signed in, run
   `node scripts/setup-chrome.cjs /path/to/client.json`. Use a Google account
   with permission to publish SavedTrail. Check that the consent screen
   requests access only to the Chrome Web Store. The grant can cover other
   extensions managed by the same account.
5. The tool gets a refresh token through a temporary local callback. It
   checks the token against the SavedTrail listing without submitting a
   release. It then saves `CWS_CLIENT_ID`, `CWS_CLIENT_SECRET` and
   `CWS_REFRESH_TOKEN` as environment secrets through the GitHub CLI.
   Keep the JSON file private. The linked publisher service account is
   independent of this setup.
