+++
title = "How to search within a YouTube playlist"
slug = "search-youtube-playlist"
description = "Press Ctrl+F beside a playing video to search its playlist. See why the playlist page misses videos, what our tests found and how to copy the list."
author = "SavedTrail"
date = "2026-12-22"
updated = "2026-12-31"
next_step = "Save a video link in SavedTrail with your own note, then search for those words later. It does not import playlists. Your GitHub stars, bookmarks and Reddit saved posts can go in the same library."
+++

On a computer, play a video near the middle of the playlist. Then press `Ctrl+F`, or `Cmd+F` on a Mac, and type a word from the title.

This works because YouTube shows the playlist beside the video and loads up to 200 titles on each side of the one you are playing. Your browser can search all of them without scrolling.

If you press `Ctrl+F` on the playlist page itself, you search only the first 100 videos until you scroll down.

## Why the playlist page misses videos

YouTube's search bar covers all of YouTube, not the playlist you have open. We found no search box for a single playlist when we checked, signed out, on December 22, 2026. YouTube's [playlist help page](https://support.google.com/youtube/answer/57792) describes reordering a playlist and filtering it by Shorts or videos, but not searching it.

That leaves your browser's own search, which sees only the titles that have loaded. We tried it on a public NASA playlist with 285 videos. Four titles contain "Psyche" and six contain "Starliner".

| Where you search | "Psyche" titles found | "Starliner" titles found |
| --- | --- | --- |
| Playlist page, just opened | 0 of 4 | 0 of 6 |
| Playlist page, scrolled to the end | 4 of 4 | 6 of 6 |
| Beside video 1 | 3 of 4 | 5 of 6 |
| Beside video 150 | 4 of 4 | 6 of 6 |

An empty result on a page you just opened doesn't mean the video is gone.

## Pick the right video to open

Any video works if the playlist has 200 videos or fewer. For a longer one, the starting point matters. This is what our browser could search in a public playlist of 1,157 videos:

| Video you open | Videos you can search |
| --- | --- |
| Number 1 | 1 to 200 |
| Number 200 | 1 to 399 |
| Number 550 | 350 to 749 |

So a video near the middle covers a playlist of up to about 400. For a longer one, search from around number 200, then from around number 600, and keep going. Or stay on the playlist page and scroll until no more videos load.

Scrolling the list beside the video did not load more titles in our tests.

A channel's complete uploads list behaves differently. NASA's has 6,221 videos and loaded only about 100 at a time. To search a whole channel, open its page and use the search icon next to its tabs.

## What you can search for

Browser search matches the text on the page, so these work:

- **Words from the title.** Try one unusual word. A whole phrase fails if you have one word wrong.
- **The channel name.** It appears under each title, which helps when you remember who made the video.

Descriptions and spoken words are not in the list, so `Ctrl+F` can't find them there. If you remember only what someone said, try YouTube's main search with those words and the channel name.

## When the video isn't there

Look for the line "Unavailable videos are hidden" near the top of the playlist page. It means some entries no longer play for you, for example because the video was deleted or made private.

The numbers can show how many. One PyCon US 2024 playlist said it had 209 videos, but the page listed 147 after we scrolled to the end. The other 62 were hidden, and no search of the page will find them.

If you remember the title of a missing video, search for it on YouTube or the web. Someone may have uploaded it again.

## Copy the list so you can search it later

A saved copy still has the titles if a video disappears. You don't need an extension:

1. Open the playlist page on a computer.
2. Scroll down until no more videos load.
3. Press `Ctrl+A`, then `Ctrl+C`.
4. Paste into our free [YouTube playlist export](/tools/youtube-playlist-export). It drops the menus and lists only the videos. You can search them there and download a CSV or text file.

The selection held the titles, channels and links for all 285 videos in the NASA playlist. The export runs in your browser and does not upload the list. You can also paste into any document that keeps links. If you paste as plain text, you keep the titles but lose the links.

For a script, or to get the descriptions too, use the [YouTube Data API](https://developers.google.com/youtube/v3/docs/playlistItems/list). It returns up to 50 videos per request. You need some code and a Google API project, and we did not test it for this guide.

Some tools read playlists from YouTube's pages instead. YouTube's [terms](https://www.youtube.com/t/terms) forbid automated access without its permission, so check them first.

## Watch Later and Liked videos

[Watch Later](https://www.youtube.com/playlist?list=WL) and [Liked videos](https://www.youtube.com/playlist?list=LL) are playlists too, so try the same steps while signed in. We tested public playlists only.

Two limits are worth knowing:

- YouTube shows [at most 5,000 videos](https://support.google.com/youtube/answer/6083270) in Liked videos.
- Google's API returns [an empty list](https://developers.google.com/youtube/v3/docs/playlistItems/list) for Watch Later, so apps that use the API can't read it. If you want another app to search those videos, save them to a regular playlist.

## Keep a link for later

We make SavedTrail, a private library for links you want to find again. [Create an account](/sign-up) and save a video link with a title, tags and a note. Search for those words the next time you need the video. SavedTrail does not import YouTube playlists.

If the thing you lost was not a video, see how to search your [GitHub stars](/blog/search-github-stars), [Chrome bookmarks](/blog/search-chrome-bookmarks), [Reddit saved posts](/blog/search-reddit-saved-posts), [Raindrop bookmarks](/blog/search-raindrop-bookmarks) or [X bookmarks](/blog/search-x-bookmarks).

## How we tested

We used Chromium on a computer, signed out, on December 22, 2026. We opened four public playlists with 119 to 285 videos and counted the videos on each page before and after scrolling. We tested the list beside the video on playlists with 131 to 1,157 videos, plus NASA's uploads list. On December 31 we copied three playlist pages in Chromium, with 16, 147 and 285 videos, and the export listed all of them. We did not test phones or the YouTube app, and YouTube can change how many videos it loads.
