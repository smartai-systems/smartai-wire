# Local similarity search

Wire's optional command-line experiment embeds text on the CPU and searches a separate SQLite file by cosine distance. It can answer “which channels cover planetary exploration?” and “which downloaded stories cover this subject?” All text and queries stay on the device. Wire's desktop search box uses SQLite full-text search.

| Search scope | Input text |
| --- | --- |
| `channel` | Bundled channel title and topic memberships |
| `feed` | Subscribed feed name, folders and its five newest cached headlines |
| `story` | Headline, publisher and the first 1,600 characters of cached text |

## Try it on Windows

Use a separate Python environment. The model download is a one-time step. These commands run from the repository root and store the model and index in the current user's local application data.

```powershell
python -m venv .venv
$python = '.\.venv\Scripts\python.exe'
& $python -m pip install model2vec==0.12.1 sqlite-vec==0.1.9
$folder = Join-Path $env:LOCALAPPDATA 'SmartAI-Wire-Similarity'
$model = Join-Path $folder 'potion-base-8M'
$index = Join-Path $folder 'discovery.sqlite3'
& '.\.venv\Scripts\hf.exe' download minishlab/potion-base-8M --revision bf8b056651a2c21b8d2565580b8569da283cab23 --local-dir $model --include 'config.json' 'model.safetensors' 'special_tokens_map.json' 'tokenizer.json' 'tokenizer_config.json' 'modules.json'
& $python experiments/similarity.py --model $model --index $index index
& $python experiments/similarity.py --model $model --index $index search 'rockets and planetary exploration' --kind channel
```

Include your subscriptions and up to 2,000 recent stories by rebuilding with an explicit library path. The command opens that library read-only. The sidecar contains local titles and embeddings and should be treated as personal reading data.

```powershell
$library = Join-Path $env:LOCALAPPDATA 'systems.smartai.wire\wire.sqlite3'
& $python experiments/similarity.py --model $model --index $index index --library $library --max-stories 2000
& $python experiments/similarity.py --model $model --index $index search 'evidence of water on other planets' --kind story
```

The index rebuilds in one transaction. It stores the model fingerprint and checks it at query time. Rebuild after refreshing the library to include new or edited stories and remove deleted ones. For this pilot the 256-dimensional float vectors require 1,024 bytes per indexed record, plus SQLite metadata and titles. Topic labels supply most of the signal for channels with short or ambiguous names. Ranking can be weaker for names, acronyms, non-English material and stories whose feeds provide only a headline.

## Desktop integration

For a desktop version, keep exact publisher names and keyword matches available through FTS5. Add an optional related-results view that combines FTS5 and vector rankings. Index changed items in small background batches keyed by source ID, content hash and model version. Remove vector rows when stories leave the library, and preserve saved stories. Before shipping, measure precision on representative queries, refresh and delete consistency, index size and response time on a typical Windows laptop. The pilot demonstrates feasibility. Search quality and latency at larger library sizes still need measurement.

The experiment uses the public Potion model and sqlite-vec. The model and its weights are distributed separately. [Model card](https://huggingface.co/minishlab/potion-base-8M) · [sqlite-vec documentation](https://alexgarcia.xyz/sqlite-vec/) · [SQLite FTS5](https://www.sqlite.org/fts5.html)
