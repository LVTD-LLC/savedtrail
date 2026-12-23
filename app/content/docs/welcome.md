+++
title = "Welcome to SavedTrail"
slug = "welcome"
description = "Save links, import bookmarks and connect an AI agent to your private library."
section = "getting-started"
order = 0
+++

## Start your library

[Create an account](/sign-up), verify your email, then open [Your library](/library). Save a link by entering its title and URL.

Open [Integrations](/integrations) to import GitHub stars, Raindrop bookmarks, Chrome bookmarks, and saved Reddit posts and comments. A URL appears once even when you save it in several places.

Each bookmark has one list of tags. It combines your tags with GitHub topics, Raindrop tags, the community of a Reddit post (such as **r/rust**) and each folder in a Raindrop collection or Chrome bookmark path. For example, a bookmark filed under **Reading / Rust** gets the tags **Reading** and **Rust**. Spelling differences like **Rust** and **rust** count as one tag.

Open a bookmark to edit tags (one per line) and add context, like “Maya sent this after the April workshop.” A Raindrop note can fill an empty context on first import. Sync preserves your edits to that note. If you remove a tag locally, importing the same tag again can bring it back.

Disconnecting GitHub or Raindrop keeps your imported links and tags.

## Search from an agent

Connect your agent to [SavedTrail MCP](/docs/mcp) and call `search_saved_items` with a `q` string. For the JSON API, send a bearer token to `GET /api/v1/items?q=rust`. Both tools search only your bookmarks. To search YouTube links, sign in to [your library](/library) on the website.
