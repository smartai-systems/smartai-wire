use crate::{
    content::web_url,
    rdf::{self, RDF, RSS1, RSS11},
};
use feed_rs::model::{Category, Entry, Feed};
use roxmltree::{Document, Node};
use scraper::Selector;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;
use url::Url;

const MR: &str = "http://search.yahoo.com/mrss/";
const ATOM: &str = "http://www.w3.org/2005/Atom";
const ENC: &str = "http://purl.oclc.org/net/rss_2.0/enc#";
const XML: &str = "http://www.w3.org/XML/1998/namespace";

#[derive(Default, Serialize, Deserialize, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Metadata {
    pub story_tags: Vec<String>,
    pub channel_tags: Vec<String>,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub story_rights: Option<String>,
    pub channel_rights: Option<String>,
    pub media: Vec<Asset>,
}
#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    pub url: String,
    pub kind: String,
    pub title: Option<String>,
    #[serde(default)]
    pub caption: Option<String>,
    #[serde(default)]
    pub attribution_links: Vec<(String, String)>,
    pub credits: Vec<String>,
    pub rights: Option<String>,
    pub rights_url: Option<String>,
    pub license: Option<String>,
    pub license_url: Option<String>,
}

fn clean(s: &str) -> Option<String> {
    let s = s.trim();
    (!s.is_empty()).then(|| s.chars().take(500).collect())
}
fn add(out: &mut Vec<String>, s: &str) {
    if let Some(label) = clean(s) {
        if out.len() < 64 && !out.iter().any(|v| v.to_lowercase() == label.to_lowercase()) {
            out.push(label)
        }
    }
}
fn categories(out: &mut Vec<String>, cats: &[Category]) {
    for c in cats {
        add(out, c.label.as_deref().unwrap_or(&c.term));
        categories(out, &c.subcategories);
    }
}
fn named(n: Node, ns: &str, name: &str) -> bool {
    n.has_tag_name((ns, name))
}
fn standard(n: Node, name: &str) -> bool {
    n.is_element()
        && n.tag_name().name() == name
        && matches!(n.tag_name().namespace(), None | Some(ATOM | RSS1 | RSS11))
}
pub(crate) fn resolve(n: Node, raw: &str, base: &Url) -> Option<String> {
    if raw.trim().is_empty() {
        return None;
    }
    let mut current = base.clone();
    let bases: Vec<_> = n
        .ancestors()
        .filter_map(|a| a.attribute((XML, "base")))
        .collect();
    for v in bases.into_iter().rev() {
        current = web_url(v, Some(&current))?;
    }
    let u = web_url(raw, Some(&current))?;
    (u.username().is_empty() && u.password().is_none()).then(|| u.into())
}
fn extra_tags(n: Node, out: &mut Vec<String>) {
    for c in n.children().filter(Node::is_element) {
        let name = c.tag_name();
        match (name.namespace(), name.name()) {
            (Some("http://purl.org/dc/elements/1.1/" | "http://purl.org/dc/terms/"), "subject") => {
                add(out, c.text().unwrap_or(""))
            }
            (Some(MR), "category") => add(out, c.attribute("label").or(c.text()).unwrap_or("")),
            (Some(MR), "keywords") => {
                for word in c.text().unwrap_or("").split(',') {
                    add(out, word)
                }
            }
            _ => (),
        }
    }
}

// Some publishers syndicate the illustration only inside the entry's HTML.
fn inline_images(html: &str, base: &Url) -> Vec<Asset> {
    static IMAGES: LazyLock<Selector> = LazyLock::new(|| Selector::parse("img[src]").unwrap());
    static CAPTION: LazyLock<Selector> = LazyLock::new(|| Selector::parse("figcaption").unwrap());
    static LINKS: LazyLock<Selector> = LazyLock::new(|| Selector::parse("a[href]").unwrap());
    let fragment = crate::content::html_fragment(html);
    let mut out = Vec::new();
    for image in fragment.select(&IMAGES) {
        if ["height", "width"].iter().any(|k| {
            image
                .attr(k)
                .and_then(|v| v.parse::<u32>().ok())
                .is_some_and(|n| n <= 2)
        }) {
            continue;
        }
        let Some(url) = image
            .attr("src")
            .filter(|s| !s.trim().is_empty())
            .and_then(|s| web_url(s, Some(base)))
        else {
            continue;
        };
        if !url.username().is_empty()
            || url.password().is_some()
            || out.iter().any(|a: &Asset| a.url == url.as_str())
        {
            continue;
        }
        let figure = image
            .ancestors()
            .filter_map(scraper::ElementRef::wrap)
            .find(|v| v.value().name() == "figure");
        let caption_node = figure.and_then(|f| f.select(&CAPTION).next());
        let attribution_links = caption_node
            .into_iter()
            .flat_map(|c| c.select(&LINKS))
            .filter_map(|a| {
                let url = web_url(a.attr("href")?, Some(base))?;
                if !url.username().is_empty() || url.password().is_some() {
                    return None;
                }
                Some((
                    clean(&a.text().collect::<String>()).unwrap_or_else(|| "Source".into()),
                    url.into(),
                ))
            })
            .take(12)
            .collect();
        let caption = caption_node.and_then(|c| clean(&c.text().collect::<Vec<_>>().join(" ")));
        out.push(Asset {
            url: url.into(),
            kind: "image".into(),
            title: image.attr("alt").and_then(clean),
            caption,
            attribution_links,
            credits: vec![],
            rights: None,
            rights_url: None,
            license: None,
            license_url: None,
        });
        if out.len() == 8 {
            break;
        }
    }
    out
}

