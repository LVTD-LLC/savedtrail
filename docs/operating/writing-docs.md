# Writing documentation

Add Markdown guides and publish your product documentation.

## Enable documentation

The `docs` Cargo feature adds this documentation section. Add or remove `"docs"` in the default features in `app/Cargo.toml` to enable or disable its routes, navigation, content, and sitemap entries. Source files stay available when the feature is disabled.

`app/content/docs/` is public. It holds guides for people who use SavedTrail. Notes about running or changing the code, like this one, live in `docs/operating/` and are never served.

## Write a guide

Add a Markdown file to `app/content/docs/` with TOML front matter:

```toml
+++
title = "Your guide"
slug = "your-guide"
description = "What readers will learn."
section = "features"
order = 3
+++
```

Write the guide below the closing delimiter. The title becomes the page heading, the slug sets its `/docs/your-guide` address, and `order` controls its position within a navigation section. Set `draft = true` to keep a guide unpublished.

## Organize navigation

Set `section` to `getting-started`, `features`, `deployment`, or `developer-tools`. Sections appear in that order and are hidden when empty. Use Features for app capabilities and integrations; use Developer tools for API, MCP, or CLI guides when your product supports them. Within each section, ties in `order` are sorted by slug.

The required published `welcome` page supplies the content at `/docs`. Its old `/docs/welcome` URL redirects to `/docs`. Keep that slug when replacing the introduction.

## Docs for AI assistants

`/llms.txt` serves a Markdown navigation index with your app's name, the welcome page's description, and links to every published guide. It also links to `/llms-full.txt`, which contains the guides in full, grouped by section. Both files are built at startup from the same content as the HTML pages, so edits appear automatically and drafts stay out. Both routes require the `docs` feature. The index must stay under 30,000 characters; startup validation rejects larger indexes. Keep descriptions concise, and move additional navigation into linked section indexes if needed.

## Publish changes

Rebuild and deploy the app to publish your edits. Guides are validated and rendered at startup, so requests do not parse Markdown.
