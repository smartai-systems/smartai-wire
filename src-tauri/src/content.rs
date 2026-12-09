use chrono::DateTime;
use scraper::{Html, Node};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use url::Url;

pub const FRONTIER: &str = "https://smartai.systems/frontier-data/snapshot.json";

#[derive(serde::Serialize)]
pub struct Subscription {
    pub url: String,
    pub title: String,
    pub folder: Vec<String>,
}

pub struct Story {
    pub metadata: crate::metadata::Metadata,
    pub key: String,
    pub title: String,
    pub url: Option<String>,
    pub publisher: String,
    pub body: String,
    pub published: Option<i64>,
    pub kind: String,
}

pub fn web_url(raw: &str, base: Option<&Url>) -> Option<Url> {
    if raw.len() > crate::security::MAX_URL_BYTES || raw.chars().any(char::is_control) {
        return None;
    }
    let url = Url::options().base_url(base).parse(raw.trim()).ok()?;
    (matches!(url.scheme(), "https" | "http")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().len() <= crate::security::MAX_URL_BYTES)
        .then_some(url)
}

pub fn opml(xml: &str) -> Result<(Vec<Subscription>, usize), String> {
    if xml.len() > 8_000_000 {
        return Err("This OPML file exceeds 8 MB.".into());
    }
    crate::security::check_xml(xml.trim_start_matches('\u{feff}'))?;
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
    let mut expanded_bytes = 0usize;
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
        if feeds.len() >= 10_000 {
            return Err("Import at most 10,000 feeds at a time.".into());
        }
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
        expanded_bytes +=
            title.len() + url.as_str().len() + folder.iter().map(String::len).sum::<usize>();
        if expanded_bytes > 8_000_000 {
            return Err("Expanded OPML folder paths exceed the import limit.".into());
        }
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

pub(crate) fn html_fragment(input: &str) -> Html {
    let end = input.floor_char_boundary(input.len().min(512_000));
    Html::parse_fragment(&input[..end])
}

pub(crate) fn plain_text(input: &str) -> String {
    let fragment = html_fragment(input);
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
    let mut hidden = 0usize;
    for edge in fragment.tree.root().traverse() {
        use ego_tree::iter::Edge;
        let (n, open) = match edge {
            Edge::Open(n) => (n, true),
            Edge::Close(n) => (n, false),
        };
        if n.value().as_element().is_some_and(|e| {
            matches!(
                e.name(),
                "script" | "style" | "noscript" | "template" | "iframe" | "object"
            )
        }) {
            if open {
                hidden += 1
            } else {
                hidden -= 1
            }
        }
        if hidden > 0 {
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

fn decode_xml(bytes: &[u8]) -> Option<std::borrow::Cow<'_, str>> {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let _ = reader.read_event();
    reader.decoder().decode(bytes).ok()
}

pub fn with_feed<T>(
    bytes: &[u8],
    final_url: &Url,
    read: impl FnOnce(&feed_rs::model::Feed, Option<&roxmltree::Document>) -> T,
) -> Result<T, String> {
    if bytes.len() > crate::security::MAX_FEED_BYTES {
        return Err("Feed exceeds the 12 MB limit.".into());
    }
    let decoded = decode_xml(bytes);
    let source = decoded
        .as_deref()
        .ok_or("Could not decode the feed text.")?
        .trim_start_matches('\u{feff}')
        .trim_start();
    if !source.starts_with('{') {
        crate::security::check_xml(source)?;
    }
    let doc = decoded
        .as_deref()
        .and_then(|s| roxmltree::Document::parse(s.trim_start_matches('\u{feff}')).ok());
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
    let rdf = doc
        .as_ref()
        .map(roxmltree::Document::root_element)
        .filter(|root| crate::rdf::is_root(*root));
    let normalized = rdf
        .map(|root| crate::rdf::feed_xml(root, final_url))
        .transpose()?;
    let feed = parser
        .parse(normalized.as_ref().map_or(bytes, |xml| xml.as_bytes()))
        .map_err(|_| "This address did not return a readable RSS, Atom, or RDF feed.".to_owned())?;
    if matches!(feed.feed_type, feed_rs::model::FeedType::RSS1) && rdf.is_none() {
        return Err("This address did not return an RDF/XML feed with an RSS channel.".into());
    }
    Ok(read(&feed, doc.as_ref()))
}

pub fn rss(bytes: &[u8], final_url: &Url, feed_name: &str) -> Result<Vec<Story>, String> {
    with_feed(bytes, final_url, |feed, doc| {
        stories(feed, doc, final_url, feed_name)
    })
}

pub fn stories(
    feed: &feed_rs::model::Feed,
    doc: Option<&roxmltree::Document>,
    final_url: &Url,
    feed_name: &str,
) -> Vec<Story> {
    let publisher = feed
        .title
        .as_ref()
        .map(|t| t.content.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or(feed_name);
    let source = crate::metadata::Source::new(doc, final_url);
    feed.entries
        .iter()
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
                metadata: source.metadata(feed, entry, link.as_deref(), final_url),
                key: entry.id.clone(),
                title,
                url: link,
                publisher: publisher.to_owned(),
                body,
                published: entry.published.or(entry.updated).map(|d| d.timestamp()),
                kind: "Feed story".into(),
            }
        })
        .collect()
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
            metadata: Default::default(),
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
    fn media_credit_and_license_follow_the_asset() {
        let base = Url::parse("https://example.org/feed").unwrap();
        let xml = r#"<rss version="2.0" xmlns:m="http://search.yahoo.com/mrss/"><channel><title>Dispatch</title><category>Science</category><item><guid isPermaLink="false">a</guid><title>Orbit</title><category>Space</category><m:group><m:credit role="artist">Ada</m:credit><m:license href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</m:license><m:content url="/a.jpg" type="image/jpeg"><m:copyright url="/rights">Agency</m:copyright></m:content><m:content url="/b.mp3" type="audio/mpeg"><m:credit role="producer">Bea</m:credit></m:content></m:group><enclosure url="file:///C:/private" type="image/png" length="20"/><m:content url="/blocked"><m:restriction>us</m:restriction></m:content><enclosure url="/blocked" type="video/mp4" length="1"/></item></channel></rss>"#;
        let s = rss(xml.as_bytes(), &base, "Dispatch")
            .unwrap()
            .remove(0)
            .metadata;
        assert_eq!(s.channel_tags, ["Science"]);
        assert_eq!(s.story_tags, ["Space"]);
        assert_eq!(s.media.len(), 2);
        assert_eq!(s.media[0].credits, ["artist · Ada"]);
        assert_eq!(
            s.media[0].rights_url.as_deref(),
            Some("https://example.org/rights")
        );
        assert_eq!(s.media[1].credits, ["producer · Bea"]);
        assert_eq!(s.media[1].kind, "audio");
        assert_eq!(s.media[1].license.as_deref(), Some("CC BY 4.0"));
        assert!(s.media[1].rights.is_none());
    }
    #[test]
    fn atom_and_rdf_metadata_use_declared_namespaces_and_bases() {
        let base = Url::parse("https://example.org/feed").unwrap();
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom" xml:base="https://cdn.example.org/" xml:lang="en"><id>urn:f</id><title>Field</title><category term="climate" label="Climate"/><updated>2026-01-01T00:00:00Z</updated><entry xml:base="shows/"><id>urn:e</id><title>Rain</title><author><name>Jane</name></author><rights>Author rights</rights><category term="Water"/><link rel="enclosure" type="video/mp4" href="rain.mp4"/></entry></feed>"#;
        let a = rss(atom.as_bytes(), &base, "Field")
            .unwrap()
            .remove(0)
            .metadata;
        assert_eq!(a.media[0].url, "https://cdn.example.org/shows/rain.mp4");
        assert_eq!(a.media[0].kind, "video");
        assert!(a.media[0].credits.is_empty());
        assert_eq!(a.authors, ["Jane"]);
        assert_eq!(a.channel_tags, ["Climate"]);
        assert_eq!(a.story_tags, ["Water"]);
        let rdf = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:enc="http://purl.oclc.org/net/rss_2.0/enc#"><channel rdf:about="https://example.org/"><title>Notes</title><link>https://example.org/</link><description>Research</description><dc:subject>Science</dc:subject></channel><item rdf:about="https://example.org/item"><title>Rain</title><link>https://example.org/item</link><dc:subject>Water</dc:subject><enc:enclosure rdf:resource="https://example.org/rain.pdf" enc:type="application/pdf"/></item></rdf:RDF>"#;
        let r = rss(rdf.as_bytes(), &base, "Field")
            .unwrap()
            .remove(0)
            .metadata;
        assert_eq!(r.media[0].kind, "file");
        assert!(r.channel_tags.contains(&"Science".into()));
        assert!(r.story_tags.contains(&"Water".into()));
    }
    #[test]
    fn html_image_preserves_figure_caption_and_skips_beacons() {
        let xml = r#"<rss version="2.0"><channel><title>Dispatch</title><item><title>Research</title><link>https://example.org/stories/one</link><description><![CDATA[<img src="track.gif" width="1"><figure><img src="field.jpg" alt="Field site"><figcaption>Field site, courtesy of A. Doe.</figcaption></figure>]]></description></item></channel></rss>"#;
        let a = rss(
            xml.as_bytes(),
            &Url::parse("https://example.org/rss").unwrap(),
            "Dispatch",
        )
        .unwrap()
        .remove(0)
        .metadata;
        assert_eq!(a.media.len(), 1);
        assert_eq!(a.media[0].url, "https://example.org/stories/field.jpg");
        assert_eq!(
            a.media[0].caption.as_deref(),
            Some("Field site, courtesy of A. Doe.")
        );
    }

    #[test]
    fn incomplete_edition_is_rejected_before_replacing_the_cache() {
        let bytes =
            br#"{"schema":1,"generatedAt":"2026-12-07T12:00:00Z","wire":["missing"],"items":{}}"#;
        assert!(frontier(bytes).is_err());
    }
}
