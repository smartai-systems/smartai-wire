use chrono::DateTime;
use scraper::{Html, Node};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use url::Url;

pub const FRONTIER: &str = "https://smartai.systems/frontier-data/snapshot.json";

pub struct Subscription {
    pub url: String,
    pub title: String,
    pub folder: Vec<String>,
}

pub struct Story {
    pub key: String,
    pub title: String,
    pub url: Option<String>,
    pub publisher: String,
    pub body: String,
    pub published: Option<i64>,
    pub kind: String,
}

pub fn web_url(raw: &str, base: Option<&Url>) -> Option<Url> {
    let url = Url::options().base_url(base).parse(raw.trim()).ok()?;
    (matches!(url.scheme(), "https" | "http") && url.has_host()).then_some(url)
}

pub fn opml(xml: &str) -> Result<(Vec<Subscription>, usize), String> {
    if xml.len() > 8_000_000 {
        return Err("This OPML file exceeds 8 MB.".into());
    }
    let doc = roxmltree::Document::parse(xml.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("Cannot read this OPML file: {e}"))?;
    let root = doc.root_element();
    let body = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("body"));
    if !root.tag_name().name().eq_ignore_ascii_case("opml") || body.is_none() {
        return Err("Choose an OPML subscription list containing an opml body.".into());
    }
    let attribute = |n: roxmltree::Node<'_, '_>, name: &str| {
        n.attributes()
            .find(|a| a.name().eq_ignore_ascii_case(name))
            .map(|a| a.value().trim().to_owned())
    };
    let label = |n| {
        attribute(n, "text")
            .filter(|s| !s.is_empty())
            .or_else(|| attribute(n, "title"))
            .unwrap_or_default()
    };
    let outline = |n: roxmltree::Node<'_, '_>| {
        n.is_element() && n.tag_name().name().eq_ignore_ascii_case("outline")
    };
    let mut feeds = Vec::new();
    let mut skipped = 0;
    for n in body.unwrap().descendants().filter(|n| outline(*n)) {
        let Some(raw) = attribute(n, "xmlUrl") else {
            if attribute(n, "type")
                .is_some_and(|t| t.eq_ignore_ascii_case("rss") || t.eq_ignore_ascii_case("atom"))
            {
                skipped += 1;
            }
            continue;
        };
        let Some(mut url) = web_url(&raw, None) else {
            skipped += 1;
            continue;
        };
        url.set_fragment(None);
        let mut folder: Vec<String> = n
            .ancestors()
            .skip(1)
            .filter(|a| outline(*a))
            .map(label)
            .filter(|s| !s.is_empty())
            .collect();
        folder.reverse();
        let title = label(n);
        let title = if title.is_empty() {
            url.host_str().unwrap_or("Feed").to_owned()
        } else {
            title
        };
        feeds.push(Subscription {
            url: url.to_string(),
            title,
            folder,
        });
    }
    if feeds.is_empty() {
        return Err(format!(
            "No usable HTTP or HTTPS feed subscriptions were found ({skipped} invalid)."
        ));
    }
    Ok((feeds, skipped))
}

fn plain_text(input: &str) -> String {
    let fragment = Html::parse_fragment(input);
    let mut blocks = Vec::new();
    let mut line = String::new();
    let flush = |s: &mut String, out: &mut Vec<String>| {
        let clean = s.split_whitespace().collect::<Vec<_>>().join(" ");
        if !clean.is_empty() {
            out.push(clean);
        }
        s.clear();
    };
    // Node traversal keeps inline text together and preserves paragraph boundaries.
    for edge in fragment.tree.root().traverse() {
        use ego_tree::iter::Edge;
        let (n, open) = match edge {
            Edge::Open(n) => (n, true),
            Edge::Close(n) => (n, false),
        };
        if n.ancestors().any(|a| {
            a.value()
                .as_element()
                .is_some_and(|e| matches!(e.name(), "script" | "style" | "noscript" | "template"))
        }) {
            continue;
        }
        match n.value() {
            Node::Text(t) if open => line.push_str(t),
            Node::Element(e)
                if matches!(
                    e.name(),
                    "p" | "div"
                        | "br"
                        | "li"
                        | "pre"
                        | "blockquote"
                        | "h1"
                        | "h2"
                        | "h3"
                        | "h4"
                        | "tr"
                ) =>
            {
                flush(&mut line, &mut blocks)
            }
            _ => {}
        }
    }
    flush(&mut line, &mut blocks);
    blocks.join("\n\n").chars().take(180_000).collect()
}

