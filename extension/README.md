# SavedTrail for Chrome (unpacked beta)

Sign in at https://savedtrail.com/library. In desktop Chrome, open
`chrome://extensions`, enable Developer mode, click **Load unpacked** and
select the directory containing manifest.json. Pin the extension. No build,
developer account, API key or X password required.

- On an HTTP(S) page click SavedTrail or use Alt+Shift+S (Option+Shift+S on Mac) to save immediately. Remap at `chrome://extensions/shortcuts`. Highlight a passage
  first to include it as context. Chrome restricts injection on some sites.
- On a single X post the extension prefers the matching post over replies.
- On https://x.com/i/bookmarks or in a folder, drag to highlight text across
  up to 20 rendered posts and invoke SavedTrail. Expand long posts first.
  This is selection capture, not automatic sync, scrolling or archive export.
  Check the saved list: X can remove off-screen posts or change its markup.
  Media, threads, folder membership and original bookmark dates aren't imported.
- No confirmation step. The popup shows the saved title and context.
  Titles are clipped to 500 UTF-8 bytes, context to 4,000 characters.
  Reopening a saved URL restores the existing title and notes. Edit either
  field to autosave it; clearing context removes the note. Wait for Saved
  before closing if you need confirmation. New links appear under Manual.
  If prompted to sign in, return to the original page and try again.

Only the action grants temporary access to the current tab. The extension
has ongoing host permission only on savedtrail.com to check sign-in and
submit to /library/capture. Saving reuses an open library tab or opens a temporary background tab; the active page stays in focus. No cookies API, background polling, local storage
or third-party analytics. Check sensitive URLs and private text before invoking the extension:
saved content becomes searchable by your connected agents.

Run `node --test app/tests/extension.test.cjs` from the repo root.
To package, zip the manifest, HTML, JavaScript and icons at the ZIP root.
