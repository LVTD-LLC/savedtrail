use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};
use reqwest::Url;

// Only render Markdown events, never imported HTML or remote images.
// Drop the entire image subtree so badge alt text doesn't become prose.
fn markdown(source: &str) -> impl Iterator<Item = Event<'_>> {
    let mut images = 0;
    Parser::new_ext(source, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH).filter(move |event| match event {
        Event::Start(Tag::Image { .. }) => {
            images += 1;
            false
        }
        Event::End(TagEnd::Image) => {
            images -= 1;
            false
        }
        Event::Html(_) | Event::InlineHtml(_) => false,
        _ => images == 0,
    })
}

pub(super) fn preview(source: &str) -> String {
    let mut text = String::new();
    for event in markdown(source) {
        match event {
            Event::Text(s) | Event::Code(s) => text.push_str(&s),
            Event::SoftBreak
            | Event::HardBreak
            | Event::End(TagEnd::Paragraph | TagEnd::Heading(_) | TagEnd::Item | TagEnd::TableCell) => text.push(' '),
            _ => {}
        }
    }
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(280).collect()
}

pub(super) fn render(source: &str, repo: &str) -> maud::Markup {
    let base = Url::parse(&format!("{}/blob/HEAD/README.md", repo.trim_end_matches('/')))
        .ok()
        .filter(|url| url.scheme() == "https" && url.host_str() == Some("github.com"));
    // Keep the label of rejected links. The only HTML events introduced
    // here are our own Maud-escaped anchors, never the source markup.
    let mut links = Vec::new();
    let events = markdown(source).filter_map(|event| match event {
        Event::Start(Tag::Link { dest_url, .. }) => {
            let url = Url::options()
                .base_url(base.as_ref())
                .parse(&dest_url)
                .ok()
                .filter(|url| matches!(url.scheme(), "https" | "http"));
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
        let body = render(README, "https://github.com/org/project").into_string();
        assert!(body.contains("<h1>Getting started</h1>"));
        assert!(body.contains("<strong>our</strong>"));
        assert!(body.contains("https://github.com/org/project/blob/HEAD/docs/setup.md"));
        assert!(!body.contains("<img") && !body.contains("shields.io"));
    }

    #[test]
    fn reader_sanitizes_html_and_markdown_but_keeps_code_literal() {
        let body = render(
            "<script>alert(1)</script>\n\n<b onclick='evil()'>Hi</b> [click](javascript:evil)\n\n`<img>`",
            "https://github.com/a/b",
        )
        .into_string();
        assert!(body.contains("Hi") && body.contains("&lt;img&gt;"));
        assert!(!body.contains("script") && !body.contains("onclick") && !body.contains("evil"));
    }
}
