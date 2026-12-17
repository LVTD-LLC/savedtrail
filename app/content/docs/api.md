+++
title = "Search the library with the API"
slug = "api"
description = "Retrieve your private bookmarks with a bearer token, source filters and pagination."
section = "developer-tools"
order = 10
+++

## Find saved links

Create an [API key](/settings#api-keys) and store it as a secret named `SAVEDTRAIL_API_KEY`. Do not put keys in URLs or client-side code.

```sh
curl -i 'https://savedtrail.com/api/v1/items?q=rust&source=github&limit=10&page=1' \
  -H "Authorization: Bearer $SAVEDTRAIL_API_KEY"
```

The response is a JSON array, newest first. Each item includes `title`, `url`, `source` and `saved_at` (the source save time when available, otherwise the import time, in UTC). A link already saved is not duplicated.

- **q** — All words must match across title, URL and source, ignoring case. Omit for recent links.
- **source** — `github`, `raindrop`, `youtube`, `x` or `manual`. Omit for all sources.
- **limit** — 1 to 100. Defaults to 100.
- **page** — Starts at 1. If the response includes `X-Next-Page`, use that number with the same filters and limit.

GitHub entries in `origins` include the description in `note`, topics in `tags`, and optional `homepage`, `language`, and `license` (SPDX) fields. Search across them with `q`, for example `q=rust+mit+cli`.

## Authentication

`GET /api/v1/me` tells you which account a token belongs to. Browser sessions are not API credentials. A missing, invalid or revoked token returns 401. Revoke unused keys in [Settings](/settings#api-keys).

For interactive clients, [connect with MCP](/docs/mcp) and use OAuth instead. See the [API explorer](/api/v1/docs) or [OpenAPI document](/openapi.json) for the full contract.
