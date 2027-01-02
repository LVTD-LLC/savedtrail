+++
title = "How to search Chrome bookmarks by name, folder or date"
slug = "search-chrome-bookmarks"
description = "Chrome has two bookmark searches and they match differently. See which one finds what, why a search comes up empty and how to search by date."
author = "SavedTrail"
date = "2026-12-24"
updated = "2026-12-28"
next_step = "Add our Chrome extension and turn on bookmark sync. One search then covers your Chrome bookmarks, GitHub stars, X bookmarks and Reddit saved posts."
+++

Press `Ctrl+Shift+O` on Windows or Linux, or `Cmd+Option+B` on a Mac, to open Chrome's bookmark manager. Then type one or two words into the search box. It checks the title and the web address of every bookmark, in any order.

You can also search from the address bar. Type `@bookmarks`, press `Tab` or `Space`, and enter your words.

If nothing comes up, the bookmark may still be there. Chrome has a second search box in its side panel, and the two do not match in the same way.

## The two search boxes work differently

To open the side panel, click the three-dot menu, then **Bookmarks and lists** and **Show all bookmarks**.

We made a small set of bookmarks and tried the same searches in both places, in Chrome 159 on December 24, 2026. One of them was titled "Slow roasted tomatoes" and saved at `example.com/kitchen/roast-tomato`.

| What you type | Bookmark manager | Side panel |
| --- | --- | --- |
| `roasted tomatoes` | Found | Found |
| `tomatoes slow` | Found | Not found |
| `slow kitchen` | Found | Not found |
| `kitchen` | Found | Found |
| `tomatos` | Not found | Not found |

The bookmark manager looks for each word separately, so one word can come from the title and another from the address. The side panel looks for exactly what you typed, as one piece of text.

So use the manager when you remember a few loose words. In the side panel, type one word, or a phrase exactly as it appears.

## Why a bookmark search comes up empty

- **A typo or a different ending.** Neither box corrects spelling. Type the start of the word instead: `tomat` finds both "tomato" and "tomatoes".
- **An accent.** `creme` does not find "Crème brûlée" in either box. Try another word from the title.
- **Quotation marks.** Chrome looks for the quote marks themselves, so `"slow roasted"` finds nothing.
- **A word from the page.** Chrome searches the title and address, not the text of the page you saved.
- **A folder name.** Searching for `Databases` shows the folder but not the bookmarks inside it. Typing the folder and a title together finds nothing.
- **Another profile.** Each Chrome profile has its own bookmarks. Click your picture at the top right to check which one is open.
- **It was deleted.** Before you change any other bookmark, see [how to recover deleted Chrome bookmarks](/blog/recover-deleted-chrome-bookmarks).

## Search inside one folder

Neither box can do this. We opened a folder and searched for a bookmark stored somewhere else, and both boxes still showed it.

For a small folder, search for the folder's name, open it and look through the list. For a big one, use the script below.

## Find a bookmark by date

Chrome saves the date you added each bookmark, but neither view shows it. The side panel can sort by it: open the sorting menu above the list and choose **Sort by newest** or **Sort by oldest**. The order also applies to search results, so you can type a site such as `github.com` and see your oldest bookmark from it first.

To search a range of dates, or a folder and a title together, you can ask Chrome for the list yourself. This needs a computer:

1. Open the bookmark manager. The script works only on that page.
2. Press `F12`, or `Cmd+Option+I` on a Mac, and choose **Console**.
3. Change the words and dates in the script below, then paste it and press `Enter`.

```js
chrome.bookmarks.getTree().then(([root]) => {
  const words = `postgres`;
  const from = '2024-01-01';
  const to = '2024-12-31';

  const rows = [];
  const visit = (node, folder) => {
    if (node.url) {
      const added = new Date(node.dateAdded).toLocaleDateString('sv');
      const text = `${node.title} ${node.url} ${folder}`.toLowerCase();
      const found = words.toLowerCase().split(' ').every((word) => text.includes(word));
      if (found && added >= from && added <= to) {
        rows.push({ added, title: node.title, folder, url: node.url });
      }
      return;
    }
    const path = [folder, node.title].filter(Boolean).join(' / ');
    node.children.forEach((child) => visit(child, path));
  };
  visit(root, '');
  console.table(rows.sort((a, b) => a.added.localeCompare(b.added)));
});
```

You get a table with the date, title, folder and address of each match, oldest first. Delete the word between the backticks to list everything from those dates.

To get your bookmarks as a spreadsheet instead, export them and use our [bookmarks HTML to CSV converter](/tools/bookmarks-html-to-csv). It runs in your browser and does not upload the file.

The script only reads your bookmarks and sends nothing anywhere. It uses Chrome's own [bookmarks API](https://developer.chrome.com/docs/extensions/reference/api/bookmarks). The first time you paste into the console, Chrome may ask you to type [`allow pasting`](https://developer.chrome.com/blog/self-xss). That warning is there for a good reason, so never paste code you don't understand.

## On your phone

On Android, open your bookmarks from the three-dot menu and use the search bar at the top, as [Google's help page](https://support.google.com/chrome/answer/188842?hl=en&co=GENIE.Platform%3DAndroid) describes. We tested only the desktop version.

## When it might not be a Chrome bookmark

You may have starred the project on GitHub, [bookmarked the post on X](/blog/search-x-bookmarks) or [saved it on Reddit](/blog/search-reddit-saved-posts). Then no Chrome search will find it.

We make SavedTrail for that. [Create an account](/sign-up), add the [Chrome extension](https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid) and turn on bookmark sync. It copies your bookmarks into a private library and adds new ones while Chrome is open. GitHub stars, Raindrop bookmarks and X bookmarks can go in the same place.

It skips bookmarklets, Chrome's own pages, very long addresses and links that look private. If you delete a bookmark in Chrome, the copy stays in SavedTrail until you delete it there.

We ran the same test bookmarks through its word search, with matching by meaning turned off:

- Folder names become tags, so `postgres checkpoints` found "Checkpoints explained" in the "Postgres tuning" folder.
- The original date is kept, and `2024-03` found the bookmark added in March 2024.
- `tomatos` found the tomato recipe, because SavedTrail ignores many word endings. It does not correct other typos, such as `tomatto`.
- `creme` missed "Crème brûlée" there too.

The live version also matches by meaning, so you can describe a page in your own words, or [let an AI agent search for you](/docs/mcp).

The extension sends the address, title, folder names and date of each bookmark, not the text of the page. To make a page's text searchable, open it and save it with the extension, which keeps up to 10,000 characters.

To match by meaning, SavedTrail sends the words you search for, and the titles, links, tags, notes and saved text of your bookmarks, to OpenRouter, which passes them to OpenAI. YouTube links are left out. The [privacy policy](/privacy) has the details.

Stay with Chrome's own search if everything you save is a Chrome bookmark and you usually remember a word from the title.

If the thing you lost was a repository, see [how to search your GitHub stars](/blog/search-github-stars). For a video, see [how to search within a YouTube playlist](/blog/search-youtube-playlist).

## How we tested

We used Chrome for Testing 159, the same version as the stable release that week, with a new profile and eight made-up bookmarks, six of them in folders. We opened the bookmark manager and side panel pages directly and read the results, then checked the search code those pages load. The manager gave the same results in the Chrome 161 beta. We did not test the address bar search; those steps come from [Google's help page](https://support.google.com/chrome/answer/188842?hl=en&co=GENIE.Platform%3DDesktop). For SavedTrail, we ran the published extension's import code against a local copy of the app.
