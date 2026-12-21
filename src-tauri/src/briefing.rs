use rusqlite::{params, Connection};
use serde::Serialize;
use std::collections::{BTreeMap, HashSet};

const WEEK: i64 = 7 * 86400;
const SUBJECTS: &[(&str, &[&str])] = &[
    (
        "Artificial intelligence",
        &[
            "ai",
            "artificial intelligence",
            "machine learning",
            "llm",
            "neural network",
            "llms",
        ],
    ),
    (
        "Space exploration",
        &[
            "astronaut",
            "astronauts",
            "spacecraft",
            "nasa",
            "lunar",
            "mars",
            "satellite",
            "satellites",
            "telescope",
        ],
    ),
    (
        "Climate and energy",
        &[
            "climate",
            "warming",
            "renewable",
            "solar power",
            "emissions",
            "battery",
            "batteries",
        ],
    ),
    (
        "Brain and behavior",
        &[
            "brain",
            "memory",
            "cognition",
            "neuroscience",
            "psychology",
            "mental health",
            "depression",
        ],
    ),
    (
        "Genetics",
        &[
            "gene", "genes", "genome", "genetics", "genomic", "dna", "crispr",
        ],
    ),
    (
        "Public health",
        &[
            "vaccine",
            "vaccines",
            "public health",
            "outbreak",
            "epidemic",
            "pandemic",
        ],
    ),
    (
        "Cancer research",
        &["cancer", "oncology", "tumor", "tumour", "leukemia"],
    ),
    (
        "Computing hardware",
        &[
            "chip",
            "chips",
            "semiconductor",
            "semiconductors",
            "processor",
            "processors",
            "gpu",
        ],
    ),
    (
        "Cybersecurity",
        &[
            "cybersecurity",
            "ransomware",
            "malware",
            "data breach",
            "phishing",
        ],
    ),
    ("Quantum science", &["quantum", "qubit", "qubits"]),
    ("Robotics", &["robot", "robots", "robotic", "robotics"]),
    (
        "Software development",
        &[
            "software",
            "compiler",
            "open source",
            "programming",
            "developer",
            "developers",
        ],
    ),
    (
        "Physics",
        &[
            "particle",
            "particles",
            "physics",
            "superconductor",
            "superconductivity",
            "photon",
        ],
    ),
    (
        "Ecology",
        &[
            "biodiversity",
            "ecosystem",
            "ecosystems",
            "wildlife",
            "conservation",
            "ecology",
        ],
    ),
];
const PLACES: &[(&str, &[&str])] = &[
    (
        "United States",
        &[
            "united states",
            "washington dc",
            "california",
            "new york",
            "usa",
        ],
    ),
    ("China", &["china", "beijing", "shanghai"]),
    ("India", &["india", "new delhi", "bengaluru"]),
    (
        "United Kingdom",
        &["united kingdom", "britain", "england", "scotland", "london"],
    ),
    ("Japan", &["japan", "tokyo"]),
    ("Germany", &["germany", "berlin"]),
    ("France", &["france", "paris"]),
    ("Canada", &["canada", "ottawa", "toronto"]),
    ("Australia", &["australia", "sydney"]),
    ("Brazil", &["brazil", "brasilia"]),
    ("South Korea", &["south korea", "seoul"]),
    ("South Africa", &["south africa", "cape town"]),
    ("Ukraine", &["ukraine", "kyiv"]),
    ("Mexico", &["mexico"]),
    ("Kenya", &["kenya", "nairobi"]),
    ("Indonesia", &["indonesia", "jakarta"]),
    ("Nigeria", &["nigeria", "lagos"]),
    ("European Union", &["european union"]),
    ("Taiwan", &["taiwan", "taipei"]),
];
#[derive(Serialize, Clone)]
pub struct Headline {
    #[serde(rename = "mediaKind")]
    media_kind: Option<String>,
    url: Option<String>,
    id: i64,
    feed: i64,
    title: String,
    publisher: String,
}
#[derive(Default, Serialize)]
pub struct Coverage {
    name: String,
    current: usize,
    previous: usize,
    examples: Vec<Headline>,
}
#[derive(Default, Serialize)]
pub struct Briefing {
    activity: [usize; 7],
    stories: usize,
    previous: usize,
    sources: usize,
    subjects: Vec<Coverage>,
    places: Vec<Coverage>,
    latest: Vec<Headline>,
}
fn named(text: &str, phrase: &str) -> bool {
    text.match_indices(phrase).any(|(i, _)| {
        text.as_bytes()
            .get(i.wrapping_sub(1))
            .is_none_or(|b| *b == b' ')
            && text
                .as_bytes()
                .get(i + phrase.len())
                .is_none_or(|b| *b == b' ')
    })
}
fn record(
    groups: &mut BTreeMap<&'static str, Coverage>,
    rules: &'static [(&str, &[&str])],
    text: &str,
    story: &Headline,
    current: bool,
) {
    for &(name, words) in rules {
        if words.iter().any(|w| named(text, w)) {
            let group = groups.entry(name).or_insert_with(|| Coverage {
                name: name.into(),
                ..Default::default()
            });
            if current {
                group.current += 1;
                if group.examples.len() < 3 {
                    group.examples.push(story.clone())
                }
            } else {
                group.previous += 1
            }
        }
    }
}
fn ranked(groups: BTreeMap<&str, Coverage>, trend: bool) -> Vec<Coverage> {
    let mut rows: Vec<_> = groups.into_values().filter(|g| g.current > 0).collect();
    rows.sort_by_key(|g| {
        std::cmp::Reverse((
            if trend {
                g.current as i64 - g.previous as i64
            } else {
                0
            },
            g.current,
        ))
    });
    rows.truncate(5);
    rows
}
fn publisher_key(h: &Headline) -> String {
    let host = h.url.as_deref().and_then(|s| url::Url::parse(s).ok())
        .and_then(|u| u.host_str().map(|s| s.trim_start_matches("www.").to_lowercase()));
    match host.as_deref() {
        Some(s) if s.ends_with(".nasa.gov") => "nasa.gov".into(),
        Some("esahubble.org" | "esawebb.org") => "esa.int".into(),
        Some(s) if s.ends_with(".universetoday.com") => "universetoday.com".into(),
        Some(s) if s.ends_with(".mongabay.com") => "mongabay.com".into(),
        _ => host.unwrap_or_else(|| h.publisher.trim().to_lowercase()),
    }
}

