+++
title = "How to recover deleted Chrome bookmarks"
slug = "recover-deleted-chrome-bookmarks"
description = "Undo a deleted Chrome bookmark, or bring it back from Chrome's hidden backup file. Tested steps, including why renaming Bookmarks.bak can fail."
author = "SavedTrail"
date = "2026-12-28"
next_step = "Add our Chrome extension and turn on bookmark sync before you lose another one. If you delete a synced bookmark in Chrome, its copy stays in SavedTrail."
+++

If you have not closed Chrome since you deleted the bookmark, open the bookmark manager with `Ctrl+Shift+O` on Windows or Linux, or `Cmd+Option+B` on a Mac. Click an empty part of the page and press `Ctrl+Z`, or `Cmd+Z` on a Mac.

If you have closed Chrome, stop before you add, edit or open any bookmark. Chrome often keeps one older copy of your bookmarks on your computer, and the next change replaces it.

Google's [help page](https://support.google.com/chrome/answer/188842?hl=en&co=GENIE.Platform%3DDesktop) says you can't get a deleted bookmark back. We tested it on December 28, 2026, on a computer with no Google account signed in, and got deleted bookmarks back.

If you are signed in to Chrome, the bookmark may be saved in your Google Account instead. Chrome makes no backup file for those, so try undo first.

## Undo works until Chrome closes

We deleted bookmarks in Chrome 159 and 161 and pressed `Ctrl+Z` in the bookmark manager:

- A deleted folder came back with everything in it, in the same order and with the original dates.
- After three separate deletions, pressing it three times brought back all three.
- It worked in a bookmark manager tab we opened after the deletion.
- It takes back your latest change first. If you changed other bookmarks after the deletion, those changes are undone before it.
- After closing and reopening Chrome, it did nothing.

## Save the backup before it is replaced

Chrome copies your bookmarks file the first time your bookmarks change after it starts. The copy has the same name with `.bak` at the end. It holds your bookmarks as they were before that change, so a bookmark you just deleted is usually still in it.

There is only one copy. This is what happened to it after we deleted a bookmark and closed Chrome:

| What we did next | Deleted bookmark still in the backup? |
| --- | --- |
| Reopened Chrome and closed it again | Yes |
| Visited a page that was not bookmarked | Yes |
| Opened a bookmark from the bookmark manager | No |
| Added a new bookmark | No |

Chrome 159, 161 and 162 all did the same. Opening a bookmark counts as a change because Chrome records when you last used it.

So copy the files somewhere safe first. If Chrome is closed, leave it closed. If it is open, you can copy them while it runs.

