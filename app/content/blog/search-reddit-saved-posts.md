+++
title = "How to search your Reddit saved posts"
slug = "search-reddit-saved-posts"
description = "Reddit keeps a Saved list but its help pages show no way to search it. Four ways to find a saved post, and what to try when an old one is missing."
author = "SavedTrail"
date = "2026-12-25"
next_step = "Import your Reddit saved posts and comments with our Chrome extension. One search then covers them, your GitHub stars and your bookmarks."
+++

Reddit's help pages explain how to open your saved posts, but not how to search them. To find one, you can:

1. Open your Saved list on a computer and use your browser's own search.
2. Search the community where you saw the post.
3. Ask Reddit for a copy of your data and search the file. It may include saves that no longer show in the list.
4. Copy your saves into something you can search.

Start with the first. It takes a minute.

## Open your saved posts

On a computer, go to your profile and open the **Saved** tab. In the Reddit app, tap your picture, open your profile, tap the menu with three lines and choose **Saved**. Those steps come from Reddit's help pages on [saving](https://support.reddithelp.com/hc/en-us/articles/205243605-How-do-I-save-a-post-and-where-does-it-get-saved) and [the app](https://support.reddithelp.com/hc/en-us/articles/17098769739156-Official-Reddit-App-FAQ-for-iOS).

On a computer, scroll down to load more posts, then press `Ctrl+F`, or `Cmd+F` on a Mac, and type a word from the title. Your browser only searches what is on the page, so scroll further and try again if nothing comes up.

## Search the community instead

If you remember where you saw the post, you may not need the Saved list. Type this into Reddit's search bar, with your own community and words:

```text
subreddit:Cooking title:"cast iron"
```

You can also use `author:` for the person who posted, `selftext:` for words in the post and `site:` for the website it links to. Leave no space after the colon. Reddit lists them all under [available search features](https://support.reddithelp.com/hc/en-us/articles/19696541895316-Available-search-features).

This searches every post in the community, not only the ones you saved.

## Why old saved posts go missing

Your Saved list seems to stop at about 1,000 items. Reddit's help pages don't mention a limit, but there are two good signs of one:

- Reddit's [old public code](https://github.com/reddit-archive/reddit/blob/master/r2/r2/models/query_cache.py) keeps 1,000 entries in each stored list of this kind. That code is years old, and Reddit may have changed it since.
- Tools that read Reddit accounts, such as [rexport](https://github.com/karlicoss/rexport#api-limitations), warn about the same number today.

So if you have saved more than that, scrolling probably won't bring back the oldest ones. Your data file might.

## Search your Reddit data file

1. On a computer, open Reddit's [data request page](https://www.reddit.com/settings/data-request) and send the form.
2. Wait for a message in your Reddit inbox with a download link. Reddit says it [can take up to 30 days](https://support.reddithelp.com/hc/en-us/articles/360043048352-How-do-I-request-a-copy-of-my-Reddit-data-and-information), and that it sometimes sends the data to your verified email address instead. Check both.
3. Unzip the download and open `saved_posts.csv` in a spreadsheet. Saved comments are in `saved_comments.csv`.
4. Press `Ctrl+F` or `Cmd+F` and search the links.

We have not requested a file ourselves, so we can't promise it holds every save. The makers of [geddit](https://github.com/aeluro1/geddit), a free backup tool, say this file goes past 1,000. Another tool, [RLEAPP](https://github.com/abrignoni/RLEAPP/blob/main/scripts/artifacts/reddit.py), reads two columns from it, an ID and a link, so don't count on finding titles, text or dates.

You can still search by title, because Reddit puts part of the title in the link:

```text
https://www.reddit.com/r/Cooking/comments/abc123/how_i_finally_fixed_my_sticky_pan/
```

A few things to know when you search these links:

- **Spaces become underscores.** Search for `sticky_pan`, or for one word.
- **Punctuation disappears.** "GPT-5.1" becomes `gpt51`.
- **Long titles are cut.** We checked 706 links to Reddit posts that people shared on Hacker News between July and December 2026. None kept more than 50 characters of the title. If a word from the end of the title finds nothing, try one from the start.
- **The community is there too.** Search for `/r/Cooking/` to step through what you saved from it.

## Make your saves searchable by what they say

Often you remember the advice, not the title. It may even have been in a comment.

We make SavedTrail for that. It copies your saved posts and comments to your private account on savedtrail.com, with the text of each post and its top comments. The copy is stored on our servers, not only on your computer.

To set it up:

1. [Create an account](/sign-up) and add the [Chrome extension](https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid) on a computer.
2. Sign in to Reddit and open your **Saved** page.
3. Click SavedTrail, choose **Start background import** and allow access to reddit.com.

You can close the page after that, but keep Chrome open and stay signed in to both sites. If you quit Chrome, what was copied stays, but you have to start the import again. The import reads about one post a second, so 1,000 saves take around 20 minutes.

We made up five saved posts and one saved comment, and ran them through the extension's import code and SavedTrail's word search:

| What you type | What it found |
| --- | --- |
| `bare metal` | A post with those words in its text, not its title |
| `grapeseed` | The same post, from a comment under it |
| `drought freight` | A saved comment, from two words in it |
| `r/Cooking` | Both posts from that community |
| `grapseed` | Nothing, because of the typo |

The live version also matches by meaning, so you can describe a post in your own words, or [let an AI agent search for you](/docs/mcp).

It has limits too:

- It reads the same list Reddit shows you, so it can't reach saves that are already missing from it. Your data file may have them, but SavedTrail can't import that file.
- It doesn't watch Reddit for new saves. Run the import again to add them.
- Reddit doesn't say when you saved something. Posts keep Reddit's order and get the date of the import.
- Long threads are cut. It keeps up to 10,000 characters of a post and 2,000 of each comment, top comments first, up to 20,000 in all.

To match by meaning, SavedTrail automatically sends the words you search for, and the titles, links, authors, tags, notes and saved text of your bookmarks, to OpenRouter, which passes them to OpenAI. The saved text includes the usernames of people who commented. The [privacy policy](/privacy) has the details.

If you have a few dozen saves and remember titles, Reddit's own list and `Ctrl+F` are enough.

Not sure it was Reddit? See [how to search your X bookmarks](/blog/search-x-bookmarks), [Chrome bookmarks](/blog/search-chrome-bookmarks) or [how to search your GitHub stars](/blog/search-github-stars).

## How we checked this

We read Reddit's help pages, its old public code and the code of tools that read its data files on December 25, 2026. We did not sign in to Reddit, so we have not tested the Saved page itself or how much of a long list stays loaded while you scroll. For links, we took every Reddit post address in the 900 matching Hacker News stories posted since July 1, 2026, removed repeats and measured the title part. For SavedTrail, we ran the code of the published extension, version 0.1.23, on made-up posts against a local copy of the app, with matching by meaning turned off.
