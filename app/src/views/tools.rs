//! Free tools that run in the visitor's browser. Files people open and names they
//! type here must never reach the server, analytics or error reports:
//! `assets/sentry.js` skips `/tools/`, and `assets/analytics.js` records visits and
//! that a file was downloaded, never its name or contents.

use super::SITE_NAME;
use crate::AppState;
use maud::{Markup, html};

/// The page that lists the tools. It is not a tool itself, so it stays out of `PAGES`.
pub const HUB: (&str, &str, &str) = (
    "/tools",
    "Free bookmark tools",
    "Turn a browser bookmarks file into a CSV, or export GitHub stars or a YouTube playlist. They run in your browser, with no account.",
);
pub const BOOKMARKS_CSV: &str = "/tools/bookmarks-html-to-csv";
pub const GITHUB_STARS: &str = "/tools/github-stars-export";
pub const YOUTUBE_PLAYLIST: &str = "/tools/youtube-playlist-export";
/// Listed on the hub and, with it, in the sitemap, IndexNow, social cards and structured data.
pub const PAGES: &[(&str, &str, &str)] = &[
    (
        BOOKMARKS_CSV,
        "Bookmarks HTML to CSV converter",
        "Turn a bookmarks HTML file from Chrome, Firefox or another browser into a CSV with folders and dates. The file stays on your device.",
    ),
    (
        GITHUB_STARS,
        "Export GitHub stars to CSV or Markdown",
        "Type a GitHub username and download its public stars as CSV or Markdown, with topics and the date of each star. No sign-in or token.",
    ),
    (
        YOUTUBE_PLAYLIST,
        "Export a YouTube playlist to CSV or text",
        "Copy a playlist's page on YouTube and paste it here. Search the list, then download it as CSV or text. No extension, sign-in or API key.",
    ),
];
pub const PATHS: [&str; 4] = [HUB.0, PAGES[0].0, PAGES[1].0, PAGES[2].0];

pub fn hub() -> Markup {
    html! {
        article class="page tool" {
            header class="tool-head" {
                h1 { (HUB.1) }
                p class="lede" { "Get your saved links into a file you can filter, keep and open elsewhere. No account needed." }
            }
            section class="tool-list" aria-label="Tools" {
                (entry(BOOKMARKS_CSV, "Bookmarks HTML to CSV", html! {
                    "Choose the bookmarks file you exported from Chrome, Firefox or another browser. You see each bookmark with its folder and date, can list links saved more than once, and can download a CSV."
                }))
                (entry(GITHUB_STARS, "GitHub stars to CSV or Markdown", html! {
                    "Type a GitHub username. You get its public stars with topics, language and the date of each star, as a spreadsheet file or a list for your notes."
                }))
                (entry(YOUTUBE_PLAYLIST, "YouTube playlist to CSV or text", html! {
                    "Copy a playlist's page on YouTube and paste it. You get the videos with their channel, length and link, in a list you can search and download."
                }))
            }
            div class="prose" {
                h2 { "What leaves your browser" }
                p {
                    "Your bookmarks file and the playlist you paste are read on your device and are not uploaded. For GitHub stars, your browser asks GitHub directly, so GitHub sees the username and we do not. We record visits, clicks on sign-up links and that a file was downloaded, never what is in it."
                }
                @if cfg!(feature = "blog") {
                    h2 { "If you only want to find something" }
                    p { "You may not need a file. Our guides show how to search in each place:" }
                    ul {
                        li { strong { "Chrome. " } a href="/blog/search-chrome-bookmarks" { "Search your bookmarks" } ", also by date and folder, or " a href="/blog/recover-deleted-chrome-bookmarks" { "recover deleted ones" } "." }
                        li { strong { "GitHub. " } a href="/blog/search-github-stars" { "See and search your stars" } ", including the README text." }
                        li { strong { "Reddit. " } a href="/blog/search-reddit-saved-posts" { "Find a saved post" } ", and search the data file you can request from Reddit." }
                        li { strong { "X. " } a href="/blog/search-x-bookmarks" { "See where your bookmarks went" } " and how to search them, or " a href="/blog/export-x-bookmarks" { "export them to a CSV file" } "." }
                        li { strong { "YouTube. " } a href="/blog/search-youtube-playlist" { "Search within a playlist" } " without copying it." }
                        li { strong { "Raindrop. " } a href="/blog/search-raindrop-bookmarks" { "See what the free and Pro plans search" } "." }
                    }
                }
                @if cfg!(feature = "auth") {
                    h2 { "One search instead of files" }
                    p {
                        "A file is a snapshot. We also make " (SITE_NAME)
                        ", a private library where you can search your GitHub stars, Raindrop, Chrome and X bookmarks and Reddit saved posts together. "
                        a href="/sign-up" { "Create an account" }
                        @if cfg!(feature = "docs") { " or see " a href="/docs/getting-started" { "how to set it up" } }
                        "."
                    }
                }
            }
        }
    }
}

