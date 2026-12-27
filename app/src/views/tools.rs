//! Free tools that run entirely in the visitor's browser. Files people open here
//! must never reach the server, analytics or error reports: `assets/sentry.js`
//! skips `/tools/`, and `assets/analytics.js` records only page views and that a
//! file was downloaded.

use super::SITE_NAME;
use crate::AppState;
use maud::{Markup, html};

pub const BOOKMARKS_CSV: &str = "/tools/bookmarks-html-to-csv";
/// Listed in the sitemap, IndexNow, social cards and structured data.
pub const PAGES: &[(&str, &str, &str)] = &[(
    BOOKMARKS_CSV,
    "Bookmarks HTML to CSV converter",
    "Turn a bookmarks HTML file from Chrome, Firefox or another browser into a CSV with folders and dates. Search it here first. The file stays on your computer.",
)];
pub const PATHS: [&str; 1] = [PAGES[0].0];

pub fn bookmarks_csv(state: &AppState) -> Markup {
    html! {
        article class="page tool" {
            header class="tool-head" {
                h1 { "Convert bookmarks HTML to CSV" }
                p class="lede" {
                    "Choose the bookmarks file you exported from your browser. You get a spreadsheet file with the title, address, folder and date of every bookmark."
                }
            }
            section class="tool-box" data-bookmarks-csv aria-label="Converter" {
                noscript { p { "This converter runs in your browser and needs JavaScript." } }
                div class="tool-pick" {
                    label for="bookmarks-file" { "Bookmarks HTML file" }
                    input id="bookmarks-file" type="file" accept=".html,.htm,text/html" data-file;
                    p class="muted small" { "Or drop it here. The file is read on your computer and is not uploaded." }
                }
                p class="tool-status" data-status role="status" {}
                div class="tool-results" data-results hidden {
                    div class="tool-actions" {
                        label class="visually-hidden" for="bookmarks-search" { "Filter bookmarks" }
                        input id="bookmarks-search" type="search" placeholder="Filter by title, address, folder or date" autocomplete="off" data-search;
                        button class="btn btn-primary" type="button" data-download { "Download CSV" }
                    }
                    label class="tool-check" data-repeated-label { input type="checkbox" data-repeated; "Only links saved more than once" }
                    div class="tool-table" tabindex="0" role="region" aria-label="Bookmarks" {
                        table {
                            thead { tr { th scope="col" { "Bookmark" } th scope="col" { "Folder" } th scope="col" { "Added" } } }
                            tbody data-rows {}
                        }
                    }
                    p class="muted small" data-shown role="status" {}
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
                p { "Other browsers and bookmark apps often export the same kind of HTML file. If yours has links in it, it should open here." }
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
                p { "If you type in the filter first, the CSV has only the bookmarks that match. That is a quick way to get one folder, one site or one month, such as " code { "2024-03" } "." }
                h2 { "Things that look wrong but are not" }
                ul {
                    li {
                        strong { "Some bookmarks have no folder. " }
                        "In Chrome, they come from “Other bookmarks” or “Mobile bookmarks”. Chrome writes those two folders into the file without their names. Folders you made inside them keep theirs. Firefox does the same with “Bookmarks Menu”."
                    }
                    li {
                        strong { "Some titles start with an apostrophe. " }
                        "We add it when a title starts with " code { "=" } ", " code { "+" } ", " code { "-" } " or " code { "@" }
                        ". A spreadsheet can run such text as a formula."
                    }
                    li {
                        strong { "Some rows start with " code { "javascript:" } " or " code { "place:" } ". " }
                        "The first kind is a bookmarklet and the second is a saved search from Firefox. Delete the rows if you do not need them."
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
                    "The names, addresses and folders in your file never leave this page. We count visits to the page and how often someone downloads a CSV, as the " a href="/privacy" { "privacy policy" } " describes."
                }
            }
        }
        script defer src=(state.asset_url("bookmarks-csv.js")) {}
    }
}
