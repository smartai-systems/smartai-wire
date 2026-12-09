use crate::catalog::Catalog;
use rusqlite::{functions::FunctionFlags, params, Connection, OptionalExtension};
use safetensors::{Dtype, SafeTensors};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::OnceLock;
use tokenizers::Tokenizer;

const DIM: usize = 256;
// Change this whenever model weights, tokenization or pooling changes.
const MODEL: &str = "potion-base-8M/bf8b0566/title-context-v1";
const _: &str = include_str!("../../MODEL-LICENSE.txt");

struct Encoder {
    tokenizer: Tokenizer,
    weights: &'static [u8],
    unknown: Option<u32>,
}

impl Encoder {
    fn embedded() -> Result<&'static Self, String> {
        static ENCODER: OnceLock<Result<Encoder, String>> = OnceLock::new();
        ENCODER
            .get_or_init(|| {
                let tokenizer = Tokenizer::from_bytes(include_bytes!("../model/tokenizer.json"))
                    .map_err(|e| e.to_string())?;
                let unknown = tokenizer.token_to_id("[UNK]");
                let tensors =
                    SafeTensors::deserialize(include_bytes!("../model/model.safetensors"))
                        .map_err(|e| e.to_string())?;
                let matrix = tensors.tensor("embeddings").map_err(|e| e.to_string())?;
                if matrix.dtype() != Dtype::F32
                    || matrix.shape() != [tokenizer.get_vocab_size(true), DIM]
                {
                    return Err("The bundled search model has unexpected dimensions.".into());
                }
                Ok(Self {
                    tokenizer,
                    weights: matrix.data(),
                    unknown,
                })
            })
            .as_ref()
            .map_err(Clone::clone)
    }

    fn encode(&self, text: &str) -> Result<[f32; DIM], String> {
        let tokens = self
            .tokenizer
            .encode_fast(text, false)
            .map_err(|e| e.to_string())?;
        let mut vector = [0.; DIM];
        for &id in tokens.get_ids() {
            if Some(id) == self.unknown {
                continue;
            }
            let start = id as usize * DIM * 4;
            for (v, bytes) in vector
                .iter_mut()
                .zip(self.weights[start..start + DIM * 4].chunks_exact(4))
            {
                *v += f32::from_le_bytes(bytes.try_into().unwrap());
            }
        }
        normalize(&mut vector);
        Ok(vector)
    }

    fn document(&self, title: &str, context: &str) -> Result<Vec<u8>, String> {
        let mut vector = self.encode(title)?;
        let body = self.encode(context)?;
        for (v, c) in vector.iter_mut().zip(body) {
            *v = *v * 0.45 + c * 0.55;
        }
        normalize(&mut vector);
        Ok(bytes(&vector))
    }
}

fn normalize(v: &mut [f32; DIM]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0. {
        for x in v {
            *x /= norm;
        }
    }
}
fn bytes(v: &[f32; DIM]) -> Vec<u8> {
    v.iter().flat_map(|x| x.to_le_bytes()).collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    kind: String,
    key: String,
    title: String,
    detail: String,
    feed_id: Option<i64>,
    saved_only: bool,
    topic: Option<String>,
}

pub struct Index {
    db: Connection,
    library_version: Option<i64>,
}