fn entry(path: &str, name: &str, text: Markup) -> Markup {
    html! {
        div class="tool-entry" {
            h2 { a href=(path) { (name) } }
            p class="muted" { (text) }
        }
    }
}

fn back() -> Markup {
    html! { a class="blog-back" href=(HUB.0) { "← Free tools" } }
}

pub fn bookmarks_csv(state: &AppState) -> Markup {
    html! {
        article class="page tool" {
            header class="tool-head" {
                (back())
                h1 { "Convert bookmarks HTML to CSV" }
                p class="lede" {
                    "Choose the bookmarks file you exported from your browser. You get a spreadsheet file with the title, address, folder and date of every bookmark."
                }
            }
            section class="tool-box" data-bookmarks-csv aria-label="Converter" {
                p class="tool-off" { "This converter runs in your browser and needs JavaScript. If you have it turned on, reload the page." }
                div class="tool-pick" {
                    label for="bookmarks-file" { "Bookmarks HTML file" }
                    input id="bookmarks-file" type="file" accept=".html,.htm,text/html" data-file;
                    p class="muted small" { "Or drop it here. The file is read on your device and is not uploaded." }
                }
                p class="tool-status" data-status role="status" {}
                div class="tool-results" data-results hidden {
                    label class="tool-filter" for="bookmarks-search" { "Filter by title, address, folder or date" }
                    div class="tool-actions" {
                        input id="bookmarks-search" type="search" autocomplete="off" data-search;
                        button class="btn btn-primary" type="button" data-download { "Download CSV" }
                    }
                    label class="tool-check" data-repeated-label { input type="checkbox" data-repeated; "Only links saved more than once" }
                    div class="tool-table" tabindex="0" role="region" aria-label="Bookmarks" {
                        table {
                            thead { tr { th scope="col" { "Bookmark" } th scope="col" { "Folder" } th scope="col" { "Added" } } }
                            tbody data-rows {}
                        }
                    }
                    p class="muted small" { span data-shown role="status" {} " Links open in a new tab." }
                }
            }
            div class="prose" {
                h2 { "Get the HTML file from your browser" }
                ul {
                    li {
                        strong { "Chrome. " }
                        "Open the bookmark manager with " code { "Ctrl+Shift+O" } ", or " code { "Cmd+Option+B" }
                        " on a Mac. Click the three-dot menu in its top right corner, then " strong { "Export bookmarks" } "."
                    }
                    li {
                        strong { "Firefox. " }
                        "Open the bookmarks library with " code { "Ctrl+Shift+O" } ", or " code { "Cmd+Shift+O" }
                        " on a Mac. Click " strong { "Import and Backup" } ", then " strong { "Export Bookmarks to HTML" } "."
                    }
                }
                p { "Other browsers and bookmark apps often export the same kind of HTML file. We tested files in the Chrome and Firefox formats. If another file has links in it, it should open here too, but check a few rows." }
                h2 { "What is in the CSV" }
                p { "Each bookmark is one row:" }
                pre {
                    code {
                        "Title,URL,Folder,Date added\n"
                        "Checkpoints explained,https://example.org/wal,Bookmarks bar > Databases,2024-03-05 14:22:01"
                    }
                }
                ul {
                    li { strong { "Folder" } " is the full path, from the outermost folder to the one the bookmark is in." }
                    li { strong { "Date added" } " uses your computer's time zone. It is empty if the file has no date for that bookmark." }
                    li { strong { "Tags" } " and " strong { "Notes" } " are added as columns when your file has any. Firefox exports tags. Chrome has none." }
                }
                p { "If you type in the filter first, the CSV has only the bookmarks that match. That is a quick way to get one folder, one site or one month, such as " code { "2024-03" } ". Look through the list first, because the filter finds your words in any column." }
                h2 { "Things that look wrong but are not" }
                ul {
                    li {
                        strong { "Some bookmarks have no folder. " }
                        "In Chrome, they come from “Other bookmarks” or “Mobile bookmarks”. Chrome writes those two folders into the file without their names. Folders you made inside them keep theirs. Firefox does the same with “Bookmarks Menu”."
                    }
                    li {
                        strong { "Some cells start with an apostrophe. " }
                        "We add it when the text starts with " code { "=" } ", " code { "+" } ", " code { "-" } " or " code { "@" }
                        ". A spreadsheet can run such text as a formula."
                    }
                    li {
                        strong { "Some addresses start with " code { "javascript:" } " or " code { "place:" } ". " }
                        "The first kind is a bookmark that runs a small script. The second is a saved search from Firefox. Delete the rows if you do not need them."
                    }
                }
                h2 { "Find links you saved twice" }
                p {
                    "Tick " strong { "Only links saved more than once" } " to list them with their folders. Two bookmarks count as the same only if the whole address is identical, so "
                    code { "example.com/page" } " and " code { "example.com/page?ref=mail" } " count as two. This page cannot delete anything from your browser."
                }
                h2 { "Going back to HTML" }
                p {
                    "Keep the HTML file. Chrome and Firefox import bookmarks from HTML, not from this CSV. Browser extras such as icons and Firefox keywords are not in the CSV either."
                }
                h2 { "If you only want to find something" }
                p {
                    "You may not need a spreadsheet. For one lost page, "
                    @if cfg!(feature = "blog") {
                        a href="/blog/search-chrome-bookmarks" { "search Chrome's own bookmarks" } " first."
                    } @else { "search your browser's own bookmarks first." }
                }
                @if cfg!(feature = "auth") {
                    p {
                        "We also make " (SITE_NAME) ", a private library that searches bookmarks from several places at once. It cannot import this HTML or CSV file. Instead, its Chrome extension copies your Chrome bookmarks and adds new ones, next to your "
                        @if cfg!(feature = "blog") {
                            a href="/blog/search-github-stars" { "GitHub stars" } ", " a href="/blog/search-reddit-saved-posts" { "Reddit saved posts" } " and " a href="/blog/search-x-bookmarks" { "X bookmarks" }
                        } @else { "GitHub stars, Reddit saved posts and X bookmarks" }
                        ". " a href="/sign-up" { "Create an account" }
                        @if cfg!(feature = "docs") { " or see " a href="/docs/getting-started" { "how to set it up" } }
                        "."
                    }
                }
                h2 { "What we record" }
                p {
                    "The names, addresses and folders in your file never leave this page. We record visits, page speed, clicks on sign-up links and that a CSV was downloaded. If you are signed in, these are linked to your account. The " a href="/privacy" { "privacy policy" } " has more."
                }
            }
        }
        script defer src=(state.asset_url("bookmarks-csv.js")) {}
    }
}

