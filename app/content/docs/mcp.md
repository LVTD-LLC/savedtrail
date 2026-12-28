+++
title = "Bookmarks MCP server for AI agents"
slug = "mcp"
description = "Let Claude or another AI agent search your GitHub stars, Raindrop, Chrome, X and Reddit saves through one read-only MCP server."
section = "developer-tools"
order = 11
+++

Connect an AI agent to your [SavedTrail library](/library) and it can find links you saved on GitHub, Raindrop, Chrome, X and Reddit. It gets the original URLs and cannot change anything.

The server address is:

```text
https://savedtrail.com/mcp
```

## Connect

[Create an account](/sign-up) and [add at least one source](/integrations) first, so there is something to search. Then add the server to your agent:

- **Claude Code:** run the command below, then type `/mcp` in a session to sign in.
- **Claude on the web, desktop or phone:** add a custom connector with the address above. Anthropic has [the steps for each plan](https://support.claude.com/en/articles/11175166-get-started-with-custom-connectors-using-remote-mcp).
- **ChatGPT:** add a custom MCP server on the [Plugins page](https://chatgpt.com/plugins). OpenAI has [the full steps](https://developers.openai.com/plugins/deploy/connect-chatgpt). Your account or workspace may limit custom servers.
- **Other agents:** add the address as a remote server that uses Streamable HTTP.

```sh
claude mcp add --transport http savedtrail https://savedtrail.com/mcp
```

Sign in to SavedTrail when asked, and check the application name before you allow access. Then ask: “What was that Rust database I starred? Give me the original GitHub links.”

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

## If everything is in Raindrop

Raindrop has [its own MCP server](https://help.raindrop.io/integrations/mcp), and it can also add and edit bookmarks. If you have Raindrop Pro and save everything there, use that one. On Raindrop's free plan, its server has no text search or search by meaning (checked December 28, 2026). Our guide to [searching Raindrop bookmarks](/blog/search-raindrop-bookmarks) says what each plan covers.

SavedTrail fits when your saves are spread over several places. [Connect Raindrop](/integrations) and its bookmarks are searched together with the rest.

## Access and privacy

Both tools are read-only. The agent can search supported bookmarks and use `get_account` to read your account details. It cannot change bookmarks or read your Raindrop credentials. Only connect agents you trust. Revoke a connection in [Connected apps](/settings#connected-apps) or revoke the corresponding API key.
