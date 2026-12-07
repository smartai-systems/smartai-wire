"""Local SQLite similarity search for SmartAI Wire. See similarity.md for setup."""
import argparse
from collections import Counter
from hashlib import sha256
from itertools import islice
import json
import os
from pathlib import Path
import sqlite3

os.environ["HF_HUB_OFFLINE"] = "1"
import numpy as np
import sqlite_vec
from model2vec import StaticModel

CATALOG = Path(__file__).resolve().parents[1] / "src-tauri" / "catalog.json"
APPLICATION_ID = 0x57495256


def documents(library, max_stories):
    for c in json.loads(CATALOG.read_text(encoding="utf-8"))["channels"]:
        yield "channel", c["url"], c["title"], c["title"] + ". " + ", ".join(c["topics"])
    if library is None:
        return
    db = sqlite3.connect(library.resolve().as_uri() + "?mode=ro", uri=True)
    try:
        for feed_id, name in db.execute("SELECT id,name FROM feed WHERE enabled"):
            labels = [s for (path,) in db.execute("SELECT path FROM folder WHERE feed=?", (feed_id,))
                      for s in json.loads(path)]
            headlines = [title for (title,) in db.execute(
                "SELECT title FROM story WHERE feed=? AND in_edition ORDER BY COALESCE(published,first_seen) DESC,id DESC LIMIT 5",
                (feed_id,))]
            yield "feed", str(feed_id), name, ". ".join([name, *labels, *headlines])
        for sid, title, publisher, body in db.execute(
            """SELECT s.id,s.title,s.publisher,substr(s.body,1,1600) FROM story s JOIN feed f ON s.feed=f.id
               WHERE (f.enabled AND s.in_edition) OR s.saved
               ORDER BY COALESCE(s.published,s.first_seen) DESC,s.id DESC LIMIT ?""", (max_stories,)):
            yield "story", str(sid), title, ". ".join((title, publisher, body))
    finally:
        db.close()


def vectors(model, texts):
    values = np.asarray(model.encode(texts), dtype=np.float32)
    norms = np.linalg.norm(values, axis=1, keepdims=True)
    return values / np.maximum(norms, 1e-12)


def model_identity(folder):
    digest = sha256()
    for name in ("model.safetensors", "config.json", "tokenizer.json", "tokenizer_config.json"):
        path = folder / name
        if path.is_file():
            digest.update(name.encode())
            with path.open("rb") as f:
                for block in iter(lambda: f.read(1024 * 1024), b""):
                    digest.update(block)
    return digest.hexdigest()


def index(db, args, model, identity):
    # All changes, including dimension changes on rebuild, commit together.
    counts = Counter()
    dim = vectors(model, ["news"]).shape[1]
    db.execute("BEGIN IMMEDIATE")
    db.execute(f"PRAGMA application_id={APPLICATION_ID}")
    db.execute("CREATE TABLE IF NOT EXISTS model_info(identity TEXT NOT NULL)")
    db.execute("DELETE FROM model_info")
    db.execute("INSERT INTO model_info VALUES(?)", (identity,))
    db.execute("DROP TABLE IF EXISTS embeddings")
    db.execute("DROP TABLE IF EXISTS records")
    db.execute("CREATE TABLE records(id INTEGER PRIMARY KEY, kind TEXT, source_key TEXT, title TEXT)")
    db.execute(f"CREATE VIRTUAL TABLE embeddings USING vec0(embedding float[{dim}] distance_metric=cosine, kind text)")
    records = documents(args.library, args.max_stories)
    while batch := list(islice(records, 128)):
        encoded = vectors(model, [r[3] for r in batch])
        for (kind, key, title, _), embedding in zip(batch, encoded, strict=True):
            rid = db.execute("INSERT INTO records(kind,source_key,title) VALUES(?,?,?)", (kind,key,title)).lastrowid
            db.execute("INSERT INTO embeddings(rowid,embedding,kind) VALUES(?,?,?)",
                       (rid, embedding.tobytes(), kind))
            counts[kind] += 1
    db.commit()
    print(json.dumps({"indexed": counts, "dimensions": int(dim)}))


def search(db, args, model, identity):
    if db.execute("SELECT identity FROM model_info").fetchone() != (identity,):
        raise ValueError("Rebuild this index with the selected model before searching.")
    params = [vectors(model, [args.query])[0].tobytes(), args.limit]
    condition = ""
    if args.kind:
        condition = " AND kind=?"
        params.append(args.kind)
    for rid, distance in db.execute(
        "SELECT rowid,distance FROM embeddings WHERE embedding MATCH ? AND k=?" + condition + " ORDER BY distance", params):
        kind, key, title = db.execute("SELECT kind,source_key,title FROM records WHERE id=?", (rid,)).fetchone()
        print(json.dumps({"kind":kind,"id":key,"title":title,"cosineSimilarity":round(1-distance,4)}, ensure_ascii=True))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--model", type=Path, required=True, help="Local Model2Vec model directory")
    p.add_argument("--index", type=Path, required=True, help="Dedicated SQLite similarity index")
    commands = p.add_subparsers(dest="command", required=True)
    build = commands.add_parser("index")
    build.add_argument("--library", type=Path, help="Optional Wire library, opened read-only")
    build.add_argument("--max-stories", type=int, default=2000)
    query = commands.add_parser("search")
    query.add_argument("query")
    query.add_argument("--kind", choices=["channel","feed","story"])
    query.add_argument("--limit", type=int, choices=range(1,101), default=5, metavar="1..100")
    args = p.parse_args()
    if not (args.model / "model.safetensors").is_file():
        p.error("Supply a downloaded model directory containing model.safetensors.")
    if args.command == "index" and (args.max_stories < 0 or (args.library and args.library.resolve()==args.index.resolve())):
        p.error("Choose a separate index file and a nonnegative story limit.")
    exists = args.index.exists()
    if not exists and args.command == "search":
        p.error("Create the index first.")
    mode = "ro" if args.command == "search" else "rwc"
    db = sqlite3.connect(args.index.resolve().as_uri()+"?mode="+mode, uri=True)
    try:
        if exists and db.execute("PRAGMA application_id").fetchone()[0] != APPLICATION_ID:
            p.error("This file is not a SmartAI Wire similarity index.")
        db.enable_load_extension(True)
        try:
            sqlite_vec.load(db)
        finally:
            db.enable_load_extension(False)
        model = StaticModel.from_pretrained(str(args.model.resolve()))
        identity = model_identity(args.model)
        if args.command == "index":
            index(db,args,model,identity)
        else:
            search(db,args,model,identity)
    finally:
        db.close()

if __name__ == "__main__":
    main()
