+++
title = "Search the library with the API"
slug = "api"
description = "Retrieve your private bookmarks with a bearer token, source filters and pagination."
section = "developer-tools"
order = 10
+++

## Find saved links

The API excludes YouTube links. Sign in to [your library](/library) to search them.

Create an [API key](/settings#api-keys) and store it as a secret named `SAVEDTRAIL_API_KEY`. Do not put keys in URLs or client-side code.

```sh
curl -i 'https://savedtrail.com/api/v1/items?q=rust&source=github&limit=10&page=1' \
  -H "Authorization: Bearer $SAVEDTRAIL_API_KEY"
```

The response is a JSON array: best match first when you send `q`, newest first when you don't. Each URL appears once with `title`, `url`, `source`, `description`, `author`, `tags`, `context` and `content`. The `tags` array combines your tags with imported topics, tags and folder names. Personal notes go in `context`. The saved text goes in `content`.

Extension X imports only appear once `x_status` is `ready`. For other links it is null. The worker adds public text, available native X articles and image descriptions to `content`. The `x_media` array holds external attachment links.

For a script that reads every page and writes a CSV, see [how to export X bookmarks](/blog/export-x-bookmarks).

Dates are in UTC. `saved_at` is the save time when available, otherwise the import time. `published_at` is the original publication time or null when unknown. `updated_at` tracks changes to the bookmark.

- **q** — What to find: a description such as `open-source alternative to Vercel`, or exact words. Results are ranked, best first. Bookmarks containing every word (in any bookmark field, save or publication date, or GitHub metadata, ignoring case) rank highest, followed by bookmarks with some of the words and bookmarks that match by meaning. Omit for recent links, newest first.
- **source** — `github`, `raindrop`, `x`, `reddit`, `chrome` or `manual`. Omit to search all supported sources.
- **limit** — 1 to 100. Defaults to 100.
- **page** — Starts at 1. If the response includes `X-Next-Page`, use that number with the same filters and limit.

With `q`, each result has a `passage`: the part of your notes, the description or the imported text that matched. It is empty when only the title, link or tags matched.

Each entry in `origins` records a source and save time. GitHub entries can also include `homepage`, `language` and `license` (SPDX). Search across them with `q`, for example `q=rust+mit+cli`.

## Authentication

`GET /api/v1/me` tells you which account a token belongs to. Browser sessions are not API credentials. A missing, invalid or revoked token returns 401. Revoke unused keys in [Settings](/settings#api-keys).

For interactive clients, [connect with MCP](/docs/mcp) and use OAuth instead. See the [API explorer](/api/v1/docs) or [OpenAPI document](/openapi.json) for the full contract.
