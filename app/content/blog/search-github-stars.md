+++
title = "How to search your GitHub stars, including the READMEs"
slug = "search-github-stars"
description = "See every repository you starred on GitHub, search the list by name or README text, and export it. Includes tested filters and who can see your stars."
author = "SavedTrail"
date = "2026-12-22"
updated = "2026-12-30"
next_step = "Sign up with GitHub and SavedTrail imports your public stars with their README text. It checks for new ones every day."
+++

Open your stars page, type a word you remember and add `in:readme`:

```text
vector search in:readme
```

Without `in:readme`, GitHub checks only the repository's name, description and topics. That is why a project you know you starred can fail to show up.

## See every repository you starred

Click your profile picture on GitHub and choose **Your stars**, or go to [github.com/stars](https://github.com/stars) while signed in. The newest stars come first, 30 to a page. You can sort by **Recently active** or **Most stars** instead, and narrow the list by language or type.

Your stars are public unless you change that. Anyone can open `https://github.com/YOUR-USERNAME?tab=stars` without signing in. To hide them, [make your profile private](https://docs.github.com/en/account-and-profile/how-tos/profile-customization/setting-your-profile-to-private), which hides other activity too.

### See who starred a repository

This is a different list, and most people can no longer open it. In June 2026 GitHub [announced](https://github.blog/changelog/2026-06-30-upcoming-access-restrictions-to-public-api-endpoints-and-ui-views/) that it would limit it to a repository's admins and collaborators, because spammers were collecting the names.

If you have [write access](https://docs.github.com/en/get-started/exploring-projects-on-github/saving-repositories-with-stars#viewing-who-has-starred-a-repository) to the repository, add `/stargazers` to its address. Everyone else sees only the number of stars. When we opened that page for four well-known projects on December 30, 2026, signed out, GitHub answered "Not Found" each time.

## What the search box checks

GitHub's [help page](https://docs.github.com/en/get-started/exploring-projects-on-github/saving-repositories-with-stars#searching-starred-repositories-and-topics) says the box searches only the name of a repository or topic. We tested it on December 22, 2026 and it does more than that.

We ran 24 one-word searches on three public profiles with 2,262 to 3,140 stars each, then compared the results with GitHub's own data for every starred repository.

| Where the word was | Found by a plain search |
| --- | --- |
| Repository name, as a whole word | 146 of 146 |
| Description only | 570 of 570 |
| Owner's name only | 0 of 9 |

Three more things we learned:

- **Topics need to match in full.** In a follow-up with six of the words on one profile, a plain search found all 110 repositories that had the word as a topic. It found 8 of 53 where the word was only part of a longer topic, such as `scraping` in `web-scraping`.
- **Word endings are flexible.** A search for `database` also returned descriptions that say "databases".
- **README text is skipped.** We picked 25 starred repositories and searched for a word that appears in each README but not in the name, description or topics. A plain search found none of them. With `in:readme`, all 25 matched.

## Filters that work on your stars

The box also accepts the filters from GitHub's [repository search](https://docs.github.com/en/search-github/searching-on-github/searching-for-repositories). We checked each of these against the full list of 3,140 stars on one profile, and every result set was exact.

| Type this | To get |
| --- | --- |
| `language:rust` | Repositories mainly in Rust |
| `user:google` | Repositories from one owner |
| `stars:>50000` | Very popular projects |
| `pushed:<2016-01-01` | Projects with no recent pushes |
| `archived:true language:go` | Archived Go projects |

Use `user:` when you remember who made something, because a plain search ignores the owner.

You can combine filters with words:

```text
sqlite in:readme language:rust
```

`in:readme` replaces the usual fields instead of adding to them. To search everything at once, list them all:

```text
sqlite in:name,description,topics,readme
```

On the 3,140-star profile, that raised the results for `sqlite` from 170 to 337. Start with a plain search and widen it only if you need to.

## Find something by when you starred it

We found no filter for the date you added a star. `starred:>2024-01-01` returned nothing. The page can sort by **Recently starred**, which helps with last week but not with two years ago.

GitHub's API does return the date. Our free [GitHub stars export](/tools/github-stars-export) puts it in a CSV or Markdown file, with no sign-in, and you can filter by month before you download.

You can also do it in a terminal, which includes private repositories you starred. With the [GitHub CLI](https://cli.github.com/) installed and signed in, this saves your stars to a file with the date first:

```sh
gh api --paginate 'user/starred?per_page=100' \
  -H 'Accept: application/vnd.github.star+json' \
  --jq '.[] | [.starred_at[:10], .repo.full_name,
    (.repo.topics | join(" ")), .repo.description // ""] | @tsv' > stars.tsv
```

It took a little over a minute for 3,140 stars. On macOS or Linux, list what you starred in the first three months of 2024:

```sh
awk -F'\t' '$1 >= "2024-01-01" && $1 < "2024-04-01"' stars.tsv
```

Or search the file for a word:

```sh
grep -i sqlite stars.tsv
```

The file is a snapshot, so run the first command again to pick up new stars. It does not include README text.

## Should you use lists?

[Lists](https://docs.github.com/en/get-started/exploring-projects-on-github/saving-repositories-with-stars#organizing-starred-repositories-with-lists) let you group stars under names such as "Databases" or "To try". They suit a small set you return to often. You have to file each repository yourself, so they help less with the hundreds you starred and forgot.

## When the link might not be on GitHub

Sometimes you remember the project but not where you saved it. It could be a star, a [Chrome bookmark](/blog/search-chrome-bookmarks), a post you [saved on Reddit](/blog/search-reddit-saved-posts) or [bookmarked on X](/blog/search-x-bookmarks), or a video.

We make SavedTrail for that case. When you [sign up with GitHub](/sign-up), it imports your public stars and checks for new ones every day. It also saves README text, so one search covers names, descriptions, topics and READMEs with nothing extra to type. You can add your own note to a repository, such as "Maya suggested this for the import job", and search for that too. [Raindrop bookmarks](/blog/search-raindrop-bookmarks) can go in the same library. If the link was a video, you can also [search the playlist on YouTube](/blog/search-youtube-playlist).

You can also [connect an AI agent](/docs/mcp) and ask, "What was that Rust database I starred?"

GitHub's own page is the better choice in some cases:

- You want to filter by star count or last push. SavedTrail does not have those filters.
- You starred private repositories. SavedTrail imports public stars only.
- Everything you save is on GitHub, and `in:readme` already finds it.

SavedTrail also matches by meaning, so you can describe a project instead of guessing its words. Repositories that contain every word you typed usually come first. It skips READMEs larger than 256 KB.

## How we tested

We used GitHub's public stars pages while signed out, and compared them with the GitHub API on the same day. A name counted as a match if the word stood alone in it, for example `sqlite` in `sqlite-utils`. We checked the stars page and the list of who starred a repository again on December 30, 2026. GitHub can change how this search works, so run a quick check on a repository you know you starred.
