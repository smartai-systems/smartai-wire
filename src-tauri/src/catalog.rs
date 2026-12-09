use crate::content::{web_url, Subscription};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    checked_on: String,
    families: std::collections::BTreeMap<String, Vec<String>>,
    topics: Vec<String>,
    pub channels: Vec<Channel>,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Channel {
    pub title: String,
    pub url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
    format: String,
    pub topics: Vec<String>,
    newest_item: String,
}

impl Catalog {
    pub fn bundled() -> Result<Self, String> {
        let mut catalog: Self =
            serde_json::from_str(include_str!("../catalog.json")).map_err(|e| e.to_string())?;
        for channel in &mut catalog.channels {
            let mut url = web_url(&channel.url, None).ok_or("Invalid catalog URL")?;
            url.set_fragment(None);
            channel.url = url.to_string();
        }
        Ok(catalog)
    }

    pub fn channel(&self, url: &str) -> Result<&Channel, String> {
        self.channels
            .iter()
            .find(|c| c.url == url)
            .ok_or_else(|| "Channel not found in this catalog.".into())
    }

    pub fn subscriptions(
        &self,
        topic: &str,
        url: Option<&str>,
    ) -> Result<Vec<Subscription>, String> {
        if !self.topics.iter().any(|t| t == topic) {
            return Err("Topic pack not found.".into());
        }
        let feeds: Vec<_> = self
            .channels
            .iter()
            .filter(|c| c.topics.iter().any(|t| t == topic) && url.is_none_or(|u| c.url == u))
            .map(|c| Subscription {
                url: c.url.clone(),
                title: c.title.clone(),
                folder: vec![topic.to_owned()],
            })
            .collect();
        if feeds.is_empty() {
            return Err("This channel is not in the selected pack.".into());
        }
        Ok(feeds)
    }
}

#[derive(Serialize)]
pub struct Headline {
    pub metadata: crate::metadata::Metadata,
    pub url: Option<String>,
    pub title: String,
    pub published: Option<i64>,
    pub excerpt: String,
}

#[derive(Serialize)]
pub struct Preview {
    pub cached: bool,
    pub headlines: Vec<Headline>,
}

pub fn excerpt(body: &str) -> String {
    let mut chars = body.trim().chars();
    let mut short: String = chars.by_ref().take(170).collect();
    if chars.next().is_some() {
        short.push('…');
    }
    short
}

pub fn cached_headlines(db: &Connection, url: &str) -> rusqlite::Result<Vec<Headline>> {
    let mut stmt = db.prepare(
        "SELECT s.title,s.published,substr(s.body,1,171),s.link,m.details
        FROM story s JOIN feed f ON f.id=s.feed LEFT JOIN story_metadata m ON m.story=s.id WHERE f.url=? AND f.edition=0
        ORDER BY COALESCE(s.published,s.first_seen) DESC,s.id DESC LIMIT 3",
    )?;
    let rows = stmt.query_map(params![url], |r| {
        Ok(Headline {
            metadata: crate::store::read_metadata(r, 4)?,
            url: r.get(3)?,
            title: r.get(0)?,
            published: r.get(1)?,
            excerpt: excerpt(&r.get::<_, String>(2)?),
        })
    })?;
    rows.collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;
    use std::collections::HashSet;
    use std::path::Path;

    #[test]
    fn catalog_and_imports_share_identity_and_folder_memberships() {
        let catalog = Catalog::bundled().unwrap();
        let mut keys = HashSet::new();
        for c in &catalog.channels {
            assert!(keys.insert(&c.url));
            assert!(!c.topics.is_empty() && c.topics.iter().all(|t| catalog.topics.contains(t)));
        }
        let c = catalog
            .channels
            .iter()
            .find(|c| c.topics.len() > 1)
            .unwrap();
        let mut db = store::open(Path::new(":memory:")).unwrap();
        let existing = store::import(
            &mut db,
            vec![Subscription {
                url: c.url.clone(),
                title: "Personal title".into(),
                folder: vec!["My feeds".into()],
            }],
            0,
        )
        .unwrap()
        .ids[0];
        for topic in &c.topics {
            let feeds = catalog.subscriptions(topic, Some(&c.url)).unwrap();
            assert!(store::import(&mut db, feeds, 0).unwrap().new_ids.is_empty());
        }
        let repeated = store::import(
            &mut db,
            catalog.subscriptions(&c.topics[0], None).unwrap(),
            0,
        )
        .unwrap();
        assert!(repeated.ids.contains(&existing) && !repeated.new_ids.contains(&existing));
        let (name, folders): (String, i64) = db
            .query_row(
                "SELECT name,(SELECT count(*) FROM folder WHERE feed=f.id) FROM feed f WHERE id=?",
                [existing],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(name, "Personal title");
        assert_eq!(folders, 1 + c.topics.len() as i64);
        assert!(catalog.subscriptions("unknown", None).is_err());
        assert!(catalog
            .subscriptions(&c.topics[0], Some("https://example.org/"))
            .is_err());
    }
}
