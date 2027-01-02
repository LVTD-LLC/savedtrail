+++
title = "How to search Raindrop bookmarks, with or without Pro"
slug = "search-raindrop-bookmarks"
description = "What Raindrop.io search covers on the free plan, what needs Pro, the operators worth knowing and what Claude or ChatGPT can search for you."
author = "SavedTrail"
date = "2026-12-28"
next_step = "Connect Raindrop and SavedTrail copies your bookmarks, then checks for new ones every day. Your GitHub stars, X bookmarks and Reddit saved posts can go in the same library."
+++

In [Raindrop.io](https://raindrop.io), type a word you remember in the search field at the top of the page. It checks the title, description, address, tags and notes of every bookmark, on the free plan too.

If you only remember something from inside the page, that search needs Raindrop Pro.

| What you remember | What to do in Raindrop | Plan |
| --- | --- | --- |
| A word from the title, description, address, a tag or your note | Type it | Free |
| A passage you highlighted | Type a word from it | Free |
| Roughly when you saved it | Type a date filter, such as `created:2024-03` | Free |
| Words from the page, a PDF, an EPUB book or a YouTube transcript | Type the words you remember | Pro |
| Only what it was about | Describe it, or ask Stella, Raindrop's AI assistant | Pro |

This comes from Raindrop's help pages for [search](https://help.raindrop.io/using-search), [filters](https://help.raindrop.io/filters) and [plan limits](https://help.raindrop.io/limitations), which we read on December 28, 2026. Raindrop doesn't label every search feature by plan. We marked highlights and dates as Free because its pages don't list them as Pro.

The last row is less certain. The search page describes matching by meaning without naming a plan, but Raindrop's [release notes](https://help.raindrop.io/changelog/web) introduced it as Pro only in April 2024 and still called it exclusive to paid plans in June 2026. Stella is Pro only.

## Search operators worth knowing

You can type these in the search field and combine them with words:

| Type this | To get |
| --- | --- |
| `"css grid"` | That exact phrase |
| `-superman` | Results without that word |
| `#coffee` or `#"coffee beans"` | Bookmarks with that tag |
| `title:css` | Matches in the title only |
| `note:css` | Matches in your notes only |
| `link:github` | Matches in the address |
| `created:2024-03` | Bookmarks from March 2024 |
| `type:video` | One kind of content |
| `notag:true` | Bookmarks you never tagged |
| `superman batman match:OR` | Either word instead of both |

For dates, `<` and `>` mean before and after. Raindrop has the [full list](https://help.raindrop.io/filters).

## If you can't find a bookmark

- **Check where you are searching.** On a computer, the **In current collection** option limits the search to one collection. On a phone, so does opening a collection first. Go to **All bookmarks** and try again.
- **Check Trash.** Deleted bookmarks don't show up in search.
- **Wait a few minutes.** On Pro, the text of a new page takes a little while to become searchable.
- **Check that Raindrop has a copy of the page.** Pro searches its saved copy, and pages behind a login can't be copied. Type `cache.status:ready` to see which bookmarks have one.
- **Look at the plan.** If you leave Pro, search inside pages stops working. Raindrop deletes its saved copies after about a month.

## Search Raindrop with Claude or ChatGPT

Raindrop has [an MCP server](https://help.raindrop.io/integrations/mcp), which lets AI apps use your account. You sign in through the browser. It works with [Claude](https://help.raindrop.io/integrations/claude), [ChatGPT](https://help.raindrop.io/integrations/chatgpt) and other apps, and Raindrop says free Claude and ChatGPT accounts can use it.

Your Raindrop plan matters more. Raindrop's setup page says that on its free plan, "text and semantic search are not available" through this server. Your agent can connect, but it can't look up a word for you the way you can in the app. The June 2026 release notes said only search by meaning was held back. We went with the setup page because it was changed later, on December 14, 2026, and Raindrop's own Claude and ChatGPT pages say the same.

Two things to check before you connect:

- **It can change your bookmarks.** The server has tools to edit, move and delete them. In Claude, Raindrop suggests always allowing the read-only tools. Check that the others are set to ask you first. A bookmark deleted this way goes to Trash, but deleting one that is already in Trash is permanent.
- **Be careful with tokens.** If your app needs a token instead of a sign-in, Raindrop warns that anyone who has it gets full access to your account.

## When it might not be in Raindrop

Sometimes you're sure you saved a page, but it was a GitHub star, a [Chrome bookmark](/blog/search-chrome-bookmarks), an [X bookmark](/blog/search-x-bookmarks) or a [Reddit post](/blog/search-reddit-saved-posts). No Raindrop search will find it there.

We make SavedTrail for that. [Create an account](/sign-up), open [Integrations](/integrations) and connect Raindrop. It copies your bookmarks into a private library, then checks for new ones every day. Your other saves can go in the same place, so one search covers them all. You can also [connect an AI agent](/docs/mcp), which can search but can't change anything.

We tested the import with six made-up bookmarks and searched them the way an agent does. Matching by meaning was off, so the live version may find more:

| What we typed | What it found |
| --- | --- |
| `disk filled up` | A PostgreSQL page, from the note on it |
| `hiring` | An article in a collection called Hiring |
| `2024-03` | Both bookmarks saved in March 2024 |
| `vacuum` | That PostgreSQL page, and another one we had saved by hand |
| A word from a highlight | Nothing |

The last row shows one of its limits. SavedTrail copies titles, addresses, descriptions, notes, tags, collection names and dates from Raindrop. It doesn't copy highlights or files. It doesn't have the text of the page either, because Raindrop's [list of what it shares with other apps](https://developer.raindrop.io/v1/raindrops) doesn't include it.

It also doesn't mirror later changes:

- A bookmark you delete in Raindrop stays in SavedTrail until you delete it there.
- If you change a title or a note in Raindrop after the import, SavedTrail keeps what it had. That includes a note you add later.

To match by meaning, SavedTrail sends the words you search for, and the titles, links, tags, notes and saved text of your bookmarks, to OpenRouter, which passes them to OpenAI. YouTube links are left out, and agents can't see them. The [privacy policy](/privacy) has the details.

## Which one should you use?

- **Raindrop's own search** if everything is in Raindrop and you usually remember a word from the title, a tag or your note. The free plan is enough.
- **Raindrop Pro** if you need to search inside pages, PDFs or video transcripts, or want an agent to tidy your Raindrop account as well as search it. SavedTrail can't search inside the pages you saved in Raindrop, or change anything there.
- **SavedTrail** if your saves are spread over several places and you don't remember which one.

## How we checked this

We read Raindrop's help pages and release notes on December 28, 2026. We did not sign in to Raindrop, so we haven't tested its search, its plans or its MCP server ourselves.

For SavedTrail, we ran a local copy of the app against a stand-in for Raindrop's service that returned six made-up bookmarks. Then we added one, edited one and deleted one, and ran the daily check and a full refresh. We did not connect a real Raindrop account.
