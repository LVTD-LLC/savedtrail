# SavedTrail for Chrome (unpacked beta)

Sign in at https://savedtrail.com/library. In desktop Chrome, open
`chrome://extensions`, enable Developer mode, click **Load unpacked** and
select the directory containing manifest.json. Pin the extension. No build,
developer account, API key or X password required.

- On an HTTP(S) page click SavedTrail or use Alt+Shift+S (Option+Shift+S on Mac) to save immediately. Remap at `chrome://extensions/shortcuts`. Highlight a passage
  first to include it as context. Chrome restricts injection on some sites.
- On a single X post the extension prefers the matching post over replies.
- On [X History → Bookmarks](https://x.com/i/history) or an older X bookmarks
  page, clear your selection and click **Start background import**. Allow X
  access when Chrome asks. SavedTrail starts at the top in a separate,
  inactive X tab. Your current tab stays still and can be closed after startup.
  Keep Chrome and the temporary tab open. Chrome may slow or freeze inactive tabs.
- To check progress, reopen the extension on Bookmarks and click **View import**.
  Scrolling pauses while you look at the temporary tab. Switch away to continue.
  Use **Pause** to keep it paused, **Finish** to stop after pending writes,
  or **Retry** after a failed save. Closing the temporary tab cancels the import.
  Changing feeds also stops it. SavedTrail must recognize Bookmarks in History
  before it will import anything.
- After about 15 seconds of active checks without new posts, the temporary
  tab closes. Reopen SavedTrail on Bookmarks to see the last run’s confirmed
  count and how many dates it found. Confirmed links include duplicates already
  in your library. If X stopped loading early, run it again.
- SavedTrail saves links and up to 10,000 characters of visible post text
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
  before closing if you need confirmation. New links appear under Manual.
  If prompted to sign in, return to the original page and try again.

The toolbar action grants access to the current tab. Background imports
also request optional access to x.com. SavedTrail releases access it requested
when the import ends. Only the temporary page observes X’s existing bookmark
responses to match post IDs to dates. The worker keeps tab details and the
last result counts in session memory. No cookies API or third-party analytics.

The extension uses ongoing permission on savedtrail.com to submit to
`/library/capture` or `/library/capture/content`. Deploy migration 0025 and
the content handler before using 0.1.12 for text. Deploy the server with
`saved_at` support to store the dates sent by 0.1.13. Check sensitive URLs
and private text before invoking the extension. Saved content becomes
searchable by your connected agents.

Run `node --test app/tests/extension.test.cjs` from the repo root.
To package, zip the manifest, HTML, JavaScript and icons at the ZIP root.
