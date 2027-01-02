+++
title = "How to export X bookmarks to a CSV file"
slug = "export-x-bookmarks"
description = "X's help pages don't show an export button for bookmarks. Two ways to save yours to a CSV: X's own API for about $1 per 1,000, or a free import."
author = "SavedTrail"
date = "2027-01-01"
next_step = "If you want to search your X bookmarks rather than keep a file, import them with our Chrome extension. Your GitHub stars, Chrome bookmarks and Reddit saved posts can go in the same library."
+++

X's help pages don't describe a way to export your bookmarks. Its [list of what is in your data download](https://help.x.com/en/managing-your-account/how-to-download-your-x-archive) doesn't mention them either, though it ends with "and more".

You can still get them into a CSV file, which opens in Excel, Google Sheets or Numbers. Here are two ways, each with a short script:

| | X's official API | SavedTrail, which we make |
| --- | --- | --- |
| Price | About $1 per 1,000 bookmarks | Free today |
| What you set up | A developer app at X and a command-line tool | An account and a Chrome extension |
| Where your bookmarks go | Straight to your computer | To our servers first, then to your computer |
| Date you saved each post | Not included | An estimate |
| Posts from private accounts | X's permission covers those you can see. Not tested | Not included |

Both need a computer with [Python 3](https://www.python.org/downloads/). If you install it from python.org on a Mac, open its folder in Applications and double-click **Install Certificates.command**, or the second script may not be able to connect.

The commands below are for a macOS or Linux terminal. On Windows, install [WSL](https://learn.microsoft.com/en-us/windows/wsl/install) first and do every terminal step inside it. We have not tried them in a normal Windows terminal. Run each script from the folder where you saved it.

If you only want to find one post, you don't need an export. See [how to search X bookmarks](/blog/search-x-bookmarks).

## Export with X's official API

This is the better choice if you don't want another company to hold a copy. X lets you read your own bookmarks through its API, a service for programs. You pay in advance with credits, and X says there is no minimum spend.

X's [price list](https://docs.x.com/x-api/getting-started/pricing) says your own bookmarks cost $0.001 each when you own the developer app, so 1,000 cost $1. Looking up your account, which the script does once, is listed at one cent. We checked those prices on January 1, 2027.

### Set up xurl

[xurl](https://docs.x.com/tools/xurl) is X's own command-line tool. It signs in for you, so the script never sees your password. It asks for wide access, though, including posting and reading your direct messages, and keeps the sign-in in a `.xurl` folder on your computer. You can remove that afterwards.

1. Create an app in the [X developer console](https://console.x.com) and buy a small amount of credit.
2. Open the app's **Keys & Tokens** tab, click **Set up** next to **User authentication settings**, and add `http://localhost:8080/callback` as the **Callback URI / Redirect URL**.
3. Install xurl. With Node.js, run `npm install -g --allow-scripts=@xdevplatform/xurl @xdevplatform/xurl`. The extra option lets npm run xurl's installer, which newer versions of npm block. X's page lists other ways.
4. Copy the client ID and client secret from the same tab into the first command below, then run all three:

```sh
xurl auth apps add my-app --client-id YOUR_CLIENT_ID --client-secret YOUR_CLIENT_SECRET
xurl auth default my-app
xurl auth oauth2 --app my-app
```

Your browser opens and asks you to allow access. Afterwards, `xurl bookmarks -n 10` should show your ten latest bookmarks.

If X answers `client-not-enrolled`, [xurl's instructions](https://github.com/xdevplatform/xurl#readme) say to move the app to the **Pay-per-use** package and the **Production** environment in the console.

### Save every page to one file

`xurl bookmarks` shows 100 posts at most. This script keeps asking for the next page until there are none left. Save it as `x_bookmarks.py`:

```python
import csv, html, json, subprocess

def x(path):
    result = subprocess.run(["xurl", path], capture_output=True, encoding="utf-8")
    try:
        reply = json.loads(result.stdout)
    except ValueError:
        reply = {}
    if result.returncode or "errors" in reply and "data" not in reply or not reply:
        raise SystemExit(f"Stopped early, the file is not complete.\n{result.stdout}{result.stderr}")
    return reply

def cell(text):
    return "'" + text if text.lstrip()[:1] in ("=", "+", "-", "@") else text

me = x("/2/users/me")["data"]["id"]
path = f"/2/users/{me}/bookmarks?max_results=100&tweet.fields=created_at,note_tweet"
count, token = 0, ""
with open("x-bookmarks.csv", "w", newline="", encoding="utf-8-sig") as file:
    out = csv.writer(file)
    out.writerow(["posted", "link", "text"])
    while True:
        page = x(path + (f"&pagination_token={token}" if token else ""))
        for post in page.get("data", []):
            long = post.get("note_tweet") or post.get("note_post") or {}
            text = html.unescape(long.get("text") or post["text"])
            posted = post.get("created_at", "")[:10]
            out.writerow([posted, f"https://x.com/i/status/{post['id']}", cell(text)])
            count += 1
        token = page.get("meta", {}).get("next_token")
        if not token:
            break
print(count, "bookmarks saved to x-bookmarks.csv")
```

Run it:

```sh
python3 x_bookmarks.py
```

The file has the date each post was published, its link and its text. Web links inside a post stay as X's short `t.co` addresses. X's documentation doesn't list a field for the day you bookmarked it. It also doesn't say how far back the list goes, so compare the count with what you expect.

Check one long post too. X's documentation uses two sets of names for the full text of long posts. The script asks with one set and can read either in the reply, but we could not see which one X sends. If a long post ends early in your file, use its link.

If it stops early, the file holds what it had read so far. If you run it again on the same day, X says it usually won't charge twice for the same post. The day ends at midnight UTC.

X also has [addresses for bookmark folders](https://docs.x.com/x-api/users/get-bookmark-folders). We have not tested them, and they are not on X's list of reads that cost $0.001.

### Remove the access

When you have your file, run this to delete the app and its sign-in from xurl:

```sh
xurl auth apps remove my-app
```

Then remove the app's access in your X settings, under the apps connected to your account.

## Export with SavedTrail

SavedTrail keeps your saves from X, GitHub, Reddit, Chrome and Raindrop in one private library you can search. It has no export button either, but a script can read your imported posts through its API. There are no paid plans today.

1. [Create an account](/sign-up) and add the [Chrome extension](https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid).
2. Sign in to X on the same computer, open your [bookmarks](https://x.com/i/bookmarks), click SavedTrail and choose **Start background import**.
3. Wait until the posts are in your library. It looks up about one post a second, so 1,000 take at least 17 minutes.
4. Create an [API key](/settings#api-keys) and copy it. Treat it like a password: it can read your library and account details. Revoke it in settings when you are done.

The [X bookmarks guide](/blog/search-x-bookmarks) explains what the extension asks for and what it reads.

Save this as `savedtrail_x.py`:

```python
import csv, json, os, urllib.request

key = os.environ["SAVEDTRAIL_API_KEY"]

def cell(text):
    return "'" + text if text.lstrip()[:1] in ("=", "+", "-", "@") else text

rows, page = [], "1"
while page:
    request = urllib.request.Request(
        f"https://savedtrail.com/api/v1/items?source=x&limit=100&page={page}",
        headers={"Authorization": f"Bearer {key}"},
    )
    with urllib.request.urlopen(request) as response:
        for item in json.load(response):
            posted = (item["published_at"] or "")[:10]
            rows.append([item["saved_at"][:10], posted, cell(item["author"]), item["url"], cell(item["content"])])
        page = response.headers.get("X-Next-Page")

with open("savedtrail-x-bookmarks.csv", "w", newline="", encoding="utf-8-sig") as file:
    csv.writer(file).writerows([["saved", "posted", "author", "link", "text"], *rows])
print(len(rows), "bookmarks saved to savedtrail-x-bookmarks.csv")
```

Run this first, then paste the key and press Enter. Nothing shows as you paste:

```sh
read -rs SAVEDTRAIL_API_KEY && export SAVEDTRAIL_API_KEY
```

Then run the script in the same window:

```sh
python3 savedtrail_x.py
```

The file has the day you saved each post, the day it was published, its author, link and text. If it ends with `401: Unauthorized`, the key is wrong or was revoked. Four things to know:

- **Saved dates are estimates.** X doesn't show when you bookmarked something, so we work it out from a number X uses to sort the list. If that number makes no sense, you get the day of the import.
- **Some posts will be missing.** If a post was deleted or its account is private, we can't look up its text, and it is left out.
- **Very long text is cut.** You get up to 10,000 characters for each post, which can shorten articles. The text can also include descriptions of its images.
- **Folders are not copied.** You get one list.

To get the text, we send each post's ID to a service called FxTwitter. SavedTrail also sends the text of your bookmarks to OpenRouter and OpenAI so you can search by meaning. The [privacy policy](/privacy) has the details. If you only wanted the file, you can delete your library or your account in [settings](/settings) afterwards.

## What about an export extension?

The Chrome Web Store has extensions that only export bookmarks. We have not tested any, so we can't recommend one. Before you add one, check three things:

- **What it can read.** Chrome shows this when you install it. Access to x.com lets an extension act as you there.
- **Where the file is made.** Look for a clear statement that your bookmarks stay on your computer.
- **Limits.** A tool may stop after a certain number of posts. Compare the count.

The same questions are fair to ask about ours. It asks for access to X when an import starts and gives it up when the import ends.

## Open the file

In Excel, double-click it. In Google Sheets, choose **File**, then **Import**. Both scripts mark the file as UTF-8 so that accents, emoji and other alphabets show correctly.

If a post starts with `=`, `+`, `-` or `@`, the scripts put an apostrophe in front, which you may see in the cell. Without it, a spreadsheet can treat the post as a formula.

Images and videos are not in the file. Each row has a link to the post, which works only while the post is online.

## How we tested

On January 1, 2027, we read X's developer documentation and price list. X's help pages did not open for us that day, so for those we rely on copies from December 2026. We did not sign in to X or spend any credit.

**X's API.** We ran xurl 1.3.4 and the script on Linux against [X's own practice server](https://github.com/xdevplatform/playground), version 1.2.2, which imitates the API with made-up data. We added 245 posts to the 3 already there. The script read three pages and saved all 248, each once. Quotes, line breaks, accents and emoji came through. Long posts were checked only with made-up replies, using both names from X's documentation. We ran the commands that add, select and remove an app, but did not sign in, and the real service may behave differently.

**SavedTrail.** We used a local copy of the app. The published extension's code read a made-up bookmark list of nine public posts, and the app looked up their text. We added 253 made-up posts straight to the database, one of them marked as unavailable. The script saved 261 of the 262 and left out the unavailable one, as it should. We have not run a full import from a real X account.
