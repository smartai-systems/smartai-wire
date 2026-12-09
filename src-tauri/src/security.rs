use quick_xml::{events::Event, Reader};
use url::Url;

pub const MAX_URL_BYTES: usize = 8192;
pub const MAX_FEED_BYTES: usize = 12_000_000;
pub const MAX_QUERY_BYTES: usize = 8192;

pub fn reader_navigation(url: &Url) -> bool {
    if !url.username().is_empty() || url.password().is_some() {
        return false;
    }
    match (url.scheme(), url.host_str(), url.port()) {
        ("http", Some("tauri.localhost"), None) | ("tauri", Some("localhost"), None) => true,
        #[cfg(not(feature = "custom-protocol"))]
        ("http", Some("127.0.0.1"), Some(1420)) => true,
        _ => false,
    }
}

// A streaming pass bounds work before feed-rs or the metadata DOM sees the document.
// Historical RSS 0.91 documents can reference a DTD; Wire never resolves that reference.
pub fn check_xml(xml: &str) -> Result<(), String> {
    let mut reader = Reader::from_str(xml);
    let mut depth = 0usize;
    for _ in 0..250_000 {
        match reader.read_event().map_err(|_| "Invalid XML structure.")? {
            Event::Start(tag) => {
                depth += 1;
                if tag.attributes().take(129).count() > 128 {
                    return Err("XML element contains too many attributes.".into());
                }
                if depth > 96 {
                    return Err("XML nesting exceeds the reader limit.".into());
                }
            }
            Event::Empty(tag) if tag.attributes().take(129).count() > 128 => {
                return Err("XML element contains too many attributes.".into())
            }
            Event::End(_) => depth = depth.checked_sub(1).ok_or("Invalid XML structure.")?,
            Event::DocType(d) => {
                let text = std::str::from_utf8(d.as_ref()).map_err(|_| "Invalid document type.")?;
                let mut words = text.split_ascii_whitespace();
                if words.next() != Some("rss")
                    || !matches!(words.next(), Some("PUBLIC" | "SYSTEM"))
                    || text.contains('[')
                {
                    return Err("Custom XML document types and entities are unsupported.".into());
                }
            }
            Event::Eof if depth == 0 => return Ok(()),
            Event::Eof => return Err("Incomplete XML document.".into()),
            _ => {}
        }
    }
    Err("XML document exceeds the reader complexity limit.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publisher_links_accept_only_credential_free_web_addresses() {
        let base = Url::parse("https://news.example/feed").unwrap();
        assert_eq!(
            crate::content::web_url("/story", Some(&base))
                .unwrap()
                .as_str(),
            "https://news.example/story"
        );
        for address in [
            "file:///article.txt",
            "mailto:reader@example.org",
            "data:text/plain,hello",
            "https://reader@news.example/",
            "https://news.example/\nother",
        ] {
            assert!(crate::content::web_url(address, Some(&base)).is_none());
        }
        assert_eq!(
            crate::content::plain_text("<p>Wire <b>news</b></p><style>unused</style><p>Report</p>"),
            "Wire news\n\nReport"
        );
    }
    #[test]
    fn only_the_reader_origin_can_navigate_inside_wire() {
        for url in ["http://tauri.localhost/", "tauri://localhost/index.html"] {
            assert!(reader_navigation(&Url::parse(url).unwrap()));
        }
        for url in [
            "https://publisher.example/",
            "http://tauri.localhost.example/",
            "http://tauri.localhost:8000/",
            "http://reader@tauri.localhost/",
        ] {
            assert!(!reader_navigation(&Url::parse(url).unwrap()));
        }
        assert_eq!(
            reader_navigation(&Url::parse("http://127.0.0.1:1420/").unwrap()),
            !cfg!(feature = "custom-protocol")
        );
    }

    #[test]
    fn xml_limits_allow_normal_feeds_and_refuse_custom_declarations() {
        assert!(check_xml(include_str!("../tests/feeds/rss-0.91.xml")).is_ok());
        assert!(check_xml("<!DOCTYPE notes [ ]><notes/>").is_err());
        assert!(check_xml(&format!("{}{}", "<n>".repeat(97), "</n>".repeat(97))).is_err());
        assert!(check_xml("<rss>").is_err());
    }
}
