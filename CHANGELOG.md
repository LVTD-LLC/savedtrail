# Changelog

## 2027-01-02 — A next step after each guide

- Every guide ends with what SavedTrail does for its reader and a sign-up button. Signed-in readers do not see it. The YouTube playlist guide now links new readers to sign-up instead of the sign-in page.

## 2027-01-01 — Copyright year

- Show the current year automatically in the site footer.

- Publish a guide to exporting X bookmarks to a CSV file, with two scripts: one uses X's official API through its xurl tool, the other reads imported bookmarks from the SavedTrail API. Tested with X's practice server and a local copy of the app. The homepage, Getting started, API docs, `/tools` and the X bookmarks guide link to it.

- Add a free YouTube playlist export at `/tools/youtube-playlist-export`. Copy a playlist's page on YouTube and paste it to get a list of the videos with channel, length, position and link, search it, and download CSV or text. The page reads the copy in the browser: it never contacts YouTube, needs no API key or sign-in, and the list is not uploaded. PostHog records visits and that a file was downloaded. The homepage, Getting started, `/tools` and the YouTube playlist guide link to it.

- Add a page at `/tools` that lists the free tools and links to the guides for places without one. Every public page links to it in the footer, and each tool links back. The GitHub stars guide now says how to see all your starred repositories, who can see them, and that GitHub limits the list of who starred a repository to people with write access. The bookmarks converter shows a message instead of an empty box when its script does not load.

- Add a free GitHub stars export at `/tools/github-stars-export`. Type a username to list, filter and download its public stars as CSV or Markdown, with topics and the date of each star. The visitor's browser asks GitHub directly, so the username and list never reach us, and it can continue after GitHub's hourly limit. PostHog records visits and that a file was downloaded. The homepage, Getting started and the GitHub stars guide link to it.

- Publish a guide to recovering deleted Chrome bookmarks: undo, restoring from the backup Chrome keeps, and why renaming `Bookmarks.bak` can fail now that Chrome also keeps an encrypted file. Tested in Chrome 159, 161 and 162. The homepage, Getting started and the Chrome bookmarks guide link to it.

- Publish a guide to searching Raindrop bookmarks: what the free and Pro plans search, useful operators, what an AI agent can search, and what our import copies. The homepage, Getting started, the MCP guide and the GitHub stars guide link to it. The GitHub stars and YouTube guides now link to the Chrome, Reddit and X guides, and the sitemap includes the date shown on each guide.

- Add a free bookmarks HTML to CSV converter at `/tools/bookmarks-html-to-csv`. It lists the bookmarks in a file exported from Chrome, Firefox or another browser, filters them, finds links saved more than once and makes a CSV with folders and dates. The file is read in the browser and never uploaded. PostHog records visits and that a CSV was downloaded, never what is in the file, and error reporting is off on this page. The homepage, Getting started and the Chrome bookmarks guide link to it.

- Count clicks on sign-up links from public pages in PostHog, so we can see which guides lead people to sign up. The event carries no form data, and the sign-up page itself is still not tracked.

- Publish a guide to X bookmarks: where they went when X added History, how to search them by word, person or save date, and what the import can find. The homepage, Getting started and the Chrome and Reddit guides link to it. The privacy page now says how the extension reads X bookmarks and what it sends.

- The homepage and its search description name Chrome bookmarks and Reddit saved posts, and say you can describe what you remember. The privacy page says author names are part of the text sent for search by meaning.

- Publish a guide to searching Reddit saved posts: the community search, the data file for saves older than the list shows, and what the import can find. The homepage, Getting started and the Chrome bookmarks guide link to it.

- Check migrations on every pull request in a temporary PostgreSQL database from PGSandbox: a copy of main's schema gets the new migrations applied, and a comment lists the tables, columns, indexes and constraints they changed. Pushes to main refresh the template the copies start from.

- Publish a guide to searching Chrome bookmarks, with tests of the bookmark manager and the side panel, and a script that finds bookmarks by date and folder. The homepage and Getting started link to it.

- The MCP guide has a clearer title, setup steps for Claude, Claude Code and ChatGPT, and says when Raindrop's own server is the better choice. The GitHub stars guide and API docs match the new search by meaning. Posts can set an `updated` date, shown in the byline and structured data.

- Search by meaning as well as by words, in Library, REST and MCP. Describe what you remember ("that open-source alternative to Vercel") and the best matches come first: bookmarks with every word, then partial matches, then bookmarks about the same thing in other words. Each result shows the passage that matched, taken from your notes, the description or anywhere in the imported text, and the API and MCP return it as `passage`. Existing bookmarks are indexed in the background after the deploy. YouTube links stay keyword-only and on the website. Embeddings come from OpenRouter and are stored in our own Qdrant; the privacy page says what is sent.