/// The visitor's browser asks GitHub directly, so GitHub's limit counts against
/// their connection and we never see the username.
pub fn github_stars(state: &AppState) -> Markup {
    html! {
        article class="page tool" {
            header class="tool-head" {
                (back())
                h1 { "Export your GitHub stars" }
                p class="lede" {
                    "Type a GitHub username. You get a file with every public repository it starred, newest first. No sign-in and no access token."
                }
            }
            section class="tool-box" data-github-stars aria-label="Export" {
                p class="tool-off" { "This tool runs in your browser and needs JavaScript. If you have it turned on, reload the page." }
                form class="tool-pick" data-form {
                    label for="github-user" { "GitHub username" }
                    div class="tool-actions" {
                        input id="github-user" type="text" placeholder="octocat" autocomplete="off" autocapitalize="none" spellcheck="false" required data-user;
                        button class="btn btn-primary" type="submit" { "Get stars" }
                    }
                    p class="muted small" { "Your browser asks GitHub directly. We do not receive the username or the list." }
                }
                p class="tool-status" data-status role="status" tabindex="-1" {}
                button class="btn" type="button" data-more hidden { "Load the rest" }
                div class="tool-results" data-results hidden {
                    label class="tool-filter" for="stars-search" { "Filter by name, description, topic, language or date starred" }
                    div class="tool-actions" {
                        input id="stars-search" type="search" autocomplete="off" data-search;
                        button class="btn btn-primary" type="button" data-download="csv" { "Download CSV" }
                        button class="btn" type="button" data-download="md" { "Download Markdown" }
                    }
                    div class="tool-table" tabindex="0" role="region" aria-label="Starred repositories" {
                        table {
                            thead { tr { th scope="col" { "Repository" } th scope="col" { "Language" } th scope="col" { "Starred" } } }
                            tbody data-rows {}
                        }
                    }
                    p class="muted small" { span data-shown role="status" {} " Links open in a new tab." }
                }
            }
            div class="prose" {
                h2 { "What is in the files" }
                p { "The CSV opens in a spreadsheet. Each repository is one row:" }
                pre {
                    code {
                        "Repository,URL,Description,Topics,Language,Stars,Starred on,Last push,Archived\n"
                        "example/wal-tools,https://github.com/example/wal-tools,Read Postgres WAL files,\"postgres, wal\",Rust,1204,2024-03-05,2026-11-30,no"
                    }
                }
                p { "The Markdown file is a list for your notes:" }
                pre {
                    code { "- [example/wal-tools](https://github.com/example/wal-tools): Read Postgres WAL files (starred 2024-03-05)" }
                }
                p {
                    "If you type in the filter first, both files have only the repositories that match. Try a topic, or a month such as "
                    code { "2024-03" } ". Dates are in UTC."
                }
                h2 { "What it cannot export" }
                ul {
                    li { strong { "Private repositories. " } "GitHub shows only public stars to someone who is not signed in." }
                    li {
                        strong { "Stars of a private profile. " }
                        "GitHub hides them from everyone else, and this tool asks without signing in. Use the GitHub CLI instead, as described below, or make your profile public first."
                    }
                    li { strong { "Your star lists. " } "The part of GitHub's API we use does not say which list a repository is in." }
                    li { strong { "README text. " } "Descriptions and topics are included. READMEs are not." }
                }
                h2 { "More than 6,000 stars" }
                p {
                    "GitHub allows "
                    a href="https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api" { "60 requests an hour" }
                    " without sign-in, and each request brings up to 100 stars. Everyone on your internet connection shares that limit. If it runs out, you can download what has loaded, or keep the page open and click " strong { "Load the rest" } " when the hour is over. If you remove stars while the list loads, start again, because some can be skipped."
                }
                p {
                    "For a very long list, a private profile or private repositories, "
                    @if cfg!(feature = "blog") {
                        a href="/blog/search-github-stars" { "use the GitHub CLI command in our guide" } ". It signs in as you, and GitHub then allows 5,000 requests an hour."
                    } @else { "use the GitHub CLI. It signs in as you, and GitHub then allows 5,000 requests an hour." }
                }
                h2 { "If you only want to find one repository" }
                p {
                    "You may not need a file. Open your stars on GitHub and add " code { "in:readme" } " to your search to look inside READMEs too."
                    @if cfg!(feature = "blog") { " " a href="/blog/search-github-stars" { "How to search your GitHub stars" } " has the filters we tested." }
                }
                @if cfg!(feature = "auth") {
                    p {
                        "This file is a snapshot: it will not include what you star tomorrow. We also make " (SITE_NAME)
                        ", a private library that imports your public stars with their README text and checks for new ones every day. You can search them there next to your other bookmarks, or let your AI agent do it. "
                        a href="/sign-up" { "Create an account" }
                        @if cfg!(feature = "docs") { " or see " a href="/docs/getting-started" { "how to set it up" } }
                        "."
                    }
                }
                p { "Have a bookmarks file from your browser as well? " a href=(BOOKMARKS_CSV) { "Convert it to CSV" } "." }
                h2 { "What we record" }
                p {
                    "We never receive the username you type or the repositories in the list. GitHub receives the username and your IP address, because your browser asks it for the stars. We record visits, page speed, clicks on sign-up links and that a file was downloaded. If you are signed in, these are linked to your account. The "
                    a href="/privacy" { "privacy policy" } " has more."
                }
            }
        }
        script defer src=(state.asset_url("github-stars.js")) {}
    }
}

