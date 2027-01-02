use crate::blog::{Blog, Post};
use maud::{Markup, html};

pub fn index(blog: &Blog) -> Markup {
    html! {
        section class="page blog" {
            header class="blog-heading" {
                p class="eyebrow" { (super::SITE_NAME) " blog" }
                h1 { "Find what you saved" }
                p class="lede" { (crate::blog::DESCRIPTION) }
                a class="blog-feed" href="/blog/rss.xml" { "Subscribe via RSS" }
            }
            @if blog.posts.is_empty() {
                p class="muted" { "The first post is on its way." }
            }
            @for post in &blog.posts {
                article class="blog-entry" {
                    (byline(post))
                    h2 { a href=(post.path) { (post.title) } }
                    p class="muted" { (post.description) }
                    a class="blog-read" href=(post.path) aria-label={ "Read " (post.title) } { "Read article →" }
                }
            }
        }
    }
}

/// `signed_in` readers already have a library, so they get no sign-up button.
pub fn article(post: &Post, signed_in: bool) -> Markup {
    html! {
        article class="page blog" {
            a class="blog-back" href="/blog" { "← All posts" }
            header class="blog-heading" {
                (byline(post))
                h1 { (post.title) }
                p class="lede" { (post.description) }
            }
            div class="prose" { (&post.body) }
            @if cfg!(feature = "auth") && !signed_in {
                aside class="blog-next" aria-labelledby="blog-next" {
                    h2 id="blog-next" { "Find it again, wherever you saved it" }
                    p { (post.next_step) }
                    a class="btn btn-primary btn-lg" href="/sign-up" { "Create an account" }
                }
            }
            footer class="blog-end" {
                a href="/blog" { "← All posts" }
                a href="/blog/rss.xml" { "Subscribe via RSS" }
            }
        }
    }
}

fn byline(post: &Post) -> Markup {
    html! {
        p class="blog-meta" {
            time datetime=(post.date) { (post.display_date) }
            " · " (post.author)
            @if let (Some(date), Some(shown)) = (post.updated, &post.display_updated) {
                " · Updated " time datetime=(date) { (shown) }
            }
        }
    }
}