// Keep at most ten candidates per outlet. Take one per outlet before repeating.
fn balanced(mut groups: BTreeMap<String, Vec<(usize,Headline)>>) -> Vec<Headline> {
    let mut result = Vec::new();
    let mut last = String::new();
    let mut counts = BTreeMap::<String,usize>::new();
    while result.len() < 10 {
        let next = groups.iter().filter(|(_,v)| !v.is_empty())
            .min_by_key(|(key,items)| (counts.get(*key).copied().unwrap_or(0), **key == last, items[0].0))
            .map(|(key,_)| key.clone());
        let Some(key) = next else { break };
        result.push(groups.get_mut(&key).unwrap().remove(0).1);
        *counts.entry(key.clone()).or_default() += 1;
        last = key;
    }
    result
}

pub fn load(db: &Connection, now: i64) -> rusqlite::Result<Briefing> {
    let mut stmt=db.prepare("SELECT s.id,s.feed,s.title,s.publisher,COALESCE(s.published,s.first_seen),s.link,(SELECT json_extract(details,'$.media[0].kind') FROM story_metadata WHERE story=s.id)
 FROM story s JOIN feed f ON f.id=s.feed WHERE f.enabled AND s.in_edition AND COALESCE(s.published,s.first_seen) BETWEEN ?1 AND ?2
 ORDER BY COALESCE(s.published,s.first_seen) DESC,s.id DESC")?;
    let mut rows = stmt.query(params![now - 2 * WEEK + 1, now])?;
    let mut b = Briefing::default();
    let mut candidates = BTreeMap::<String,Vec<(usize,Headline)>>::new();
    let mut feeds = HashSet::new();
    let mut subjects = BTreeMap::new();
    let mut places = BTreeMap::new();
    while let Some(r) = rows.next()? {
        let h = Headline {
            media_kind: r.get(6)?,
            url: r.get(5)?,
            id: r.get(0)?,
            feed: r.get(1)?,
            title: r.get(2)?,
            publisher: r.get(3)?,
        };
        let current = r.get::<_, i64>(4)? > now - WEEK;
        if current {
            let days_ago = ((now - r.get::<_, i64>(4)?) / 86400) as usize;
            b.activity[6 - days_ago] += 1;
            b.stories += 1;
            feeds.insert(h.feed);
            let group = candidates.entry(publisher_key(&h)).or_default();
            if group.len() < 10 {
                group.push((b.stories,h.clone()));
            }
        } else {
            b.previous += 1
        }
        let text = h
            .title
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        record(&mut subjects, SUBJECTS, &text, &h, current);
        record(&mut places, PLACES, &text, &h, current);
    }
    b.latest = balanced(candidates);
    b.sources = feeds.len();
    b.subjects = ranked(subjects, b.previous > 0);
    b.places = ranked(places, false);
    Ok(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mix_separates_publishers_in_the_opening_ten() {
        let db = crate::store::open(std::path::Path::new(":memory:")).unwrap();
        db.execute_batch("INSERT INTO feed(id,name,url) VALUES(1,'Feed','https://example.org/rss')").unwrap();
        for i in 0..25 {
            let host=if i < 17 { "universetoday.com".to_string() } else { format!("{}.edu",i%4) };
            db.execute("INSERT INTO story(feed,external_id,title,publisher,body,kind,first_seen,link) VALUES(1,?1,'Space','Feed','','rss',?2,?3)",
                params![i.to_string(),1800000-i,format!("https://{host}/item/{i}")]).unwrap();
        }
        let b=load(&db,1800000).unwrap();
        assert_eq!(b.latest.len(),10);
        assert_eq!(b.latest.iter().take(5).map(publisher_key).collect::<HashSet<_>>().len(),5);
        assert_eq!(b.latest.iter().filter(|x| publisher_key(x)=="universetoday.com").count(),2);
    }
    #[test]
    fn windows_and_word_boundaries() {
        let db = crate::store::open(std::path::Path::new(":memory:")).unwrap();
        db.execute_batch("INSERT INTO feed(id,name,url) VALUES(1,'Bulletin','https://example.org/rss');
 INSERT INTO story(feed,external_id,title,publisher,body,kind,first_seen) VALUES
 (1,'a','AI chips in Japan','Bulletin','','rss',1800000),(1,'b','AI and quantum physics','Bulletin','','rss',1195200),
 (1,'c','Chair repairs','Bulletin','','rss',1799999),(1,'d','Future robots','Bulletin','','rss',1800001);").unwrap();
        let b = load(&db, 1800000).unwrap();
        assert_eq!((b.stories, b.previous, b.sources), (2, 1, 1));
        assert_eq!(b.activity, [0, 0, 0, 0, 0, 0, 2]);
        let ai = b
            .subjects
            .iter()
            .find(|g| g.name == "Artificial intelligence")
            .unwrap();
        assert_eq!((ai.current, ai.previous), (1, 1));
        assert_eq!(b.places[0].name, "Japan");
    }
}
