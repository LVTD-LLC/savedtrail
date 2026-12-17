+++
title = "Welcome to SavedTrail"
slug = "welcome"
description = "Save links, import bookmarks and connect an AI agent to your private library."
section = "getting-started"
order = 0
+++

## Start your library

[Create an account](/sign-up), verify your email, then open [Your library](/library). Save a link by entering its title and URL.

Open [Integrations](/integrations) and select **Connect GitHub** and authorize SavedTrail to import public stars. Select **Connect Raindrop** and approve access. Disconnecting removes the connection but keeps your imported links. Each source imports its full history and syncs new links daily. Duplicate URLs are skipped.

## Search from an agent

Connect your agent to [SavedTrail MCP](/docs/mcp) and call `search_saved_items` with a `q` string. For the JSON API, send a bearer token to `GET /api/v1/items?q=rust`. Both surfaces return only the key owner's bookmarks.
