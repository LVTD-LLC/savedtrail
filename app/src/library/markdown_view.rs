use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use reqwest::Url;

// Allow only ordinary HTTPS image files from the bookmarked page's origin.
// README badges, signed URLs and third-party tracking pixels stay out of the reader.
fn article_image(page: &Url, dest: &str) -> Option<Url> {
    let url = Url::parse(dest).ok()?;
    let host = url.domain()?;
    let (_, extension) = url.path().rsplit_once('.')?;
    (url.scheme() == "https"
        && url.origin() == page.origin()
        && url.port().is_none()
        && host.contains('.')
        && !host.ends_with(".localhost")
        && !host.ends_with(".local")
        && url.query().is_none()
        && url.fragment().is_none()
        && safe_link(&url)
        && matches!(extension.to_ascii_lowercase().as_str(), "webp" | "png" | "jpg" | "jpeg" | "gif" | "avif"))
    .then_some(url)
}

// Collapse each image and its alt text into one escaped element. Never pass
// imported HTML through. A preview or README has no article origin.
fn markdown<'a>(source: &'a str, page: Option<&'a Url>) -> impl Iterator<Item = Event<'a>> {
    let mut depth = 0;
    let mut image = None;
    let mut alt = String::new();
    let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    Parser::new_ext(source, options).into_offset_iter().filter_map(move |(event, range)| {
        if depth > 0 {
            match event {
                Event::Start(_) => depth += 1,
                Event::End(_) => depth -= 1,
                Event::Text(ref s) | Event::Code(ref s) if image.is_some() => alt.push_str(s),
                _ => {}
            }
            if depth != 0 {
                return None;
            }
            let url: Url = image.take()?;
            let element = maud::html! {
                img loading="lazy" decoding="async" referrerpolicy="no-referrer" src=(url.as_str()) alt=(alt);
            };
            // Keep the original full-size link around legacy diagrams.
            let element = if matches!(event, Event::End(TagEnd::Link)) {
                maud::html! { a href=(url.as_str()) rel="noopener noreferrer nofollow" { (element) } }
            } else {
                element
            };
            alt.clear();
            return Some(Event::InlineHtml(element.into_string().into()));
        }
        match &event {
            Event::Html(_) | Event::InlineHtml(_) => return None,
            Event::Start(Tag::Image { dest_url, .. }) => {
                image = page.and_then(|page| article_image(page, dest_url));
                depth = 1;
                return None;
            }
            // Older extension versions saved a linked figure as a stand-alone
            // [alt text](image.webp) paragraph. Preserve ordinary inline links.
            Event::Start(Tag::Link { dest_url, .. })
                if page.is_some()
                    && (range.start == 0 || source[..range.start].ends_with("\n\n"))
                    && (range.end == source.len() || source[range.end..].starts_with("\n\n"))
                    && !source[range].starts_with("[![") =>
            {
                if let Some(url) = page.and_then(|page| article_image(page, dest_url)) {
                    image = Some(url);
                    depth = 1;
                    return None;
                }
            }
            _ => {}
        }
        Some(event)
    })
}

pub(super) fn preview(source: &str) -> String {
    plain(source).chars().take(280).collect()
}

