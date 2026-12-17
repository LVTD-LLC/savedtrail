+++
title = "Welcome to SavedTrail"
slug = "welcome"
description = "Save links, import bookmarks and connect an AI agent to your private library."
section = "getting-started"
order = 0
+++

## Start your library

[Create an account](/sign-up), verify your email, then open [Your library](/library). Save a link by entering its title and URL.

Open [Integrations](/integrations) and select **Connect GitHub** and authorize SavedTrail to import public stars. Select **Connect Raindrop** and approve access. Disconnecting removes the connection but keeps your imported links. Each source imports its full history and syncs new links daily. A URL appears once, with separate details for each import. Raindrop brings tags, collection paths and notes. GitHub brings descriptions, topics, project websites, primary languages and licenses when available.

Expand the line below a link to read its source details or add your own context, like “Maya sent this after the April workshop.” Imported notes never overwrite your context. Search for words from any of these fields. Your authorized agents can read them too.

## Search from an agent

Connect your agent to [SavedTrail MCP](/docs/mcp) and call `search_saved_items` with a `q` string. For the JSON API, send a bearer token to `GET /api/v1/items?q=rust`. Both surfaces return only the key owner's bookmarks.
