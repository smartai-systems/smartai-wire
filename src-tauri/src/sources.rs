use crate::{content, explain, feed_body, send_request, store, Reply, Wire};
use scraper::{Html, Selector};
use serde::Serialize;
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tauri::State;
use url::Url;

#[derive(Serialize)]
pub struct Candidate {
    url: String,
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    topic: Option<String>,
}

fn normalize(raw: &str) -> Reply<Url> {
    let raw = raw.trim();
    if raw.is_empty() || raw.chars().any(char::is_whitespace) {
        return Err("Enter a feed or website address.".into());
    }
    let value = if raw.contains("://") {
        raw.into()
    } else {
        format!("https://{raw}")
    };
    let mut url = content::web_url(&value, None).ok_or("Enter an HTTP or HTTPS address.")?;
    url.set_fragment(None);
    Ok(url)
}

fn feed_candidate(bytes: &[u8], base: &Url, subscription: &Url) -> Option<Candidate> {
    let feed = feed_rs::parser::Builder::new()
        .base_uri(Some(base.as_str()))
        .build()
        .parse(bytes)
        .ok()?;
    let title = feed
        .title
        .map(|t| t.content)
        .filter(|t| !t.trim().is_empty())
        .unwrap_or_else(|| subscription.host_str().unwrap_or("Feed").into());
    Some(Candidate {
        url: subscription.to_string(),
        title,
        topic: None,
    })
}

fn feed_mime(value: &str) -> bool {
    matches!(
        value
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase()
            .as_str(),
        "application/rss+xml"
            | "application/atom+xml"
            | "application/rdf+xml"
            | "application/feed+json"
    )
}

// Keep explicit publisher declarations first. A plain link can also point to an
// HTML feed directory, so same-origin hints are checked by the feed parser.
fn page_links(bytes: &[u8], base: &Url) -> (Vec<Candidate>, Vec<Url>) {
    let doc = Html::parse_document(&String::from_utf8_lossy(bytes));
    let html_base = doc
        .select(&Selector::parse("head base[href]").unwrap())
        .next()
        .and_then(|el| content::web_url(el.attr("href")?, Some(base)))
        .unwrap_or_else(|| base.clone());
    let mut seen = HashSet::new();
    let mut choices = Vec::new();
    let mut hints = Vec::new();
    let icons = Selector::parse("[class], [alt], [aria-label], use").unwrap();
    for el in doc.select(&Selector::parse("link[href], a[href]").unwrap()) {
        let href = el.attr("href").unwrap().trim();
        if href.is_empty() || href.starts_with('#') {
            continue;
        }
        let Some(mut url) = content::web_url(href, Some(&html_base)) else {
            continue;
        };
        url.set_fragment(None);
        let typed = feed_mime(el.attr("type").unwrap_or(""));
        let alternate = el
            .attr("rel")
            .unwrap_or("")
            .split_ascii_whitespace()
            .any(|s| s.eq_ignore_ascii_case("alternate"));
        let anchor = el.value().name() == "a";
        let path = url.path().to_ascii_lowercase();
        let extension = [".rss", ".atom", ".rdf"]
            .iter()
            .any(|ext| path.ends_with(ext));
        let mut label = el
            .attr("title")
            .or_else(|| el.attr("aria-label"))
            .unwrap_or("")
            .trim()
            .to_owned();
        if anchor && label.is_empty() {
            label = el.text().collect::<Vec<_>>().join(" ").trim().to_owned();
        }
        let feed_label = label
            .split(|c: char| !c.is_alphanumeric())
            .any(|w| w.eq_ignore_ascii_case("rss") || w.eq_ignore_ascii_case("atom"));
        let xml = path.ends_with(".xml");
        let filename = path.rsplit('/').next().unwrap_or("");
        let utility = filename.starts_with("sitemap")
            || matches!(filename, "opensearch.xml")
            || filename.ends_with(".opml.xml");
        let feed_path = path
            .split('/')
            .any(|part| matches!(part, "feed" | "feeds" | "rss" | "atom"))
            || matches!(filename, "rss.xml" | "atom.xml" | "feed.xml");
        // A directory can label a channel by topic and put “RSS” only in its icon.
        let marked_xml = xml
            && !utility
            && (feed_path
                || feed_label
                || el.select(&icons).any(|child| {
                    ["class", "alt", "aria-label", "href", "xlink:href"]
                        .iter()
                        .filter_map(|attr| child.attr(*attr))
                        .flat_map(|value| value.split(|c: char| !c.is_ascii_alphanumeric()))
                        .any(|word| {
                            word.eq_ignore_ascii_case("rss") || word.eq_ignore_ascii_case("atom")
                        })
                }));
        if (anchor || alternate) && (typed || marked_xml || extension) {
            if seen.insert(url.clone()) {
                choices.push(Candidate {
                    topic: None,
                    title: if label.is_empty() {
                        url.path().into()
                    } else {
                        label
                    },
                    url: url.into(),
                });
            }
        } else if url.origin() == base.origin()
            && (anchor || alternate)
            && !utility
            && (feed_label || xml)
            && hints.len() < 4
            && !hints.contains(&url)
        {
            hints.push(url);
        }
    }
    (choices, hints)
}