/// Markdown as the words a reader sees: no markup, link targets, images or HTML.
pub(crate) fn plain(source: &str) -> String {
    let mut text = String::new();
    for event in markdown(source, None) {
        match event {
            Event::Text(s) | Event::Code(s) => text.push_str(&s),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableCell) => text.push(' '),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

// Older saves can contain account actions. Never activate these in the reader.
fn safe_link(url: &Url) -> bool {
    matches!(url.scheme(), "https" | "http")
        && url.username().is_empty()
        && url.password().is_none()
        && !url.query_pairs().any(|(key, _)| {
            let key = key.to_ascii_lowercase();
            matches!(
                key.as_str(),
                "auth"
                    | "authorization"
                    | "key"
                    | "code"
                    | "sig"
                    | "session"
                    | "sessionid"
                    | "sid"
                    | "apikey"
                    | "api-key"
            ) || ["token", "password", "secret", "api_key", "signature", "csrf"].iter().any(|word| key.contains(word))
        })
        && !url.fragment().is_some_and(|fragment| fragment.contains('='))
        && !url
            .path_segments()
            .into_iter()
            .flatten()
            .any(|part| matches!(part.to_ascii_lowercase().as_str(), "logout" | "signout" | "log-out" | "sign-out"))
}

pub(super) fn render(source: &str, url: Option<&Url>, github: bool) -> maud::Markup {
    let base = url
        .filter(|_| github)
        .and_then(|repo| Url::parse(&format!("{}/blob/HEAD/README.md", repo.as_str().trim_end_matches('/'))).ok())
        .filter(|url| url.scheme() == "https" && url.host_str() == Some("github.com"));
    // Keep the label of rejected links.
    let mut links = Vec::new();
    let events = markdown(source, url.filter(|_| !github)).filter_map(|event| match event {
        Event::Start(Tag::Link { dest_url, .. }) => {
            let url = Url::options().base_url(base.as_ref()).parse(&dest_url).ok().filter(safe_link);
            links.push(url.is_some());
            url.map(|url| {
                Event::InlineHtml(
                    format!(
                        r#"<a href="{}" rel="noopener noreferrer nofollow">"#,
                        maud::html! {(url.as_str())}.into_string()
                    )
                    .into(),
                )
            })
        }
        Event::End(TagEnd::Link) => links.pop().unwrap_or(false).then_some(Event::InlineHtml("</a>".into())),
        other => Some(other),
    });
    let mut body = String::new();
    html::push_html(&mut body, events);
    maud::PreEscaped(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const README: &str = r#"<div align="center">

<img alt="Banner" src="assets/banner.png">

<br/>

[![Tests](https://img.shields.io/test)](https://example.org/status)

</div>

# Getting started

See **our** [guide](docs/setup.md) for `install`."#;

    #[test]
    fn preview_skips_banner_badges_and_link_destinations() {
        assert_eq!(preview(README), "Getting started See our guide for install.");
        assert_eq!(preview(&"é".repeat(300)).chars().count(), 280);
    }

    #[test]
    fn reader_formats_prose_without_loading_images() {
        let body = render(README, Url::parse("https://github.com/org/project").ok().as_ref(), true).into_string();
        assert!(body.contains("<h1>Getting started</h1>"));
        assert!(body.contains("<strong>our</strong>"));
        assert!(body.contains("https://github.com/org/project/blob/HEAD/docs/setup.md"));
        assert!(!body.contains("<img") && !body.contains("shields.io"));
    }

    #[test]
    fn article_figures_keep_their_position_and_legacy_links_work() {
        let page = Url::parse("https://sebastianraschka.com/blog/2026/mistral-5-architecture-notes.html").unwrap();
        let image = "https://sebastianraschka.com/llm-architecture-gallery/images/architectures/mistral-5-flash-preview-422b-a24b.webp";
        for figure in
            [format!("[Diagram]({image})"), format!("[![Diagram]({image})]({image})"), format!("![Diagram]({image})")]
        {
            let source = format!("Intro\n\n{figure}\n\nFigure 1. [Read more]({image})");
            let body = render(&source, Some(&page), false).into_string();
            assert_eq!(body.matches("<img ").count(), 1, "{body}");
            assert!(body.contains(r#"referrerpolicy="no-referrer""#));
            assert!(body.contains(&format!(r#"src="{image}" alt="Diagram""#)));
            assert!(body.contains("Figure 1. <a href="));
            if figure.starts_with('[') {
                assert!(body.contains("><img ") && body.contains("></a>"));
            }
        }
    }

    #[test]
    fn only_safe_article_images_render_and_alt_text_is_escaped() {
        let page = Url::parse("https://example.org/article").unwrap();
        let source = r#"![bad](https://other.example/test.jpg) ![bad](https://example.org/private.png?sig=secret)
![bad](https://example.org/logout/pic.webp) ![bad](https://user:pass@example.org/file.jpg)
![bad](data:text/html,test) ![bad](https://example.org/test.svg) ![bad](http://example.org/test.png)
![a "quote" & b](https://example.org/safe.png)"#;
        let body = render(source, Some(&page), false).into_string();
        assert_eq!(body.matches("<img ").count(), 1);
        assert!(body.contains("a &quot;quote&quot; &amp; b"));
        assert!(!body.contains("bad") && !body.contains("secret"));
        assert!(preview(source).is_empty());
    }

    #[test]
    fn readme_formats_github_tables_tasks_and_fences() {
        let body = render(
            "| Feature | Status |\n|---|---|\n| Import | ~~Soon~~ |\n\n- [x] Done\n\n```rust\nlet a = 1;\n```",
            None,
            true,
        )
        .into_string();
        assert!(body.contains("<table>") && body.contains("<del>Soon</del>"));
        assert!(body.contains("checkbox") && body.contains("checked") && body.contains("disabled"));
        assert!(body.contains(r#"<code class="language-rust">let a = 1;"#));
    }

    #[test]
    fn page_links_ignore_account_actions_and_credentials() {
        let body = render(
            "[logout](https://news.example/logout) [flag](https://news.example/flag?id=1&auth=private) \
             [hidden](https://example.org/#access_token=private) [user](https://user:pass@example.org/) \
             [unsafe](javascript:bad) [relative](/file) ![tracker](https://tracker.example/) \
             [article](https://example.org/item?id=42)",
            None,
            false,
        )
        .into_string();
        assert_eq!(body.matches("<a ").count(), 1);
        assert!(body.contains("logout flag hidden user unsafe relative"));
        assert!(body.contains(r#"href="https://example.org/item?id=42""#));
        assert!(!body.contains("private") && !body.contains("tracker") && !body.contains("pass"));
    }

    #[test]
    fn reader_sanitizes_html_and_markdown_but_keeps_code_literal() {
        let body = render(
            "<script>alert(1)</script>\n\n<b onclick='evil()'>Hi</b> [click](javascript:evil)\n\n`<img>`",
            Url::parse("https://github.com/a/b").ok().as_ref(),
            true,
        )
        .into_string();
        assert!(body.contains("Hi") && body.contains("&lt;img&gt;"));
        assert!(!body.contains("script") && !body.contains("onclick") && !body.contains("evil"));
    }
}