// Look up by stable entry identity. A duplicate title or link is never enough to attach another story's credits.
pub struct Source<'a> {
    nodes: HashMap<String, Option<Node<'a, 'a>>>,
    channel: Option<Node<'a, 'a>>,
}
impl<'a> Source<'a> {
    pub fn new(doc: Option<&'a Document<'a>>, base: &Url) -> Self {
        let mut nodes = HashMap::new();
        let root = doc.map(Document::root_element);
        let channel = root.and_then(|r| {
            if rdf::is_root(r) {
                rdf::channel(r)
            } else if standard(r, "feed") {
                Some(r)
            } else {
                r.children().find(|c| standard(*c, "channel"))
            }
        });
        if let (Some(r), Some(ch)) = (root, channel) {
            let entries = if rdf::is_root(r) {
                rdf::items(r, ch, base)
            } else {
                ch.children()
                    .filter(|n| standard(*n, "item") || standard(*n, "entry"))
                    .take(10000)
                    .collect()
            };
            for n in entries.into_iter().take(10000) {
                let mut keys = Vec::new();
                if let Some(id) = n.attribute((RDF, "about")) {
                    keys.push(format!("id:{id}"));
                }
                for el in n.children().filter(Node::is_element) {
                    let val = el.text().unwrap_or("").trim();
                    if (standard(el, "id") || standard(el, "guid")) && !val.is_empty() {
                        keys.push(format!("id:{val}"))
                    }
                    if standard(el, "title") && !val.is_empty() {
                        keys.push(format!("title:{val}"))
                    }
                    if standard(el, "link")
                        && el.attribute("rel").unwrap_or("alternate") == "alternate"
                    {
                        if let Some(u) = resolve(
                            el,
                            el.attribute("href")
                                .or(el.attribute((RDF, "resource")))
                                .unwrap_or(val),
                            base,
                        ) {
                            keys.push(format!("url:{u}"))
                        }
                    }
                }
                keys.sort();
                keys.dedup();
                for k in keys {
                    nodes.entry(k).and_modify(|v| *v = None).or_insert(Some(n));
                }
            }
        }
        Self { nodes, channel }
    }

