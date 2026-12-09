use crate::content::{Story, Subscription, FRONTIER};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

type DbResult<T> = rusqlite::Result<T>;
pub const PAGE: usize = 60;

pub fn protect_connection(db: &Connection) -> DbResult<()> {
    db.set_db_config(rusqlite::config::DbConfig::SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.pragma_update(None, "trusted_schema", false)?;
    Ok(())
}

pub fn open(path: &Path) -> DbResult<Connection> {
    let mut db = Connection::open(path)?;
    protect_connection(&db)?;
    db.busy_timeout(std::time::Duration::from_secs(10))?;
    db.execute_batch("PRAGMA foreign_keys=ON; PRAGMA journal_mode=WAL;
      CREATE TABLE IF NOT EXISTS feed(
        id INTEGER PRIMARY KEY, url TEXT NOT NULL, name TEXT NOT NULL, edition INTEGER NOT NULL DEFAULT 0,
        enabled INTEGER NOT NULL DEFAULT 1, epoch INTEGER NOT NULL DEFAULT 0,
        etag TEXT, modified TEXT, checked INTEGER, edition_at INTEGER, error TEXT, UNIQUE(url,edition));
      CREATE TABLE IF NOT EXISTS pinned_feed(feed INTEGER PRIMARY KEY REFERENCES feed(id) ON DELETE CASCADE);
      CREATE TABLE IF NOT EXISTS folder(feed INTEGER REFERENCES feed(id) ON DELETE CASCADE,
        path TEXT NOT NULL, PRIMARY KEY(feed,path));
      CREATE TABLE IF NOT EXISTS story(id INTEGER PRIMARY KEY, feed INTEGER NOT NULL REFERENCES feed(id),
        external_id TEXT NOT NULL, title TEXT NOT NULL, publisher TEXT NOT NULL, link TEXT,
        body TEXT NOT NULL, kind TEXT NOT NULL, published INTEGER, first_seen INTEGER NOT NULL,
        is_read INTEGER NOT NULL DEFAULT 0, saved INTEGER NOT NULL DEFAULT 0,
        in_edition INTEGER NOT NULL DEFAULT 1, UNIQUE(feed, external_id));
      CREATE INDEX IF NOT EXISTS story_date ON story(COALESCE(published, first_seen) DESC, id DESC);
      CREATE VIRTUAL TABLE IF NOT EXISTS story_search USING fts5(title,publisher,body,content='story',content_rowid='id');
      CREATE TRIGGER IF NOT EXISTS story_insert AFTER INSERT ON story BEGIN
        INSERT INTO story_search(rowid,title,publisher,body) VALUES(new.id,new.title,new.publisher,new.body); END;
      CREATE TRIGGER IF NOT EXISTS story_delete AFTER DELETE ON story BEGIN
        INSERT INTO story_search(story_search,rowid,title,publisher,body) VALUES('delete',old.id,old.title,old.publisher,old.body); END;
      CREATE TRIGGER IF NOT EXISTS story_edit AFTER UPDATE OF title,publisher,body ON story
        WHEN old.title!=new.title OR old.publisher!=new.publisher OR old.body!=new.body BEGIN
        INSERT INTO story_search(story_search,rowid,title,publisher,body) VALUES('delete',old.id,old.title,old.publisher,old.body);
        INSERT INTO story_search(rowid,title,publisher,body) VALUES(new.id,new.title,new.publisher,new.body); END;")?;
    let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
    let version: i64 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version == 0 {
        tx.execute_batch("CREATE TABLE story_metadata(story INTEGER PRIMARY KEY REFERENCES story(id) ON DELETE CASCADE, details TEXT NOT NULL);
          CREATE TABLE story_tag(story INTEGER NOT NULL REFERENCES story(id) ON DELETE CASCADE, tag TEXT NOT NULL, PRIMARY KEY(story,tag));
          CREATE INDEX story_tag_lookup ON story_tag(tag,story);
          UPDATE feed SET etag=NULL,modified=NULL WHERE edition=0;
          PRAGMA user_version=1;")?;
    }
    tx.commit()?;
    Ok(db)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    added: usize,
    existing: usize,
    skipped: usize,
    pub ids: Vec<i64>,
    pub new_ids: Vec<i64>,
}
pub fn import(
    db: &mut Connection,
    feeds: Vec<Subscription>,
    skipped: usize,
) -> DbResult<ImportReport> {
    let tx = db.transaction()?;
    let report = import_in(&tx, feeds, skipped)?;
    tx.commit()?;
    Ok(report)
}
fn import_in(tx: &Connection, feeds: Vec<Subscription>, skipped: usize) -> DbResult<ImportReport> {
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    let mut new_ids = Vec::new();
    for sub in feeds {
        let activated = tx.execute(
            "INSERT INTO feed(url,name) VALUES(?1,?2) ON CONFLICT(url,edition) DO UPDATE SET enabled=1,epoch=epoch+1,checked=NULL,etag=NULL,modified=NULL,error=NULL WHERE NOT enabled",
            params![sub.url, sub.title],
        )?;
        let id: i64 = tx.query_row(
            "SELECT id FROM feed WHERE url=? AND edition=0",
            [&sub.url],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT OR IGNORE INTO folder(feed,path) VALUES(?,?)",
            params![id, serde_json::to_string(&sub.folder).unwrap()],
        )?;
        if activated > 0 {
            new_ids.push(id);
        }
        if seen.insert(id) {
            ids.push(id);
        }
    }
    Ok(ImportReport {
        added: new_ids.len(),
        existing: ids.len() - new_ids.len(),
        new_ids,
        skipped,
        ids,
    })
}

pub fn unsubscribe(db: &mut Connection, id: i64) -> DbResult<()> {
    let tx = db.transaction()?;
    if tx.execute(
        "UPDATE feed SET enabled=0,epoch=epoch+1 WHERE id=? AND enabled AND NOT edition",
        [id],
    )? > 0
    {
        tx.execute("DELETE FROM pinned_feed WHERE feed=?", [id])?;
        tx.execute("DELETE FROM folder WHERE feed=?", [id])?;
        tx.execute("DELETE FROM story WHERE feed=? AND NOT saved", [id])?;
    }
    tx.commit()
}
pub fn set_frontier(db: &mut Connection, enabled: bool) -> DbResult<i64> {
    let tx = db.transaction()?;
    tx.execute("INSERT INTO feed(url,name,edition,enabled) VALUES(?1,'The Frontier',1,?2)
        ON CONFLICT(url,edition) DO UPDATE SET enabled=excluded.enabled,epoch=epoch+1,etag=NULL,modified=NULL,error=NULL
        WHERE enabled!=excluded.enabled",params![FRONTIER,enabled])?;
    let id = tx.query_row("SELECT id FROM feed WHERE edition=1", [], |r| r.get(0))?;
    if !enabled {
        tx.execute("DELETE FROM story WHERE feed=? AND saved=0", [id])?;
    }
    tx.commit()?;
    Ok(id)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pinned: bool,
    id: i64,
    url: String,
    name: String,
    edition: bool,
    enabled: bool,
    folders: Vec<Vec<String>>,
    checked: Option<i64>,
    error: Option<String>,
    edition_at: Option<i64>,
    unread: i64,
}
#[derive(Serialize)]
pub struct Library {
    feeds: Vec<Feed>,
    all: i64,
    unread: i64,
    saved: i64,
}
pub fn library(db: &Connection) -> DbResult<Library> {
    let mut folders: HashMap<i64, Vec<Vec<String>>> = HashMap::new();
    let mut paths = db.prepare("SELECT feed,path FROM folder ORDER BY path")?;
    for row in paths.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))? {
        let (id, path) = row?;
        folders
            .entry(id)
            .or_default()
            .push(serde_json::from_str(&path).unwrap_or_default());
    }
    let mut sql = db.prepare(
        "SELECT f.id,name,edition,enabled,checked,error,edition_at,
      (SELECT COUNT(*) FROM story s WHERE s.feed=f.id AND is_read=0 AND in_edition=1), f.url,
      EXISTS(SELECT 1 FROM pinned_feed WHERE feed=f.id)
      FROM feed f WHERE f.enabled OR f.edition ORDER BY name COLLATE NOCASE,id",
    )?;
    let feeds = sql
        .query_map([], |r| {
            let id = r.get(0)?;
            Ok(Feed {
                pinned: r.get(9)?,
                id,
                name: r.get(1)?,
                edition: r.get(2)?,
                enabled: r.get(3)?,
                folders: folders.remove(&id).unwrap_or_default(),
                checked: r.get(4)?,
                error: r.get(5)?,
                edition_at: r.get(6)?,
                unread: r.get(7)?,
                url: r.get(8)?,
            })
        })?
        .collect::<DbResult<_>>()?;
    let (all,unread,saved)=db.query_row("SELECT COUNT(*) FILTER(WHERE f.enabled AND s.in_edition),COUNT(*) FILTER(WHERE f.enabled AND s.in_edition AND NOT s.is_read),COUNT(*) FILTER(WHERE s.saved) FROM story s JOIN feed f ON f.id=s.feed",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
    Ok(Library {
        feeds,
        all,
        unread,
        saved,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Card {
    media_kind: Option<String>,
    id: i64,
    title: String,
    publisher: String,
    published: Option<i64>,
    first_seen: i64,
    is_read: bool,
    saved: bool,
    kind: String,
    edition: bool,
}
fn card(r: &Row) -> DbResult<Card> {
    Ok(Card {
        media_kind: r.get(9)?,
        id: r.get(0)?,
        title: r.get(1)?,
        publisher: r.get(2)?,
        published: r.get(3)?,
        first_seen: r.get(4)?,
        is_read: r.get(5)?,
        saved: r.get(6)?,
        kind: r.get(7)?,
        edition: r.get(8)?,
    })
}
const FIELDS: &str =
    "s.id,s.title,s.publisher,s.published,s.first_seen,s.is_read,s.saved,s.kind,f.edition,(SELECT json_extract(details,'$.media[0].kind') FROM story_metadata WHERE story=s.id)";
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Page {
    stories: Vec<Card>,
    has_more: bool,
}
pub fn list(
    db: &Connection,
    view: &str,
    feed: Option<i64>,
    search: &str,
    tag: Option<&str>,
    offset: usize,
) -> DbResult<Page> {
    let condition = match view {
        "saved" => "s.saved=1",
        "unread" => "f.enabled AND s.in_edition AND s.is_read=0",
        _ => "f.enabled AND s.in_edition",
    };
    let terms: Vec<_> = search
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|s| !s.is_empty())
        .take(16)
        .map(|w| {
            format!(
                "\"{}\"*",
                w.chars().take(100).collect::<String>().replace('"', "\"\"")
            )
        })
        .collect();
    let mut query=format!("SELECT {FIELDS} FROM story s JOIN feed f ON f.id=s.feed WHERE {condition} AND (?1 IS NULL OR s.feed=?1) AND (?4 IS NULL OR s.id IN (SELECT story FROM story_tag WHERE tag=?4))");
    if !terms.is_empty() {
        query.push_str(" AND s.id IN (SELECT rowid FROM story_search WHERE story_search MATCH ?5)");
    }
    query
        .push_str(" ORDER BY COALESCE(s.published,s.first_seen) DESC,s.id DESC LIMIT ?2 OFFSET ?3");
    let mut stmt = db.prepare(&query)?;
    let tag = tag.map(|s| s.trim().to_lowercase());
    let limit = (PAGE + 1) as i64;
    let offset = i64::try_from(offset).unwrap_or(i64::MAX);
    let mut stories = if terms.is_empty() {
        stmt.query_map(params![feed, limit, offset, tag], card)?
            .collect::<DbResult<Vec<_>>>()?
    } else {
        stmt.query_map(params![feed, limit, offset, tag, terms.join(" AND ")], card)?
            .collect::<DbResult<Vec<_>>>()?
    };
    let has_more = stories.len() > PAGE;
    stories.truncate(PAGE);
    Ok(Page { stories, has_more })
}

#[derive(Serialize)]
pub struct Article {
    metadata: crate::metadata::Metadata,
    #[serde(flatten)]
    card: Card,
    body: String,
    url: Option<String>,
}
pub fn read_metadata(row: &Row, index: usize) -> DbResult<crate::metadata::Metadata> {
    let raw: Option<String> = row.get(index)?;
    raw.map(|s| {
        serde_json::from_str(&s).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(
                index,
                rusqlite::types::Type::Text,
                Box::new(e),
            )
        })
    })
    .transpose()
    .map(Option::unwrap_or_default)
}

pub fn article(db: &Connection, id: i64) -> DbResult<Article> {
    db.query_row(
        &format!(
            "SELECT {FIELDS},s.body,s.link,m.details FROM story s JOIN feed f ON f.id=s.feed LEFT JOIN story_metadata m ON m.story=s.id WHERE s.id=?"
        ),
        [id],
        |r| {
            Ok(Article {
                metadata: read_metadata(r,12)?,
                card: card(r)?,
                body: r.get(10)?,
                url: r.get(11)?,
            })
        },
    )
}
pub fn flags(db: &Connection, id: i64, read: Option<bool>, saved: Option<bool>) -> DbResult<()> {
    if db.execute(
        "UPDATE story SET is_read=COALESCE(?2,is_read),saved=COALESCE(?3,saved) WHERE id=?1",
        params![id, read, saved],
    )? == 0
    {
        return Err(rusqlite::Error::QueryReturnedNoRows);
    }
    Ok(())
}

pub struct Target {
    pub id: i64,
    pub url: String,
    pub name: String,
    pub edition: bool,
    pub epoch: i64,
    pub etag: Option<String>,
    pub modified: Option<String>,
}
pub fn target(db: &Connection, id: i64) -> DbResult<Target> {
    db.query_row(
        "SELECT id,url,name,edition,epoch,etag,modified FROM feed WHERE id=? AND enabled",
        [id],
        |r| {
            Ok(Target {
                id: r.get(0)?,
                url: r.get(1)?,
                name: r.get(2)?,
                edition: r.get(3)?,
                epoch: r.get(4)?,
                etag: r.get(5)?,
                modified: r.get(6)?,
            })
        },
    )
}
pub fn commit_feed(
    db: &mut Connection,
    t: &Target,
    stories: &[Story],
    edition_at: Option<i64>,
    etag: Option<&str>,
    modified: Option<&str>,
) -> DbResult<()> {
    let tx = db.transaction()?;
    commit_in(&tx, t, stories, edition_at, etag, modified)?;
    tx.commit()
}
pub fn subscribe_download(
    db: &mut Connection,
    sub: Subscription,
    stories: &[Story],
) -> DbResult<ImportReport> {
    let tx = db.transaction()?;
    let report = import_in(&tx, vec![sub], 0)?;
    if !report.new_ids.is_empty() {
        let t = target(&tx, report.ids[0])?;
        commit_in(&tx, &t, stories, None, None, None)?;
    }
    tx.commit()?;
    Ok(report)
}
fn commit_in(
    tx: &Connection,
    t: &Target,
    stories: &[Story],
    edition_at: Option<i64>,
    etag: Option<&str>,
    modified: Option<&str>,
) -> DbResult<()> {
    let active: Option<Option<i64>> = tx
        .query_row(
            "SELECT edition_at FROM feed WHERE id=? AND epoch=? AND enabled",
            params![t.id, t.epoch],
            |r| r.get(0),
        )
        .optional()?;
    let Some(previous) = active else {
        return Ok(());
    };
    if t.edition && edition_at < previous {
        return Ok(());
    }
    if t.edition {
        tx.execute("UPDATE story SET in_edition=0 WHERE feed=?", [t.id])?;
    }
    let now = chrono::Utc::now().timestamp();
    {
        let mut insert=tx.prepare("INSERT INTO story(feed,external_id,title,publisher,link,body,kind,published,first_seen)
          VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(feed,external_id) DO UPDATE SET
          title=excluded.title,publisher=excluded.publisher,link=COALESCE(excluded.link,story.link),
          body=CASE WHEN excluded.body='' THEN story.body ELSE excluded.body END,kind=excluded.kind,
          published=COALESCE(excluded.published,story.published),in_edition=1 RETURNING id")?;
        let mut details =
            tx.prepare("INSERT OR REPLACE INTO story_metadata(story,details) VALUES(?,?)")?;
        let mut clear = tx.prepare("DELETE FROM story_tag WHERE story=?")?;
        let mut tag = tx.prepare("INSERT OR IGNORE INTO story_tag(story,tag) VALUES(?,?)")?;
        for s in stories {
            let id: i64 = insert.query_row(
                params![
                    t.id,
                    s.key,
                    s.title,
                    s.publisher,
                    s.url,
                    s.body,
                    s.kind,
                    s.published,
                    now
                ],
                |r| r.get(0),
            )?;
            if !t.edition {
                let json = serde_json::to_string(&s.metadata)
                    .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                details.execute(params![id, json])?;
                clear.execute([id])?;
                for label in s.metadata.story_tags.iter().chain(&s.metadata.channel_tags) {
                    tag.execute(params![id, label.to_lowercase()])?;
                }
            }
        }
    }
    if t.edition {
        tx.execute(
            "DELETE FROM story WHERE feed=? AND in_edition=0 AND saved=0",
            [t.id],
        )?;
    }
    tx.execute(
        "UPDATE feed SET checked=?,edition_at=?,etag=?,modified=?,error=NULL WHERE id=?",
        params![now, edition_at, etag, modified, t.id],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_treats_reader_text_and_tags_as_data() {
        let mut db = open(Path::new(":memory:")).unwrap();
        let url = url::Url::parse("https://publisher.example/feed").unwrap();
        let mut stories = crate::content::rss(b"<rss version='2.0'><channel><title>Notes</title><item><title>Field guide</title><link>https://publisher.example/one</link></item><item><title>Other news</title><link>https://publisher.example/two</link></item></channel></rss>", &url, "Notes").unwrap();
        stories[0]
            .metadata
            .story_tags
            .push("Editor's choice".into());
        let feed = Subscription {
            url: url.to_string(),
            title: "Editor's news".into(),
            folder: vec![],
        };
        subscribe_download(&mut db, feed, &stories).unwrap();
        assert!(list(&db, "all", None, "field OR other", None, 0)
            .unwrap()
            .stories
            .is_empty());
        assert_eq!(
            list(&db, "all", None, "\"field\"", Some("Editor's choice"), 0)
                .unwrap()
                .stories
                .len(),
            1
        );
        assert_eq!(
            list(&db, "all", None, "", None, 0).unwrap().stories.len(),
            2
        );
    }

    #[test]
    fn unsubscribe_and_resubscribe_preserve_saved_and_reject_stale_refresh() {
        let mut db = open(Path::new(":memory:")).unwrap();
        let sub = || Subscription {
            url: "https://example.org/rss".into(),
            title: "Test".into(),
            folder: vec!["Old folder".into()],
        };
        let stories=crate::content::rss(b"<rss version='2.0'><channel><title>Test</title><item><title>One</title></item><item><title>Two</title></item></channel></rss>",&url::Url::parse(&sub().url).unwrap(),"Test").unwrap();
        let id = subscribe_download(&mut db, sub(), &stories).unwrap().ids[0];
        let old = target(&db, id).unwrap();
        let saved = list(&db, "all", None, "", None, 0).unwrap().stories[0].id;
        flags(&db, saved, None, Some(true)).unwrap();
        unsubscribe(&mut db, id).unwrap();
        commit_feed(&mut db, &old, &stories, None, None, None).unwrap();
        assert!(library(&db).unwrap().feeds.is_empty());
        assert_eq!(library(&db).unwrap().saved, 1);
        assert_eq!(
            db.query_row("SELECT count(*) FROM story", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            subscribe_download(&mut db, sub(), &stories)
                .unwrap()
                .new_ids,
            [id]
        );
        assert_eq!(
            list(&db, "saved", None, "", None, 0).unwrap().stories[0].id,
            saved
        );
    }
    #[test]
    fn alpha_upgrade_keeps_saved_rows_and_revalidates_feeds_once() {
        // Recreate the alpha schema in a disposable on-disk library to exercise reopening.
        let path = std::env::temp_dir().join(format!(
            "wire-metadata-upgrade-{}-{}.sqlite3",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        {
            let db = open(&path).unwrap();
            db.execute_batch("DROP TABLE story_tag; DROP TABLE story_metadata; PRAGMA user_version=0;
                INSERT INTO feed(id,url,name,etag,modified) VALUES(1,'https://example.org/feed','Legacy','old','yesterday');
                INSERT INTO story(id,feed,external_id,title,publisher,body,kind,first_seen,saved) VALUES(1,1,'legacy','Archive','Legacy','Saved text','Feed story',1,1);").unwrap();
        }
        {
            let db = open(&path).unwrap();
            let old = article(&db, 1).unwrap();
            assert!(old.card.saved);
            assert_eq!(old.body, "Saved text");
            assert!(old.metadata.media.is_empty());
            assert!(target(&db, 1).unwrap().etag.is_none());
            db.execute("UPDATE feed SET etag='new' WHERE id=1", [])
                .unwrap();
        }
        assert_eq!(
            target(&open(&path).unwrap(), 1).unwrap().etag.as_deref(),
            Some("new")
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn refreshed_topics_replace_old_filters_and_preserve_saved_stories() {
        let mut db = open(Path::new(":memory:")).unwrap();
        let id = import(
            &mut db,
            vec![Subscription {
                url: "https://example.org/rss".into(),
                title: "Test".into(),
                folder: vec![],
            }],
            0,
        )
        .unwrap()
        .ids[0];
        let target = target(&db, id).unwrap();
        let mut stories=crate::content::rss(b"<rss version='2.0'><channel><title>Science</title><category>Research</category><item><title>Findings</title><category>Space</category></item><item><title>Release</title><category>Aerospace</category></item></channel></rss>",&url::Url::parse(&target.url).unwrap(),"Test").unwrap();
        commit_feed(&mut db, &target, &stories, None, None, None).unwrap();
        let hits = list(&db, "all", None, "Find", Some("SPACE"), 0)
            .unwrap()
            .stories;
        assert_eq!(hits.len(), 1);
        let saved = hits[0].id;
        flags(&db, saved, None, Some(true)).unwrap();
        assert_eq!(
            list(&db, "all", Some(id), "", Some("Research"), 0)
                .unwrap()
                .stories
                .len(),
            2
        );
        assert_eq!(
            list(&db, "all", None, "", Some("space"), 0)
                .unwrap()
                .stories
                .len(),
            1
        );
        stories[0].metadata.story_tags = vec!["Earth".into()];
        commit_feed(&mut db, &target, &stories, None, None, None).unwrap();
        assert!(list(&db, "all", None, "", Some("Space"), 0)
            .unwrap()
            .stories
            .is_empty());
        assert_eq!(
            list(&db, "saved", None, "", Some("earth"), 0)
                .unwrap()
                .stories[0]
                .id,
            saved
        );
        assert_eq!(article(&db, saved).unwrap().metadata.story_tags, ["Earth"]);
    }
    #[test]
    fn late_edition_refresh_after_opt_out_preserves_only_saved_stories() {
        let mut db = open(Path::new(":memory:")).unwrap();
        let id = set_frontier(&mut db, true).unwrap();
        let request = target(&db, id).unwrap();
        let story = |key: &str| Story {
            metadata: Default::default(),
            key: key.to_owned(),
            title: key.to_owned(),
            url: None,
            publisher: "Publisher".into(),
            body: "Cached summary".into(),
            published: Some(10),
            kind: "news".into(),
        };
        commit_feed(
            &mut db,
            &request,
            &[story("A"), story("B")],
            Some(10),
            None,
            None,
        )
        .unwrap();
        let saved_id = list(&db, "all", None, "", None, 0).unwrap().stories[0].id;
        flags(&db, saved_id, Some(true), Some(true)).unwrap();
        set_frontier(&mut db, false).unwrap();
        commit_feed(&mut db, &request, &[story("C")], Some(20), None, None).unwrap();
        assert!(list(&db, "all", None, "", None, 0)
            .unwrap()
            .stories
            .is_empty());
        assert_eq!(
            list(&db, "saved", None, "", None, 0).unwrap().stories.len(),
            1
        );
        assert_eq!(article(&db, saved_id).unwrap().body, "Cached summary");
        set_frontier(&mut db, true).unwrap();
        commit_feed(&mut db, &request, &[story("C")], Some(20), None, None).unwrap();
        assert_eq!(library(&db).unwrap().all, 1);
    }
}
