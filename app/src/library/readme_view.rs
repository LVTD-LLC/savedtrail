use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd, html};

fn markdown(source: &str) -> Parser<'_> {
    Parser::new_ext(source, Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH)
}

// Only needed when GitHub has no repository description. Never use a raw
// prefix: an opening banner and badges can take up several kilobytes.
pub(super) fn preview(source: &str) -> String {
    let mut text = String::new();
    let mut images = 0;
    for event in markdown(source) {
        match event {
            Event::Start(Tag::Image { .. }) => images += 1,
            Event::End(TagEnd::Image) => images -= 1,
            _ if images > 0 => continue,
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
    let mut body = String::new();
    html::push_html(&mut body, markdown(source));

    // Both Markdown links and embedded HTML are untrusted. Never request
    // remote images (including tracking pixels) from a private library.
    let mut sanitizer = ammonia::Builder::default();
    sanitizer
        .rm_tags(&["img", "area", "map"])
        .url_schemes(["http", "https"].into())
        .link_rel(Some("noopener noreferrer nofollow"))
        .url_relative(ammonia::UrlRelative::Deny);
    if let Ok(base) = reqwest::Url::parse(&format!("{}/blob/HEAD/README.md", repo.trim_end_matches('/')))
        && base.scheme() == "https"
        && base.host_str() == Some("github.com")
    {
        sanitizer.url_relative(ammonia::UrlRelative::RewriteWithBase(base));
    }
    maud::PreEscaped(sanitizer.clean(&body).to_string())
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
        assert!(body.contains("<b>Hi</b>") && body.contains("&lt;img&gt;"));
        assert!(!body.contains("script") && !body.contains("onclick") && !body.contains("evil"));
    }
}