    pub fn metadata(&self, feed: &Feed, e: &Entry, link: Option<&str>, base: &Url) -> Metadata {
        let mut m = Metadata::default();
        categories(&mut m.channel_tags, &feed.categories);
        categories(&mut m.story_tags, &e.categories);
        for p in &e.authors {
            add(&mut m.authors, &p.name)
        }
        m.language = feed.language.as_deref().and_then(clean);
        m.story_rights = e.rights.as_ref().and_then(|t| clean(&t.content));
        m.channel_rights = feed.rights.as_ref().and_then(|t| clean(&t.content));
        if let Some(ch) = self.channel {
            extra_tags(ch, &mut m.channel_tags)
        }
        let keys = [
            format!("id:{}", e.id),
            format!("url:{}", link.unwrap_or("")),
            format!(
                "title:{}",
                e.title.as_ref().map(|t| t.content.trim()).unwrap_or("")
            ),
        ];
        if let Some(n) = keys
            .iter()
            .find_map(|k| self.nodes.get(k).copied().flatten())
        {
            extra_tags(n, &mut m.story_tags);
            if let Some(lang) = n.attribute((XML, "lang")).and_then(clean) {
                m.language = Some(lang)
            }
            let mut restricted = HashSet::new();
            for a in n.descendants().filter(Node::is_element) {
                let mr = named(a, MR, "content") || named(a, MR, "thumbnail");
                let enclosure = standard(a, "enclosure")
                    || named(a, ENC, "enclosure")
                    || (standard(a, "link") && a.attribute("rel") == Some("enclosure"));
                let external = named(a, ATOM, "content") && a.has_attribute("src");
                if !(mr || enclosure || external) {
                    continue;
                }
                if a.ancestors()
                    .skip(1)
                    .take_while(|p| *p != n)
                    .any(|p| !named(p, MR, "group") && !named(p, MR, "content"))
                {
                    continue;
                }
                let Some(url) = a
                    .attribute("url")
                    .or(a.attribute("href"))
                    .or(a.attribute((RDF, "resource")))
                    .or(a.attribute("src"))
                    .and_then(|s| resolve(a, s, base))
                else {
                    continue;
                };
                let mut scopes = vec![a];
                scopes.extend(
                    a.ancestors()
                        .skip(1)
                        .take_while(|p| *p != n)
                        .filter(|p| named(*p, MR, "content") || named(*p, MR, "group")),
                );
                scopes.push(n);
                scopes.extend(self.channel);
                // Restrictions can depend on region, time or authentication. Leave these to the publisher.
                if scopes.iter().any(|s| {
                    s.children().any(|v| {
                        named(v, MR, "restriction")
                            || named(v, MR, "status") && v.attribute("state") != Some("active")
                    })
                }) {
                    restricted.insert(url);
                    continue;
                }
                let nearest = |name: &str| {
                    scopes
                        .iter()
                        .find_map(|s| s.children().find(|c| named(*c, MR, name)))
                };
                let credit_scope = scopes.iter().find(|s| {
                    s.children()
                        .any(|c| named(c, MR, "credit") || named(c, MR, "attribution"))
                });
                let mut credits = Vec::new();
                for c in credit_scope
                    .into_iter()
                    .flat_map(|s| s.children())
                    .filter(|c| named(*c, MR, "credit") || named(*c, MR, "attribution"))
                {
                    if let Some(v) = c.text().and_then(clean) {
                        add(
                            &mut credits,
                            &match c.attribute("role") {
                                Some(role) => format!("{role} · {v}"),
                                None => v,
                            },
                        );
                    }
                }
                let rights = nearest("copyright");
                let license = nearest("license");
                for s in scopes.iter().take_while(|s| **s != n) {
                    extra_tags(*s, &mut m.story_tags)
                }
                let media_type = a
                    .attribute("type")
                    .or(a.attribute((ENC, "type")))
                    .or(a.attribute("medium"))
                    .unwrap_or("");
                let path = Url::parse(&url)
                    .ok()
                    .map(|u| u.path().to_lowercase())
                    .unwrap_or_default();
                let ext = path.rsplit('.').next().unwrap_or("");
                let kind = if named(a, MR, "thumbnail") {
                    "image"
                } else {
                    match media_type.split('/').next().unwrap_or("") {
                        "audio" => "audio",
                        "video" => "video",
                        "image" => "image",
                        "" | "application"
                            if media_type.is_empty()
                                || media_type == "application/octet-stream" =>
                        {
                            match ext {
                                "jpg" | "jpeg" | "gif" | "png" | "webp" | "avif" => "image",
                                "mp3" | "m4a" | "aac" | "ogg" | "wav" => "audio",
                                "mp4" | "webm" | "mov" => "video",
                                _ => "file",
                            }
                        }
                        _ => "file",
                    }
                };
                let asset = Asset {
                    url,
                    kind: kind.into(),
                    title: nearest("title")
                        .and_then(|t| t.text())
                        .or(a.attribute("title"))
                        .and_then(clean),
                    caption: nearest("description")
                        .and_then(|t| t.text())
                        .and_then(|s| clean(&crate::content::plain_text(s))),
                    attribution_links: vec![],
                    credits,
                    rights: rights.and_then(|r| r.text()).and_then(clean),
                    rights_url: rights.and_then(|r| resolve(r, r.attribute("url")?, base)),
                    license: license.and_then(|r| r.text()).and_then(clean),
                    license_url: license.and_then(|r| {
                        resolve(r, r.attribute("href").or(r.attribute("url"))?, base)
                    }),
                };
                if let Some(pos) = m.media.iter().position(|v| v.url == asset.url) {
                    if mr && !named(a, MR, "thumbnail") {
                        m.media[pos] = asset
                    }
                } else if m.media.len() < 24 {
                    m.media.push(asset)
                }
            }
            m.media.retain(|a| !restricted.contains(&a.url));
            if m.media.is_empty() && restricted.is_empty() {
                let html = e
                    .content
                    .as_ref()
                    .and_then(|c| c.body.as_deref())
                    .filter(|s| s.contains('<'))
                    .or_else(|| e.summary.as_ref().map(|t| t.content.as_str()));
                if let Some(html) = html.filter(|s| s.contains('<')) {
                    let html_base = e
                        .content
                        .as_ref()
                        .and_then(|c| c.src.as_ref())
                        .and_then(|l| web_url(&l.href, Some(base)))
                        .or_else(|| link.and_then(|l| web_url(l, Some(base))))
                        .unwrap_or_else(|| base.clone());
                    m.media = inline_images(html, &html_base);
                }
            }
        }
        m
    }
}