/// The visitor copies the playlist on YouTube and pastes it here, so neither the page
/// nor our server ever asks YouTube for anything.
pub fn youtube_playlist(state: &AppState) -> Markup {
    html! {
        article class="page tool" {
            header class="tool-head" {
                (back())
                h1 { "Export a YouTube playlist" }
                p class="lede" {
                    "Copy the playlist's page on YouTube and paste it below. You get a list you can search and download, with the title, channel, length and link of each video."
                }
            }
            section class="tool-box" data-youtube-playlist aria-label="Export" {
                p class="tool-off" { "This tool runs in your browser and needs JavaScript. If you have it turned on, reload the page." }
                div class="tool-pick" {
                    label for="playlist-paste" { "Paste the copied page here" }
                    textarea id="playlist-paste" rows="3" placeholder="Click here, then press Ctrl+V or Cmd+V" autocomplete="off" spellcheck="false" data-paste {}
                    p class="muted small" { "The list is read on your device and is not uploaded." }
                }
                p class="tool-status" data-status role="status" {}
                div class="tool-results" data-results hidden {
                    label class="tool-filter" for="playlist-search" { "Search titles and channels" }
                    div class="tool-actions" {
                        input id="playlist-search" type="search" autocomplete="off" data-search;
                        button class="btn btn-primary" type="button" data-download="csv" { "Download CSV" }
                        button class="btn" type="button" data-download="txt" { "Download text" }
                    }
                    div class="tool-table tool-narrow" tabindex="0" role="region" aria-label="Videos" {
                        table {
                            thead { tr { th scope="col" { "Video" } th scope="col" { "Length" } th scope="col" { "Position" } } }
                            tbody data-rows {}
                        }
                    }
                    p class="muted small" { span data-shown role="status" {} " Links open YouTube in a new tab." }
                }
            }
            div class="prose" {
                h2 { "Copy the playlist from YouTube" }
                p { "You need a computer for this." }
                ol {
                    li { "Open the playlist's own page, the one with " code { "/playlist?list=" } " in its address." }
                    li { "Scroll down until no more videos load. YouTube loads about 100 at a time." }
                    li { "Press " code { "Ctrl+A" } ", then " code { "Ctrl+C" } ". On a Mac, use " code { "Cmd+A" } " and " code { "Cmd+C" } "." }
                    li { "Click the box above and paste." }
                }
                p {
                    "The copy includes menus and buttons too. This page picks out the videos and drops the rest. The list beside a playing video does not work, because its titles are not part of the links."
                }
                h2 { "What is in the files" }
                p { "The CSV opens in a spreadsheet. Each video is one row:" }
                pre {
                    code {
                        "Position,Title,Channel,Length,URL\n"
                        "12,Checkpoints explained,Example Databases,14:02,https://www.youtube.com/watch?v=xxxxxxxxxxx"
                    }
                }
                p { "The text file has one line per video:" }
                pre {
                    code { "12. Checkpoints explained (Example Databases) https://www.youtube.com/watch?v=xxxxxxxxxxx" }
                }
                p {
                    "If you search first, both files have only the videos that match. Some playlists, such as courses, do not show a channel under each video. The channel is then empty."
                }
                h2 { "Watch Later and private playlists" }
                p {
                    a href="https://www.youtube.com/playlist?list=WL" { "Watch Later" }
                    " has a playlist page too, so the same steps should work while you are signed in to YouTube. We tested public playlists only. Apps that use YouTube's API "
                    a href="https://developers.google.com/youtube/v3/docs/playlistItems/list" { "get an empty list for Watch Later" }
                    ". This page does not use the API or your YouTube account: it reads only what you paste."
                }
                h2 { "If videos are missing" }
                ul {
                    li { strong { "You see 100 videos of a longer playlist. " } "The rest had not loaded when you copied. Scroll to the end and copy again." }
                    li {
                        strong { "The number is lower than YouTube's. " }
                        "YouTube hides videos that were deleted or made private, but still counts them. One public playlist we tried said 209 videos and listed 147. The hidden ones are not in the copy."
                    }
                    li { strong { "Nothing is found. " } "The copy was probably plain text, which has no links. Copy from YouTube and paste here directly, not through a plain-text editor." }
                }
                p { "Keep the file if the playlist matters to you. If a video is removed later, you still have its title." }
                h2 { "If you only want to find one video" }
                p {
                    "You may not need a file. "
                    @if cfg!(feature = "blog") {
                        a href="/blog/search-youtube-playlist" { "How to search within a YouTube playlist" } " shows how to do it on YouTube."
                    } @else { "Scroll to the end of the playlist, then use your browser's own search." }
                }
                @if cfg!(feature = "auth") {
                    h2 { "Links from other places" }
                    p {
                        "We also make " (SITE_NAME)
                        ", a private library that searches your GitHub stars, Raindrop, Chrome and X bookmarks and Reddit saved posts together. It does not import YouTube playlists or this file, but you can save single video links there with a note. "
                        a href="/sign-up" { "Create an account" }
                        @if cfg!(feature = "docs") { " or see " a href="/docs/getting-started" { "how to set it up" } }
                        "."
                    }
                }
                h2 { "What we record" }
                p {
                    "The list you paste never leaves this page. We record visits, page speed, clicks on sign-up links and that a file was downloaded. If you are signed in, these are linked to your account. The "
                    a href="/privacy" { "privacy policy" } " has more."
                }
                p class="muted small" { "This tool is not made or endorsed by YouTube." }
            }
        }
        script defer src=(state.asset_url("youtube-playlist.js")) {}
    }
}