- Retire YouTube playlist and liked video imports. Keep personal notes, tags, pasted text and separately saved links in the library. Google sign-in is unchanged.

- The homepage preview image has alt text that matches the words in the picture again.

- The homepage now says what you can import (GitHub stars, Raindrop, X bookmarks and web pages), shows what to ask an AI agent and links to the guides. Its search title and description name those sources.

- Publish a guide to searching within a YouTube playlist, with tests of how many videos the browser can search and steps for copying the list.

- Publish a guide to searching GitHub stars, with tested filters, README search and an export command. Blog posts can now include tables.

- Public docs now cover SavedTrail only. Setup guides for the code (Stripe, Qdrant, CapRover, Sentry and others) moved to `docs/operating/`, and the sample blog post is gone. About and Contact no longer mention billing, because there are no paid plans. The MCP guide lists Reddit as a source.

- Enable production PostHog pageviews on public pages and Sentry error reporting via deployment secrets, without session replay, logs or tracing.

- Reddit imports now include the top comments and replies under each saved post, with authors and scores, so discussions are searchable. Run the import again to add them to posts you already imported.

- Import Reddit saved posts and comments from the Chrome extension: open your Saved page, start a background import and close the tab. Text, author, date and community (as an `r/…` tag) are searchable. Filter with `source=reddit` in Library, REST and MCP.

- Sync Chrome bookmarks from the extension: turn it on in the popup to import existing bookmarks with folders as tags and original save dates, then keep new, renamed and moved bookmarks up to date. Filter with `source=chrome` in Library, REST and MCP.

- Show X imports only after parsing, mark X connected on first success, show inline photos, and index native X articles with a fetch option for older posts.

- Show repository descriptions or clean README excerpts in the library and render sanitized GitHub READMEs without remote images on bookmark pages.

- Edit a bookmark’s tags in the reader. Search tags, descriptions, authors and publication dates across sources in Library, REST and MCP.

- Link the published Chrome extension from Integrations and explain how to import existing X (Twitter) bookmarks separately from daily sync.

- Add a confirmed library reset that disconnects automatic imports without deleting the account. Simplify bookmark pages, collapse YouTube playlist settings and copy a ready-to-paste MCP setup prompt.

- Open private bookmark pages from Library previews. Search Raindrop descriptions and collection tags, public GitHub README text and authorized YouTube transcripts alongside personal context.
- Add an X tab for existing and new post links in the library and support `source=x` in REST and MCP. Re-import to apply earlier bookmark dates when X provides them.

- Run X bookmark backfills in the Chrome service worker with no extra tab or scrolling. Check progress, pause, resume or stop from the popup.

- Store imported text separately from personal notes and search it in Library, REST and MCP. Fix Chrome saves after navigating from X Home to History.

- Import X Bookmarks while browsing other tabs. Automatically scroll after confirmation, with pause, resume and retry. Recognize the new X History layout.

- Allow explicit bookmark import confirmation on X History layouts without selected-tab metadata; guard against switching feeds.

- Recognize the Bookmarks tab on X History; stop on tab changes and never save the History container as a bookmark.

- Add opt-in X bookmark history capture as you scroll, with visible text, progress, deduplication and retry without X credentials or API requests.

- Save from the Chrome extension worker without opening a temporary Library tab for captures or edits.

- Save the active tab, highlighted passages and selected X bookmarks instantly with the Chrome toolbar or Alt+Shift+S; autosave edits while preserving existing notes on repeat captures.

- Import and search GitHub project websites, primary languages and SPDX licenses in Library, REST and MCP. Reprocess connected GitHub feeds without duplicating links.

- Preserve Raindrop tags, nested collection paths and notes alongside GitHub topics and descriptions. Add editable private context and search across sources in Library, REST and MCP.

- GitHub signup now imports public stars automatically. Existing users can connect and disconnect stars independently of sign-in from Integrations.
- Backfill all Raindrop bookmarks and public GitHub stars on connection, then import new links every 24 hours with durable checkpoints, retries, and per-source status.
- Made Library the signed-in home, moved imports and agent setup to Integrations, and added multi-word search, source filters, dates and pagination to the UI, API and MCP.
- Fixed invisible Connect Raindrop text in both themes and used the direct Raindrop token endpoint for authorization and refresh.
- Added per-account Raindrop OAuth, encrypted grants with automatic refresh, on-demand imports and disconnect.
- Replaced the starter artwork with SavedTrail’s bookmark and trail, branded social previews, and a downloadable media kit.
- Redesigned the library for desktop and mobile, clarified GitHub and Raindrop setup, and added import feedback and database coverage.
- Documented authenticated saved-link search in the OpenAPI contract.
