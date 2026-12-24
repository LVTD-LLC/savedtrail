+++
title = "Connect an agent with MCP"
slug = "mcp"
description = "Search your own bookmarks and GitHub stars from an AI assistant."
section = "developer-tools"
order = 11
+++

## Connect

1. Open [Integrations](/integrations#agents). Copy the MCP server URL: `https://savedtrail.com/mcp`.
2. Add it to your agent as a remote MCP server using Streamable HTTP. Sign in to SavedTrail and confirm the application name before allowing access.
3. Ask: “What was that Rust database I starred? Give me the original GitHub links.”

For a client without OAuth, create an [API key](/settings#api-keys) and configure its secret header as `Authorization: Bearer YOUR_KEY`. Never include the key in a prompt.

## Search bookmarks

AI agents cannot access YouTube links through MCP. Sign in to [your library](/library) to search them.

Call `search_saved_items`. No arguments returns the ten most recent saves. For a targeted search:

```json
{"q":"open-source alternative to Vercel","source":"github","limit":10,"page":1}
```

Describe what you remember or give exact words. Results are ranked, best first. Bookmarks with every word somewhere in the title, URL, source, save or publication date, tags, author, description, project websites, programming languages, licenses, imported text or personal context rank highest. Bookmarks with some of the words, and bookmarks that match by meaning without sharing a word, follow. Matching ignores case. Omit `source` to search all supported sources or choose `github`, `raindrop`, `x`, `reddit`, `chrome` or `manual`.

Each match includes the title, original URL, source, author, description, combined `tags`, personal `context`, a preview of imported `content`, the `passage` that matched the search, and save, publication and update times. The `origins` list gives each import’s source and save time, plus any GitHub website, language and license. Use `next_page` with the same filters and limit (1–100) until it is null. Agents receive both readable text and structured results.

For GitHub's own filters, see [how to search your GitHub stars](/blog/search-github-stars).

## Access and privacy

Both tools are read-only. The agent can search supported bookmarks and use `get_account` to read your account details. It cannot change bookmarks or read your Raindrop credentials. Only connect agents you trust. Revoke a connection in [Connected apps](/settings#connected-apps) or revoke the corresponding API key.
