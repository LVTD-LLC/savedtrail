# SavedTrail for Chrome (unpacked beta)

Sign in at https://savedtrail.com/library. In desktop Chrome, open
`chrome://extensions`, enable Developer mode, click **Load unpacked** and
select the directory containing manifest.json. Pin the extension. No build,
developer account, API key or X password required.

- On an HTTP(S) page click SavedTrail or use Alt+Shift+S (Option+Shift+S on Mac) to save immediately. Remap at `chrome://extensions/shortcuts`. Highlight a passage
  first to include it as context. Chrome restricts injection on some sites.
- On a single X post the extension prefers the matching post over replies.
- On X History → Bookmarks (https://x.com/i/history), the older /i/bookmarks page or a folder, clear your selection and click
  **I’m on Bookmarks — start import**. Check the visible feed first.
  SavedTrail scrolls down automatically from your current position. Start at
  the top for a full backfill. Leave the X tab open. You can switch to other
  tabs during the import and come back to check progress. Chrome can slow or
  freeze inactive tabs. Closing, reloading or discarding the tab ends the session.
  Each screen is saved before moving on. **Pause** and **Resume** control
  scrolling. **Finish** stops early and lets pending saves complete.
  If no new posts load for about 15 seconds of active checks, scrolling stops. Choose **Resume** if
  X was slow or **Close** if you're at the end. Use **Retry** after a failed save.
  Switching to Likes stops the import. If X does not identify the active tab,
  clicking outside the progress bar also stops it to avoid capturing another feed.
  The confirmed count includes existing links. Repeated URLs preserve notes.
  This only saves posts X renders in view. Missing or unloaded posts can be skipped.
  Expand long posts first. Up to 10,000 characters of visible post text are
  saved as **Imported content**, separate from your editable context. No media
  files, thread expansion, folders, original bookmark dates or scheduled sync.
  To save specific posts instead, highlight text across up to 20 posts and
  invoke SavedTrail. No X API access or extra permissions are requested.
- No confirmation step. The popup shows the saved title and context.
  Titles are clipped to 500 UTF-8 bytes, context to 4,000 characters.
  Reopening a saved URL restores the existing title and notes. Edit either
  field to autosave it; clearing context removes the note. Wait for Saved
  before closing if you need confirmation. New links appear under Manual.
  If prompted to sign in, return to the original page and try again.

Only the action grants temporary access to the current tab. The extension
has ongoing host permission only on savedtrail.com to check sign-in and
submit to /library/capture or /library/capture/content. Deploy migration 0025
and its server code before using version 0.1.12 for posts with text.
The service worker submits directly, without opening a tab,
and times scroll steps during a hidden-tab import. No cookies API, local storage
or third-party analytics. Check sensitive URLs and private text before invoking the extension:
saved content becomes searchable by your connected agents.

Run `node --test app/tests/extension.test.cjs` from the repo root.
To package, zip the manifest, HTML, JavaScript and icons at the ZIP root.