impl Index {
    pub fn open(dir: &Path) -> Result<Self, String> {
        let db = Connection::open(dir.join("wire-semantic.sqlite3")).map_err(crate::explain)?;
        crate::store::protect_connection(&db).map_err(crate::explain)?;
        db.busy_timeout(std::time::Duration::from_secs(10))
            .map_err(crate::explain)?;
        db.execute(
            "ATTACH DATABASE ? AS library",
            [dir.join("wire.sqlite3").to_string_lossy()],
        )
        .map_err(crate::explain)?;
        db.execute_batch("PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS embedding(kind TEXT, key TEXT, digest BLOB NOT NULL, vector BLOB NOT NULL,
                PRIMARY KEY(kind,key)) WITHOUT ROWID;
            CREATE TEMP TABLE item(kind TEXT, key TEXT, title TEXT, detail TEXT, feed_id INTEGER, saved_only INTEGER,
                topic TEXT, PRIMARY KEY(kind,key)) WITHOUT ROWID;").map_err(crate::explain)?;
        db.create_scalar_function(
            "wire_similarity",
            2,
            FunctionFlags::SQLITE_DETERMINISTIC
                | FunctionFlags::SQLITE_UTF8
                | FunctionFlags::SQLITE_DIRECTONLY,
            |ctx| {
                let a = ctx.get_raw(0).as_blob()?;
                let b = ctx.get_raw(1).as_blob()?;
                if a.len() != DIM * 4 || b.len() != DIM * 4 {
                    return Ok(0.0f32);
                }
                Ok(a.chunks_exact(4)
                    .zip(b.chunks_exact(4))
                    .map(|(x, y)| {
                        f32::from_le_bytes(x.try_into().unwrap())
                            * f32::from_le_bytes(y.try_into().unwrap())
                    })
                    .sum::<f32>())
            },
        )
        .map_err(crate::explain)?;
        Ok(Self {
            db,
            library_version: None,
        })
    }