fn conventional_feeds(page: &Url) -> Vec<Url> {
    let path = page.path().trim_end_matches('/');
    let paths = if path.is_empty() {
        vec!["/feed/".into(), "/rss.xml".into(), "/atom.xml".into()]
    } else {
        vec![format!("{path}.rss"), format!("{path}/feed/")]
    };
    paths
        .into_iter()
        .map(|path| {
            let mut url = page.clone();
            url.set_query(None);
            url.set_fragment(None);
            url.set_path(&path);
            url
        })
        .collect()
}

#[tauri::command]
pub async fn discover_feeds(state: State<'_, Wire>, address: String) -> Reply<Vec<Candidate>> {
    let url = normalize(&address)?;
    if let Some(channel) = state.catalog.channels.iter().find(|c| {
        c.url == url.as_str()
            || c.website
                .as_deref()
                .and_then(|s| Url::parse(s).ok())
                .is_some_and(|site| same_public_page(&site, &url))
    }) {
        return Ok(vec![Candidate {
            url: channel.url.clone(),
            title: channel.title.clone(),
            topic: channel.topics.first().cloned(),
        }]);
    }
    let res = send_request(state.http.get(url.clone())).await?;
    let base = res.url().clone();
    let body = feed_body(res).await?;
    if let Some(feed) = feed_candidate(&body, &base, &url) {
        return Ok(vec![feed]);
    }
    let (mut choices, hints) = page_links(&body, &base);
    let deadline = Instant::now() + Duration::from_secs(12);
    let mut tried: HashSet<Url> = choices
        .iter()
        .filter_map(|feed| Url::parse(&feed.url).ok())
        .collect();
    for (addresses, guessed) in [(hints, false), (conventional_feeds(&base), true)] {
        for address in addresses {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            if !tried.insert(address.clone()) {
                continue;
            }
            let request = state
                .http
                .get(address.clone())
                .timeout(remaining.min(Duration::from_secs(5)));
            let Ok(res) = send_request(request).await else {
                continue;
            };
            let final_url = res.url().clone();
            let Ok(body) = feed_body(res).await else {
                continue;
            };
            if let Some(feed) = feed_candidate(&body, &final_url, &address) {
                choices.push(feed);
                if guessed {
                    break;
                }
            }
        }
        if !choices.is_empty() {
            return Ok(choices);
        }
    }
    Err("No supported feed was found. Try the publisher’s direct RSS or Atom address.".into())
}

