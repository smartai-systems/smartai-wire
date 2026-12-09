//! Project RDF/XML syndication resources onto the RSS 1.0 shape understood by feed-rs.
//! Keep the original XML for publisher metadata and media attribution.
use crate::metadata::resolve;
use quick_xml::escape::escape;
use roxmltree::Node;
use std::collections::{HashMap, HashSet};
use url::Url;

pub const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
pub const RSS1: &str = "http://purl.org/rss/1.0/";
pub const RSS11: &str = "http://purl.org/net/rss1.1#";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const CONTENT: &str = "http://purl.org/rss/1.0/modules/content/";

fn resource(n: Node, name: &str) -> bool {
    let name11 = if name == "channel" { "Channel" } else { name };
    n.has_tag_name((RSS1, name))
        || n.has_tag_name((RSS11, name11))
        || (n.has_tag_name((RDF, "Description"))
            && n.children().any(|p| {
                p.has_tag_name((RDF, "type"))
                    && p.attribute((RDF, "resource")).is_some_and(|ty| {
                        ty.strip_prefix(RSS1) == Some(name)
                            || ty.strip_prefix(RSS11) == Some(name11)
                    })
            }))
}

pub fn is_root(n: Node) -> bool {
    n.has_tag_name((RDF, "RDF")) || n.has_tag_name((RDF, "Description")) || resource(n, "channel")
}

pub fn channel<'a>(root: Node<'a, 'a>) -> Option<Node<'a, 'a>> {
    if root.has_tag_name((RDF, "RDF")) {
        root.children().find(|n| resource(*n, "channel"))
    } else {
        resource(root, "channel").then_some(root)
    }
}

pub fn items<'a>(root: Node<'a, 'a>, channel: Node<'a, 'a>, base: &Url) -> Vec<Node<'a, 'a>> {
    let siblings: Vec<_> = root.children().filter(|n| resource(*n, "item")).collect();
    let by_uri: HashMap<_, _> = siblings
        .iter()
        .filter_map(|n| Some((identity(*n, n.attribute((RDF, "about"))?, base)?, *n)))
        .collect();
    if let Some(list) = channel
        .children()
        .find(|n| n.has_tag_name((RSS1, "items")) || n.has_tag_name((RSS11, "items")))
    {
        let members = list
            .children()
            .find(|n| n.has_tag_name((RDF, "Seq")))
            .unwrap_or(list);
        let mut seen = HashSet::new();
        let ordered: Vec<_> = members
            .children()
            .filter_map(|n| {
                if resource(n, "item") {
                    return n
                        .attribute((RDF, "about"))
                        .and_then(|v| identity(n, v, base))
                        .and_then(|u| by_uri.get(&u).copied())
                        .or(Some(n));
                }
                if !n.has_tag_name((RDF, "li")) && !n.has_tag_name((RDF, "Description")) {
                    return None;
                }
                let uri = n
                    .attribute((RDF, "resource"))
                    .or_else(|| n.attribute((RDF, "about")))?;
                by_uri.get(&identity(n, uri, base)?).copied()
            })
            .filter(|n| seen.insert(n.id()))
            .collect();
        if !ordered.is_empty() {
            return ordered;
        }
    }
    siblings
}

// RDF identities, including URNs, are graph keys. Only HTTP(S) links reach the reader.
fn identity(n: Node, value: &str, base: &Url) -> Option<Url> {
    let bases: Vec<_> = n
        .ancestors()
        .filter_map(|a| a.attribute((roxmltree::NS_XML_URI, "base")))
        .collect();
    let base = bases
        .into_iter()
        .rev()
        .try_fold(base.clone(), |url, part| url.join(part).ok())?;
    base.join(value).ok()
}

fn field(xml: &mut String, tag: &str, value: &str) {
    use std::fmt::Write;
    write!(xml, "<{tag}>{}</{tag}>", escape(value)).unwrap();
}

fn properties(xml: &mut String, node: Node, base: &Url) {
    let mut linked = false;
    for a in node
        .attributes()
        .filter(|a| matches!(a.namespace(), Some(RSS1 | RSS11)))
    {
        match a.name() {
            "title" | "description" => field(xml, a.name(), a.value()),
            "link" => {
                if let Some(url) = resolve(node, a.value(), base) {
                    field(xml, "link", &url);
                    linked = true;
                }
            }
            _ => {}
        }
    }
    for n in node.children().filter(Node::is_element) {
        let name = n.tag_name();
        let value = if n.children().any(|c| c.is_element())
            && matches!(name.name(), "description" | "encoded")
        {
            let range = n.first_child().unwrap().range().start..n.last_child().unwrap().range().end;
            &n.document().input_text()[range]
        } else {
            n.text().unwrap_or("").trim()
        };
        match (name.namespace(), name.name()) {
            (Some(RSS1 | RSS11), "link") => {
                if let Some(url) = resolve(n, n.attribute((RDF, "resource")).unwrap_or(value), base)
                {
                    field(xml, "link", &url);
                    linked = true;
                }
            }
            (Some(RSS1 | RSS11), "title" | "description") => field(xml, name.name(), value),
            (Some(DC), "creator" | "date" | "rights" | "subject" | "language" | "description") => {
                field(xml, &format!("dc:{}", name.name()), value)
            }
            (Some(CONTENT), "encoded") => field(xml, "content:encoded", value),
            _ => {}
        }
    }
    if !linked {
        if let Some(url) = node
            .attribute((RDF, "about"))
            .and_then(|u| resolve(node, u, base))
        {
            field(xml, "link", &url);
        }
    }
}

pub fn feed_xml(root: Node, base: &Url) -> Result<String, String> {
    let ch = channel(root).ok_or("This RDF document does not contain an RSS channel.")?;
    let mut xml = format!(
        r#"<rdf:RDF xmlns:rdf="{RDF}" xmlns="{RSS1}" xmlns:dc="{DC}" xmlns:content="{CONTENT}"><channel>"#
    );
    properties(&mut xml, ch, base);
    xml.push_str("</channel>");
    for n in items(root, ch, base).into_iter().take(1000) {
        xml.push_str("<item>");
        properties(&mut xml, n, base);
        xml.push_str("</item>");
    }
    xml.push_str("</rdf:RDF>");
    Ok(xml)
}