    fn sync(&mut self, catalog: &Catalog, model: &Encoder) -> Result<(), String> {
        // Read data_version before the snapshot. A concurrent commit may cause one extra
        // reconciliation, but cannot cause us to miss an update.
        let version: i64 = self
            .db
            .query_row("PRAGMA library.data_version", [], |r| r.get(0))
            .map_err(crate::explain)?;
        if self.library_version == Some(version) {
            return Ok(());
        }
        let tx = self.db.transaction().map_err(crate::explain)?;
        tx.execute("DELETE FROM temp.item", [])
            .map_err(crate::explain)?;
        {
            let mut insert = tx
                .prepare("INSERT INTO temp.item VALUES (?,?,?,?,?,?,?)")
                .map_err(crate::explain)?;
            let mut cached = tx
                .prepare("SELECT digest FROM embedding WHERE kind=? AND key=?")
                .map_err(crate::explain)?;
            let mut save = tx
                .prepare("INSERT OR REPLACE INTO embedding VALUES (?,?,?,?)")
                .map_err(crate::explain)?;
            let mut add = |h: Hit, context: &str| -> Result<(), String> {
                let mut hash = Sha256::new();
                for field in [MODEL, &h.title, context] {
                    hash.update((field.len() as u64).to_le_bytes());
                    hash.update(field.as_bytes());
                }
                let digest = hash.finalize();
                let stored: Option<Vec<u8>> = cached
                    .query_row(params![h.kind, h.key], |r| r.get(0))
                    .optional()
                    .map_err(crate::explain)?;
                if stored.as_deref() != Some(&digest[..]) {
                    save.execute(params![
                        h.kind,
                        h.key,
                        &digest[..],
                        model.document(&h.title, context)?
                    ])
                    .map_err(crate::explain)?;
                }
                insert
                    .execute(params![
                        h.kind,
                        h.key,
                        h.title,
                        h.detail,
                        h.feed_id,
                        h.saved_only,
                        h.topic
                    ])
                    .map_err(crate::explain)?;
                Ok(())
            };
            for c in &catalog.channels {
                let topics = c.topics.join(" · ");
                add(
                    Hit {
                        kind: "channel".into(),
                        key: c.url.clone(),
                        title: c.title.clone(),
                        detail: topics.clone(),
                        topic: c.topics.first().cloned(),
                        feed_id: None,
                        saved_only: false,
                    },
                    &topics,
                )?;
            }
            // Recent headlines give a subscription with a personal name useful subject matter.
            let mut feeds = tx.prepare("SELECT f.id,f.name,
                COALESCE((SELECT group_concat(j.value, ' · ') FROM library.folder p,json_each(p.path) j WHERE p.feed=f.id),''),
                COALESCE((SELECT group_concat(title,'. ') FROM (SELECT title FROM library.story WHERE feed=f.id
                    AND in_edition ORDER BY COALESCE(published,first_seen) DESC,id DESC LIMIT 5)),''),
                f.url FROM library.feed f WHERE f.enabled").map_err(crate::explain)?;
            let mut rows = feeds.query([]).map_err(crate::explain)?;
            while let Some(r) = rows.next().map_err(crate::explain)? {
                let id: i64 = r.get(0).map_err(crate::explain)?;
                let folder: String = r.get(2).map_err(crate::explain)?;
                let titles: String = r.get(3).map_err(crate::explain)?;
                let url: String = r.get(4).map_err(crate::explain)?;
                let pack = catalog
                    .channel(&url)
                    .map(|c| c.topics.join(", "))
                    .unwrap_or_default();
                let context = format!("{folder} {pack} {titles}");
                add(
                    Hit {
                        kind: "feed".into(),
                        key: id.to_string(),
                        title: r.get(1).map_err(crate::explain)?,
                        detail: if folder.is_empty() {
                            "My feeds".into()
                        } else {
                            folder
                        },
                        feed_id: Some(id),
                        topic: None,
                        saved_only: false,
                    },
                    &context,
                )?;
            }
            let mut stories = tx.prepare("SELECT s.id,s.title,s.publisher,s.body,s.feed,NOT(f.enabled AND s.in_edition)
                FROM library.story s JOIN library.feed f ON f.id=s.feed WHERE s.saved OR (f.enabled AND s.in_edition)").map_err(crate::explain)?;
            let mut rows = stories.query([]).map_err(crate::explain)?;
            while let Some(r) = rows.next().map_err(crate::explain)? {
                let id: i64 = r.get(0).map_err(crate::explain)?;
                let publisher: String = r.get(2).map_err(crate::explain)?;
                let body: &str = r
                    .get_ref(3)
                    .map_err(crate::explain)?
                    .as_str()
                    .map_err(|e| e.to_string())?;
                add(
                    Hit {
                        kind: "story".into(),
                        key: id.to_string(),
                        title: r.get(1).map_err(crate::explain)?,
                        detail: publisher.clone(),
                        feed_id: Some(r.get(4).map_err(crate::explain)?),
                        topic: None,
                        saved_only: r.get(5).map_err(crate::explain)?,
                    },
                    &format!("{publisher}. {body}"),
                )?;
            }
        }
        tx.execute(
            "DELETE FROM embedding WHERE (kind,key) NOT IN (SELECT kind,key FROM temp.item)",
            [],
        )
        .map_err(crate::explain)?;
        tx.commit().map_err(crate::explain)?;
        self.library_version = Some(version);
        Ok(())
    }

    pub fn search(
        &mut self,
        catalog: &Catalog,
        query: &str,
        kind: &str,
    ) -> Result<Vec<Hit>, String> {
        if !["all", "channel", "feed", "story"].contains(&kind) {
            return Err("Unknown search scope.".into());
        }
        let query = query.trim();
        if query.is_empty() {
            return Ok(Vec::new());
        }
        if query.chars().count() > 512 {
            return Err("Use up to 512 characters for a search.".into());
        }
        let model = Encoder::embedded()?;
        self.sync(catalog, model)?;
        let vector = model.encode(query)?;
        let mut stmt = self.db.prepare("SELECT i.kind,i.key,i.title,i.detail,i.feed_id,i.saved_only,i.topic,
            wire_similarity(e.vector,?1) AS score FROM temp.item i JOIN embedding e USING(kind,key)
            WHERE (?2='all' OR i.kind=?2) AND score>0 ORDER BY score DESC,i.title,i.kind,i.key LIMIT 40").map_err(crate::explain)?;
        let rows = stmt
            .query_map(params![bytes(&vector), kind], |r| {
                Ok(Hit {
                    kind: r.get(0)?,
                    key: r.get(1)?,
                    title: r.get(2)?,
                    detail: r.get(3)?,
                    feed_id: r.get(4)?,
                    saved_only: r.get(5)?,
                    topic: r.get(6)?,
                })
            })
            .map_err(crate::explain)?;
        rows.collect::<rusqlite::Result<_>>()
            .map_err(crate::explain)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store;

    #[test]
    fn embedded_encoder_matches_model2vec_reference() {
        // First six components from StaticModel.encode with the pinned upstream model.
        let v = Encoder::embedded()
            .unwrap()
            .encode("planetary geology")
            .unwrap();
        for (actual, expected) in v.iter().zip([
            0.12680489,
            0.04040499,
            -0.07107781,
            -0.08788046,
            -0.09546646,
            -0.09050058,
        ]) {
            assert!((actual - expected).abs() < 1e-5);
        }
    }

    #[test]
    fn reconciles_personal_feeds_edited_stories_and_saved_editions() {
        let dir = std::env::temp_dir().join(format!(
            "wire-search-test-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        std::fs::create_dir(&dir).unwrap();
        let catalog = Catalog::bundled().unwrap();
        {
            let mut library = store::open(&dir.join("wire.sqlite3")).unwrap();
            library.execute_batch("INSERT INTO feed(id,url,name) VALUES(1,'https://example.org/private','Museum bulletin');
                INSERT INTO folder VALUES(1,'[\"Astronomy\"]');
                INSERT INTO story(feed,external_id,title,publisher,body,kind,first_seen) VALUES
                (1,'a','Red planet field notes','Museum','A rover sampled Martian soil and orbital spacecraft measured the atmosphere.','rss',1),
                (1,'b','An evening at the opera','Museum','Singers rehearsed an aria for an orchestral performance.','rss',2);").unwrap();
            let edition = store::set_frontier(&mut library, true).unwrap();
            library
                .execute(
                    "INSERT INTO story(feed,external_id,title,publisher,body,kind,first_seen,saved)
                VALUES(?,'saved','Stargazing','Edition','Looking at stars','brief',3,1)",
                    [edition],
                )
                .unwrap();
            let mut index = Index::open(&dir).unwrap();
            assert_eq!(
                index
                    .search(&catalog, "exploring distant planets", "story")
                    .unwrap()[0]
                    .title,
                "Red planet field notes"
            );
            assert_eq!(
                index
                    .search(&catalog, "observational astronomy", "feed")
                    .unwrap()[0]
                    .title,
                "Museum bulletin"
            );
            assert!(!index
                .search(&catalog, "brain science", "channel")
                .unwrap()
                .is_empty());
            let writes = index.db.total_changes();
            index.search(&catalog, "medical advances", "all").unwrap();
            assert_eq!(writes, index.db.total_changes());
            let before: Vec<u8> = index
                .db
                .query_row(
                    "SELECT vector FROM embedding WHERE kind='story' AND key='1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            library.execute("UPDATE story SET title='Cardiac surgery',body='A hospital cardiac surgeon treats coronary artery disease' WHERE id=1",[]).unwrap();
            store::set_frontier(&mut library, false).unwrap();
            let hits = index.search(&catalog, "heart treatment", "story").unwrap();
            assert_eq!(hits[0].title, "Cardiac surgery");
            let stars = index
                .search(&catalog, "night sky astronomy", "story")
                .unwrap();
            assert!(stars
                .iter()
                .any(|h| h.title == "Stargazing" && h.saved_only));
            let after: Vec<u8> = index
                .db
                .query_row(
                    "SELECT vector FROM embedding WHERE kind='story' AND key='1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_ne!(before, after);
            library.execute("DELETE FROM story WHERE id=1", []).unwrap();
            drop(index);
            let mut reopened = Index::open(&dir).unwrap();
            let hits = reopened
                .search(&catalog, "cardiac surgery", "story")
                .unwrap();
            assert!(hits.iter().all(|h| h.key != "1"));
            let cached: i64 = reopened
                .db
                .query_row(
                    "SELECT count(*) FROM embedding WHERE kind='story'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(cached, 2);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
