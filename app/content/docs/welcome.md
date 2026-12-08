+++
title = "Welcome to SavedTrail"
slug = "welcome"
description = "Save links, import bookmarks and connect an AI agent to your private library."
section = "getting-started"
order = 0
+++

## Start your library

[Create an account](/sign-up), verify your email, then open [Your library](/library). Save a link by entering its title and URL.

To import public GitHub stars, enter a GitHub username. To import Raindrop bookmarks, enter a Raindrop access token. Each import reads one page of up to 50 entries; rerunning a page skips links already saved.

## Search from an agent

Create a personal API key in [Settings](/settings). Connect your agent to `/mcp` and call `search_saved_items` with a `q` string. For the JSON API, send a bearer token to `GET /api/v1/items?q=rust`. Both surfaces return only the key owner's bookmarks.