fn same_public_page(site: &Url, input: &Url) -> bool {
    fn host(url: &Url) -> &str {
        let name = url.host_str().unwrap_or("");
        name.strip_prefix("www.").unwrap_or(name)
    }
    host(site) == host(input)
        && site.port() == input.port()
        && input.username().is_empty()
        && input.password().is_none()
        && site.path().trim_end_matches('/') == input.path().trim_end_matches('/')
}

#[tauri::command]
pub async fn subscribe_address(
    state: State<'_, Wire>,
    address: String,
) -> Reply<store::ImportReport> {
    let url = normalize(&address)?;
    let res = send_request(state.http.get(url.clone())).await?;
    let final_url = res.url().clone();
    let body = feed_body(res).await?;
    let title = feed_candidate(&body, &final_url, &url)
        .ok_or("This address did not return a supported feed.")?
        .title;
    let stories = content::rss(&body, &final_url, &title)?;
    let mut db = state.db()?;
    store::subscribe_download(
        &mut db,
        content::Subscription {
            url: url.into(),
            title,
            folder: vec![],
        },
        &stories,
    )
    .map_err(explain)
}

#[tauri::command]
pub fn unsubscribe_feed(state: State<Wire>, id: i64) -> Reply<()> {
    let mut db = state.db()?;
    store::unsubscribe(&mut db, id).map_err(explain)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn federal_reserve_table_preserves_labels_resolves_links_and_omits_html_pages() {
        let html = br##"<table><tr><td><a href="/feeds/press_all.xml"><span class="icon icon-RSS icon__xs"></span> All Press Releases</a></td></tr>
          <tr><td><a href="/feeds/speeches_and_testimony.xml"><span class="icon icon-RSS"></span> All Speeches &amp; Testimony</a></td></tr>
          <tr><td><a href="https://oig.federalreserve.gov/feeds/oig.xml">Inspector General</a></td></tr>
          <tr><td><a href="press_all.xml#top">Duplicate</a></td></tr>
          <tr><td><a href="h6.html"><span class="icon icon-RSS"></span>Money Stock Measures</a></td></tr>
          <tr><td><span class="icon icon-RSS"></span><a href="cp_rates.htm">Individual Series Feeds</a></td></tr></table>"##;
        let page = normalize("https://www.federalreserve.gov/feeds/feeds.htm").unwrap();
        let (rows, hints) = page_links(html, &page);
        assert!(hints.is_empty());
        assert_eq!(
            rows.iter()
                .map(|c| (c.title.as_str(), c.url.as_str()))
                .collect::<Vec<_>>(),
            [
                (
                    "All Press Releases",
                    "https://www.federalreserve.gov/feeds/press_all.xml"
                ),
                (
                    "All Speeches & Testimony",
                    "https://www.federalreserve.gov/feeds/speeches_and_testimony.xml"
                ),
                (
                    "Inspector General",
                    "https://oig.federalreserve.gov/feeds/oig.xml"
                ),
            ]
        );
    }

    #[test]
    fn large_mixed_directory_keeps_every_distinct_channel() {
        let mut html = String::from(
            "<base href='/feeds/'><link rel='alternate' type='application/rss+xml' href='0.xml'>",
        );
        for i in 0..80 {
            html.push_str(&format!("<a href='{i}.xml'>Channel {i}</a>"));
        }
        let (rows, _) = page_links(html.as_bytes(), &normalize("example.org/index").unwrap());
        assert_eq!(rows.len(), 80);
        assert_eq!(rows[79].url, "https://example.org/feeds/79.xml");
    }

    #[test]
    fn xml_icons_queries_and_utility_documents_are_distinguished() {
        let html = br##"<a href='/series/a.XML?lang=en#jump'><img alt='RSS'>Science</a>
            <a href='/series/b.xml'><svg><use href='#icon-atom'/></svg>Research</a>
            <a href='/data/raw.xml'>Data</a><a href='/feeds/sitemap.xml'>Sitemap</a>
            <a href='/feeds/opensearch.xml'>Search</a><a href='/feeds/list.opml.xml'>Export</a>
            <a href='file:///feeds/x.xml'>Local</a><a href='javascript:void(0)'>RSS</a>"##;
        let (rows, hints) = page_links(html, &normalize("example.org").unwrap());
        assert_eq!(
            rows.iter().map(|r| r.url.as_str()).collect::<Vec<_>>(),
            [
                "https://example.org/series/a.XML?lang=en",
                "https://example.org/series/b.xml"
            ]
        );
        assert_eq!(
            hints.iter().map(Url::as_str).collect::<Vec<_>>(),
            ["https://example.org/data/raw.xml"]
        );
    }

    #[test]
    fn generic_xml_and_html_cannot_be_subscribed_as_feeds() {
        let url = normalize("example.org/feed.xml").unwrap();
        for bad in [
            "<urlset><url><loc>https://example.org</loc></url></urlset>",
            "<opml><body/></opml>",
            "<html><title>RSS</title></html>",
        ] {
            assert!(feed_candidate(bad.as_bytes(), &url, &url).is_none());
        }
        for good in [
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><id>urn:test</id><title>News</title><updated>2020-01-01T00:00:00Z</updated></feed>"#,
            r#"<rss version="2.0"><channel><title>News</title><link>https://example.org</link><description>News</description></channel></rss>"#,
        ] {
            assert_eq!(
                feed_candidate(good.as_bytes(), &url, &url).unwrap().title,
                "News"
            );
        }
    }
    #[test]
    fn advertised_choices_resolve_and_deduplicate() {
        let html=br#"<html><head><base href="/news/"><link rel="alternate" type="application/atom+xml" href="atom" title="News"><link rel="ALTERNATE" type="application/rss+xml" href="atom#top"><link rel="alternate" type="application/rss+xml" href="javascript:void"><link rel="alternate" type="text/html" href="story"></head></html>"#;
        let (urls, _) = page_links(html, &normalize("example.org/home").unwrap());
        assert_eq!(urls.len(), 1);
        assert_eq!(urls[0].url, "https://example.org/news/atom");
    }

    #[test]
    fn journal_without_discovery_markup_checks_the_journal_path() {
        let site = normalize("https://www.nature.com/nmeth/").unwrap();
        assert!(same_public_page(
            &site,
            &normalize("https://nature.com/nmeth").unwrap()
        ));
        assert!(!same_public_page(
            &site,
            &normalize("https://nature.com/other").unwrap()
        ));
        assert!(!same_public_page(
            &site,
            &normalize("https://other.example/nmeth").unwrap()
        ));
        let page = normalize("https://www.nature.com/nmeth/?error=cookies_not_supported&code=test")
            .unwrap();
        let interstitial = b"<html><title>Client Challenge</title></html>";
        let (advertised, links) = page_links(interstitial, &page);
        assert!(advertised.is_empty() && links.is_empty());
        let rss = &conventional_feeds(&page)[0];
        assert_eq!(rss.as_str(), "https://www.nature.com/nmeth.rss");
        assert!(feed_candidate(interstitial, rss, rss).is_none());
        let rdf=br##"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/"><channel rdf:about="https://www.nature.com/nmeth/"><title>Nature Methods</title><link>https://www.nature.com/nmeth/</link><description>Journal</description></channel></rdf:RDF>"##;
        assert_eq!(
            feed_candidate(rdf, rss, rss).unwrap().title,
            "Nature Methods"
        );
    }

    #[test]
    fn feed_links_in_the_page_body_are_discovered() {
        let html=br#"<base href="/journals/"><a href="methods.rss#top">XML</a><a href="methods.rss">RSS</a><a aria-label="RSS feed" href="updates"></a><a href="article">News</a>"#;
        let (choices, links) = page_links(html, &normalize("https://example.org/path").unwrap());
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].url, "https://example.org/journals/methods.rss");
        assert_eq!(
            links.iter().map(Url::as_str).collect::<Vec<_>>(),
            ["https://example.org/journals/updates"]
        );
    }
}
