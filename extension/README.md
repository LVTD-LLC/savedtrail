# SavedTrail for Chrome (unpacked beta)

Sign in at https://savedtrail.com/library. In desktop Chrome, open
`chrome://extensions`, enable Developer mode, click **Load unpacked** and
select the directory containing manifest.json. Pin the extension. No build,
developer account, API key or X password required.

- On an HTTP(S) page click SavedTrail or use Alt+Shift+S (Option+Shift+S on Mac) to save immediately. Remap at `chrome://extensions/shortcuts`. Highlight a passage
  first to include it as context. Chrome restricts injection on some sites.
- On a single X post the extension prefers the matching post over replies.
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
- SavedTrail saves links and up to 10,000 characters of post text
  as **Imported content**, separate from your editable context. Missing posts,
  collapsed text, media files, replies and folder structure may be absent.
  To save specific posts instead, highlight text across up to 20 posts and
  invoke SavedTrail.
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
`/library/capture` or `/library/capture/content`. Deploy migration 0025 and
the content handler before using 0.1.12 for text. Deploy the server with
`saved_at` support to store the dates sent by 0.1.13. Check sensitive URLs
and private text before invoking the extension. Saved content becomes
searchable by your connected agents.

Run `node --test app/tests/extension.test.cjs` from the repo root.
To package, zip the manifest, HTML, JavaScript and icons at the ZIP root.
