+++
title = "Where X bookmarks went and how to search them"
slug = "search-x-bookmarks"
description = "X began moving Bookmarks into a History page in 2026. Where to find yours on a phone or computer, and how to search them by word, person or date."
author = "SavedTrail"
date = "2026-12-26"
updated = "2027-01-01"
next_step = "Import your X bookmarks with our Chrome extension. One search then covers them, your GitHub stars, Chrome bookmarks and Reddit saved posts."
+++

If your Bookmarks button on X (Twitter) is gone, look for **History**. X [announced the change](https://x.com/nikitabier/status/2054349560114454862) on May 12, 2026, starting with iPhones. The Bookmarks button in the app's side menu was [renamed History](https://techcrunch.com/2026/05/13/x-launches-a-history-tab-for-bookmarks-likes-videos-and-articles/), and your bookmarks are one of four tabs on that page.

| Where you use X | How to open your bookmarks |
| --- | --- |
| iPhone | Open the side menu, tap **History**, then **Bookmarks** |
| Android | Open the menu from your profile picture and look for **Bookmarks** or **History** |
| Computer | Go to [x.com/i/history](https://x.com/i/history) and choose **Bookmarks**, or try [x.com/i/bookmarks](https://x.com/i/bookmarks) |

X's [own help page](https://help.x.com/en/using-x/bookmarks) still described the old Bookmarks button when we last saw it, in a copy from December 8, 2026. X only named iPhones in its announcement, so your Android app may show either name.

## If your bookmarks look empty or gone

Check these first:

- **The tab.** Bookmarks, Likes, Videos and Articles share the History page. You may be looking at another one.
- **The account.** Bookmarks belong to the account that saved them. If you use more than one, switch and look again.
- **The post.** It may have been deleted, or its account may now be private.
- **Folders.** X's paid plans include bookmark folders. If you use them, check there too.
- **The menu at the top of the list.** X's help page says it can remove all your bookmarks at once. It doesn't mention a way to undo that.

Moving to History did not make bookmarks public. X says only you can see them.

## Search with X

**Try the list first.** X reportedly added a way to search bookmarks in July 2024, but its help page doesn't mention it. If you see a search box with your bookmarks, start there. We didn't sign in to X, so we can't say how well it works.

**On a computer, use your browser.** Scroll down to load more posts, press `Ctrl+F`, or `Cmd+F` on a Mac, and type a word. This only finds what is loaded on the page at that moment.

**If you remember who posted it, skip the bookmarks.** X's [advanced search](https://help.x.com/en/using-x/x-advanced-search) can look for public posts by account, words and dates:

1. On a computer, sign in and search for anything on X.
2. Choose **Advanced search** under **Search filters**, or open **More options** first.
3. Fill in the account and one word you remember. Add dates if you know roughly when it was posted.
4. Click **Search**.

This looks across X, not just in your bookmarks, and may not show every post. The dates are when the post was published, not when you bookmarked it.

## Search by the date you saved

The X help pages we read don't describe a way to search bookmarks by the date you saved them. You can scroll, or copy your bookmarks somewhere that lets you search by date.

Don't count on X's data download. X's [list of what is in it](https://help.x.com/en/managing-your-account/how-to-download-your-x-archive) doesn't mention bookmarks. The list ends with "and more", so we can't rule them out. To get a file with dates, see [how to export X bookmarks to a CSV](/blog/export-x-bookmarks).

## Search what the posts say

We make SavedTrail for this. It copies your bookmarks to your private account on savedtrail.com, with the text of each post and our best estimate of when you saved it. The copy is stored on our servers, not only on your computer.

To set it up:

1. [Create an account](/sign-up) and add the [Chrome extension](https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid) on a computer.
2. Sign in to X, open [History](https://x.com/i/history) and choose **Bookmarks**. Make sure no text on the page is selected.
3. Click SavedTrail, choose **Start background import** and allow access when Chrome asks. If you don't see SavedTrail, click the puzzle-piece icon first.

Chrome will ask for access to X and its cookies. The extension uses your X sign-in to load your bookmark list, and reads one X security cookie to do it. It sends that cookie only to X, and gives up the access when the import ends. It reads the list the way X's website does, not through X's official service for developers, so a change at X can break it.

You can close the X page once the import starts, but keep Chrome open and stay signed in to both sites. If you quit Chrome, start the import again. It won't make duplicates.

We tested the search on nine public posts with made-up save dates. Matching by meaning was off, so you may see more results:

| What you type | What it found |
| --- | --- |
| `2024-03` | Both posts saved in March 2024 |
| `2024-03 community` | The one of those two that says "community" |
| `airliner` | A post with that word in the middle of its text |
| `nikitabier` | The post by that account |
| `2021-11` | A post published in November 2021 but saved in 2024 |
| `March 2024` | Nothing. Type `2024-03`, with two digits for the month |

A date search looks at both the day you saved a post and the day it was published. The live version also matches by meaning, so you can describe a post in your own words.

It has limits too:

- **It doesn't watch X.** Run the import again to add new bookmarks. Removing a bookmark on X doesn't remove it from SavedTrail.
- **Posts appear gradually.** We look up about one post a second, so 1,000 bookmarks take at least 17 minutes, and longer when other people are importing.
- **It needs public posts.** We look up each post's text by its ID. If a post was deleted or its account is private, it won't show up in your library, so the extension may count more than you see there.
- **Save dates are estimates.** X doesn't show when you bookmarked something. We work it out from a hidden number X uses to sort the list. If that number doesn't make sense, we use the import date, so a date search may miss the post.
- **Folders are not copied.** Bookmarks arrive as one list.

To get the text, we send each post's ID to a service called FxTwitter. To match by meaning, SavedTrail automatically sends the words you search for, and the titles, links, authors, tags, notes and saved text of your bookmarks, to OpenRouter, which passes them to OpenAI. The [privacy policy](/privacy) has the details.

If you have a few dozen bookmarks, X's own list is enough.

## Let an AI agent look for you

X has [its own MCP server](https://docs.x.com/tools/mcp), a way for AI tools to use your account. It can list, add and remove bookmarks. Its documentation lists search for posts, but not for bookmarks, so an agent would have to read through your list. You need to create an app in X's developer console first. You also buy credits in advance. X's [price list](https://docs.x.com/x-api/getting-started/pricing) says reading 1,000 of your own bookmarks costs $1.

SavedTrail has [an MCP server too](/docs/mcp). It can only read, and it searches your X bookmarks together with your GitHub stars, Raindrop and Chrome bookmarks and Reddit saves.

Not sure it was on X? See [how to search your Reddit saved posts](/blog/search-reddit-saved-posts) or [how to search Chrome bookmarks](/blog/search-chrome-bookmarks).

## How we checked this

On December 26, 2026, we read X's announcement, its developer documentation, TechCrunch's report and archived copies of X's help pages. We did not sign in to X, so we have not tested the History page or X's bookmark search. The July 2024 date for that search comes from an Inquirer headline.

For SavedTrail, we tested the part of the published extension, version 0.1.23, that reads a bookmark list. We gave it a made-up list of nine public posts, five of them from our own product accounts, with save dates we chose, and sent them to a local copy of the app. We did not run a full import from a real X account, so we have not checked save dates against real bookmarks.