pub fn rss(bytes: &[u8], final_url: &Url, feed_name: &str) -> Result<Vec<Story>, String> {
    let parser = feed_rs::parser::Builder::new()
        .base_uri(Some(final_url.as_str()))
        .id_generator(|links, title, base| {
            // A publisher editing a headline should not lose a reader's save.
            if let Some(link) = links
                .iter()
                .find(|l| l.rel.as_deref().unwrap_or("alternate") == "alternate")
            {
                return feed_rs::parser::generate_id_from_link_and_title(link, &None);
            }
            match (base, title) {
                (Some(uri), Some(title)) => {
                    feed_rs::parser::generate_id_from_uri_and_title(uri, title)
                }
                _ => String::new(),
            }
        })
        .build();
    let feed = parser
        .parse(bytes)
        .map_err(|_| "This address did not return a readable RSS or Atom feed.".to_owned())?;
    let publisher = feed
        .title
        .as_ref()
        .map(|t| t.content.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(feed_name);
    Ok(feed
        .entries
        .into_iter()
        .take(1000)
        .filter(|entry| !entry.id.is_empty())
        .map(|entry| {
            let link = entry
                .links
                .iter()
                .find(|l| l.rel.as_deref().unwrap_or("alternate") == "alternate")
                .and_then(|l| web_url(&l.href, Some(final_url)))
                .map(String::from);
            let content = entry.content.as_ref();
            let text = |raw: &str, markup: bool| {
                if markup || raw.contains('<') {
                    plain_text(raw)
                } else {
                    raw.trim().chars().take(180_000).collect()
                }
            };
            let mut body = content
                .and_then(|c| {
                    c.body
                        .as_deref()
                        .map(|raw| text(raw, c.content_type.to_string().contains("html")))
                })
                .unwrap_or_default();
            if body.is_empty() {
                body = entry
                    .summary
                    .as_ref()
                    .map(|s| text(&s.content, s.content_type.to_string().contains("html")))
                    .unwrap_or_default();
            }
            let title = entry
                .title
                .as_ref()
                .map(|t| text(&t.content, t.content_type.to_string().contains("html")))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "Untitled story".into());
            Story {
                key: entry.id,
                title,
                url: link,
                publisher: publisher.to_owned(),
                body,
                published: entry.published.or(entry.updated).map(|d| d.timestamp()),
                kind: "Feed story".into(),
            }
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    schema: u32,
    generated_at: String,
    wire: Vec<String>,
    items: HashMap<String, Item>,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Item {
    id: String,
    title: String,
    url: String,
    publisher: String,
    summary: String,
    published_at: String,
    kind: String,
}

pub fn frontier(bytes: &[u8]) -> Result<(i64, Vec<Story>), String> {
    let s: Snapshot = serde_json::from_slice(bytes)
        .map_err(|_| "The Frontier edition could not be read.".to_string())?;
    if s.schema != 1 || s.wire.len() > 250 {
        return Err("Unsupported Frontier edition format.".into());
    }
    let date = |d: &str| {
        DateTime::parse_from_rfc3339(d)
            .map(|v| v.timestamp())
            .map_err(|_| "Invalid Frontier publication date.".to_string())
    };
    let stamp = date(&s.generated_at)?;
    let mut seen = HashSet::new();
    let mut stories = Vec::new();
    for id in &s.wire {
        let i = s
            .items
            .get(id)
            .ok_or("The edition contains a missing story.")?;
        if i.id != *id
            || !seen.insert(id)
            || i.title.trim().is_empty()
            || !matches!(
                i.kind.as_str(),
                "lab" | "news" | "community" | "release" | "podcast" | "research" | "model"
            )
        {
            return Err("The edition contains an invalid wire item.".into());
        }
        let url = web_url(&i.url, None).ok_or("The edition contains an invalid publisher URL.")?;
        stories.push(Story {
            key: id.clone(),
            title: i.title.clone(),
            url: Some(url.into()),
            publisher: i.publisher.clone(),
            body: i.summary.clone(),
            published: Some(date(&i.published_at)?),
            kind: i.kind.clone(),
        });
    }
    Ok((stamp, stories))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn headline_edits_keep_the_same_identity_for_rss_without_guids() {
        let url = Url::parse("https://example.org/rss").unwrap();
        let read = |title: &str| {
            let xml = format!(
                r#"<rss version="2.0"><channel><title>Lab</title><link>https://example.org/</link><description>Lab notes</description><item><link>https://example.org/story</link><title>{title}</title><description><![CDATA[<p>First paragraph.</p><p>Second paragraph.</p>]]></description></item></channel></rss>"#
            );
            rss(xml.as_bytes(), &url, "Lab").unwrap().remove(0)
        };
        let first = read("Initial headline");
        let revised = read("Updated headline");
        assert!(!first.key.is_empty());
        assert_eq!(first.key, revised.key);
        assert_eq!(revised.body, "First paragraph.\n\nSecond paragraph.");
    }

    #[test]
    fn incomplete_edition_is_rejected_before_replacing_the_cache() {
        let bytes =
            br#"{"schema":1,"generatedAt":"2026-12-07T12:00:00Z","wire":["missing"],"items":{}}"#;
        assert!(frontier(bytes).is_err());
    }
}