1. Open your Chrome profile folder. These are the [usual places](https://chromium.googlesource.com/chromium/src/+/main/docs/user_data_dir.md):
   - Windows: `%LOCALAPPDATA%\Google\Chrome\User Data\Default`
   - Mac: `~/Library/Application Support/Google/Chrome/Default`
   - Linux: `~/.config/google-chrome/Default`
2. If you use several Chrome profiles, the folder may be called `Profile 1` or similar. With Chrome open, `chrome://version` shows the right one next to **Profile Path**.
3. Copy every file with `Bookmarks` in its name to a new folder on your desktop.

If you have a `Bookmarks.bak` file, open the copy in a text editor and search for a word from the title. That tells you whether the bookmark is in it. `EncryptedBookmarks2.bak` cannot be read this way.

## Why renaming Bookmarks.bak may not work

The usual advice is to delete `Bookmarks` and rename `Bookmarks.bak` to take its place. That can now fail without any message.

Chrome is moving to an encrypted bookmarks file called `EncryptedBookmarks2`. When Chrome reads that one first, it ignores the file you renamed and then writes over it. We deleted a bookmark, closed Chrome and tried both methods with each of the four settings in [Chrome's source code](https://chromium.googlesource.com/chromium/src/+/refs/tags/161.0.8219.4/components/bookmarks/common/bookmark_features.cc):

| How Chrome stores bookmarks | Rename only `Bookmarks.bak` | Steps below |
| --- | --- | --- |
| Plain file only | Restored | Restored |
| Both files, reads the plain one | Restored | Restored |
| Both files, reads the encrypted one | Not restored | Restored |
| Encrypted file only | There is no `Bookmarks.bak` | Restored |

The second row is the built-in setting in Chrome 159, the current stable version. The third is the built-in setting in 161, now in beta. Google can change this setting remotely, so your version number does not tell you which row you are in. The steps below worked in all four.

## Restore bookmarks from the backup

This puts your bookmarks back as they were when the backup was made. Anything you added or edited since then will be missing, which is why you export a file first. Copy the files as described above before you start, and keep these steps open on your phone, because you will close Chrome.

1. In the bookmark manager, open the three-dot menu and choose **Export bookmarks**. This file has your bookmarks as they are now.
2. If you are signed in to Chrome, disconnect from the internet.
3. Quit Chrome completely. On a Mac, press `Cmd+Q`. On Windows, also check for a Chrome icon near the clock.
4. Make a new, empty folder on your desktop. **Move** these files into it from the profile folder. Some may not exist:
   - `Bookmarks`
   - `Bookmarks.bak`
   - `EncryptedBookmarks2`
   - `EncryptedBookmarks2.bak`
5. From the copies you made earlier, put **one** file into the profile folder:
   - If you have `Bookmarks.bak`, copy it there and rename it `Bookmarks`.
   - If you don't, copy `EncryptedBookmarks2.bak` there and rename it `EncryptedBookmarks2`.
6. Open Chrome and look for the bookmark.
7. Export your bookmarks again, to a second file. This one has the restored bookmarks.
8. Reconnect to the internet.

Moving the encrypted file out of the way matters. When it is missing, Chrome reads the plain file and makes a new encrypted one from it.

If the result is worse than before, quit Chrome, delete the new bookmarks files and put back the ones you moved.

Steps 2 and 7 are there because of sync. Google's copy already has the deletion, so Chrome may remove the bookmark again once you are online. We had no Google account in the test, so we could not check. If it happens, use the second exported file: open the three-dot menu, choose **Bookmarks and lists**, then **Import bookmarks and settings**.

## When there is no backup to use

**The bookmark was saved in your Google Account.** When you are signed in, Chrome [saves new bookmarks there](https://support.google.com/chrome/answer/165139?hl=en). It can keep them in separate files named `AccountBookmarks` or `EncryptedAccountBookmarks2`. Chrome's [source code](https://chromium.googlesource.com/chromium/src/+/refs/tags/159.0.8154.112/components/bookmarks/browser/bookmark_storage.cc) makes no `.bak` copy of those. If you see one of these files, a missing bookmark may have been in it.

**You added and deleted it without closing Chrome in between.** It was never in the backup. Undo is the only quick way back.

**The backup was already replaced.** Sync may do this too, because its changes are saved in the same way. Look for an older copy of the profile folder. If you use Time Machine on a Mac, you can [open an earlier version of the folder](https://support.apple.com/guide/mac-help/recover-files-lost-mac-time-machine-mh11422/mac). Other backup programs help only if they include that folder. Take all the bookmarks files from the same date, and put them back with Chrome closed.

**You only need one page.** Type `@history` in the address bar, press `Tab` and enter a word from the title. Chrome's history [goes back 90 days](https://support.google.com/chrome/answer/95589?hl=en&co=GENIE.Platform%3DDesktop), so this works if you visited the page recently.

**It was on your phone.** Google says an iPhone or iPad [shows an undo prompt](https://support.google.com/chrome/answer/188842?hl=en&co=GENIE.Platform%3DiOS) right after you delete a bookmark. Its [Android page](https://support.google.com/chrome/answer/188842?hl=en&co=GENIE.Platform%3DAndroid) says you can't get one back. We did not test phones.

## Check that it was really deleted

A bookmark can look deleted when it is only out of sight:

- The bookmarks bar may be hidden. Press `Ctrl+Shift+B`, or `Cmd+Shift+B` on a Mac.
- You may be in another Chrome profile. Click your picture at the top right.
- Your search may not match the title. Chrome's two search boxes work differently, and we explain both in [how to search Chrome bookmarks](/blog/search-chrome-bookmarks).

## Keep a copy for next time

Sync is not a backup, because it passes your deletions on to your other devices. A file is safer. In the bookmark manager, open the three-dot menu and choose **Export bookmarks**, then keep the file outside Chrome. To read it as a spreadsheet, use our [bookmarks HTML to CSV converter](/tools/bookmarks-html-to-csv). It runs in your browser and does not upload the file.

We also make SavedTrail, a private library for things you save in different apps. [Create an account](/sign-up), add the [Chrome extension](https://chromewebstore.google.com/detail/savedtrail/gnijbfgbelkppajeeemjecmpcjmknoid) and turn on bookmark sync. It copies most of your bookmarks and adds new ones while Chrome is open. It skips bookmarklets, Chrome's own pages and links that look private. If you later delete one in Chrome, the copy stays in SavedTrail until you delete it there.

It cannot bring back a bookmark you deleted before you turned sync on, and it does not put bookmarks back into Chrome. You would open the link from SavedTrail and save it again. If all you want is a backup, the exported file is enough.

## How we tested

We used Chrome for Testing 159, 161 and 162 on Linux, with new profiles and five made-up bookmarks. We deleted bookmarks, closed Chrome, changed the files and checked what Chrome showed when it opened again. We ran the restore steps with all four storage settings in all three versions. We also ran them with a missing encrypted backup, and with two backups of different ages. They worked every time.

We did not test Windows, Mac, phones or a signed-in Chrome. The encrypted files may not open on another computer or user account, so restore them where they were made.
