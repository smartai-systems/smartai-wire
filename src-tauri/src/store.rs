use crate::content::{Story, Subscription, FRONTIER};
use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

type DbResult<T> = rusqlite::Result<T>;
pub const PAGE: usize = 60;

pub fn open(path: &Path) -> DbResult<Connection> {
    let db = Connection::open(path)?;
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
    let mut seen = HashSet::new();
    let mut ids = Vec::new();
    let mut new_ids = Vec::new();
    for sub in feeds {
        let inserted = tx.execute(
            "INSERT INTO feed(url,name) VALUES(?1,?2) ON CONFLICT(url,edition) DO NOTHING",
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
        if inserted > 0 {
            new_ids.push(id);
        }
        if seen.insert(id) {
            ids.push(id);
        }
    }
    tx.commit()?;
    Ok(ImportReport {
        added: new_ids.len(),
        existing: ids.len() - new_ids.len(),
        new_ids,
        skipped,
        ids,
    })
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
      FROM feed f ORDER BY name COLLATE NOCASE,id",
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
    "s.id,s.title,s.publisher,s.published,s.first_seen,s.is_read,s.saved,s.kind,f.edition";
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
    offset: usize,
) -> DbResult<Page> {
    let condition = match view {
        "saved" => "s.saved=1",
        "unread" => "f.enabled AND s.in_edition AND s.is_read=0",
        _ => "f.enabled AND s.in_edition",
    };
    let terms: Vec<_> = search
        .split_whitespace()
        .take(16)
        .map(|w| {
            format!(
                "\"{}\"*",
                w.chars().take(100).collect::<String>().replace('"', "\"\"")
            )
        })
        .collect();
    let mut query=format!("SELECT {FIELDS} FROM story s JOIN feed f ON f.id=s.feed WHERE {condition} AND (?1 IS NULL OR s.feed=?1)");
    if !terms.is_empty() {
        query.push_str(" AND s.id IN (SELECT rowid FROM story_search WHERE story_search MATCH ?4)");
    }
    query
        .push_str(" ORDER BY COALESCE(s.published,s.first_seen) DESC,s.id DESC LIMIT ?2 OFFSET ?3");
    let mut stmt = db.prepare(&query)?;
    let mut stories = if terms.is_empty() {
        stmt.query_map(params![feed, PAGE + 1, offset], card)?
            .collect::<DbResult<Vec<_>>>()?
    } else {
        stmt.query_map(params![feed, PAGE + 1, offset, terms.join(" AND ")], card)?
            .collect::<DbResult<Vec<_>>>()?
    };
    let has_more = stories.len() > PAGE;
    stories.truncate(PAGE);
    Ok(Page { stories, has_more })
}

#[derive(Serialize)]
pub struct Article {
    #[serde(flatten)]
    card: Card,
    body: String,
    url: Option<String>,
}
pub fn article(db: &Connection, id: i64) -> DbResult<Article> {
    db.query_row(
        &format!(
            "SELECT {FIELDS},s.body,s.link FROM story s JOIN feed f ON f.id=s.feed WHERE s.id=?"
        ),
        [id],
        |r| {
            Ok(Article {
                card: card(r)?,
                body: r.get(9)?,
                url: r.get(10)?,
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
          published=COALESCE(excluded.published,story.published),in_edition=1")?;
        for s in stories {
            insert.execute(params![
                t.id,
                s.key,
                s.title,
                s.publisher,
                s.url,
                s.body,
                s.kind,
                s.published,
                now
            ])?;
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
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_edition_refresh_after_opt_out_preserves_only_saved_stories() {
        let mut db = open(Path::new(":memory:")).unwrap();
        let id = set_frontier(&mut db, true).unwrap();
        let request = target(&db, id).unwrap();
        let story = |key: &str| Story {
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
        let saved_id = list(&db, "all", None, "", 0).unwrap().stories[0].id;
        flags(&db, saved_id, Some(true), Some(true)).unwrap();
        set_frontier(&mut db, false).unwrap();
        commit_feed(&mut db, &request, &[story("C")], Some(20), None, None).unwrap();
        assert!(list(&db, "all", None, "", 0).unwrap().stories.is_empty());
        assert_eq!(list(&db, "saved", None, "", 0).unwrap().stories.len(), 1);
        assert_eq!(article(&db, saved_id).unwrap().body, "Cached summary");
        set_frontier(&mut db, true).unwrap();
        commit_feed(&mut db, &request, &[story("C")], Some(20), None, None).unwrap();
        assert_eq!(library(&db).unwrap().all, 1);
    }
}
