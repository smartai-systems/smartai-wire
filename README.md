# SmartAI Wire for Windows

SmartAI Wire is a local RSS, RDF and Atom reader for Windows, built with Tauri, React and SQLite. It includes a browsable feed library and an optional edition from SmartAI Systems. After building, open **windows/SmartAI Wire.exe** to start.

## Try the reader

On a Windows 10 or 11 x64 test machine, download the **setup.exe** asset from the [alpha releases](https://github.com/smartai-systems/smartai-wire/releases). Run it under your Windows account, then open **SmartAI Wire** from Start. Setup includes the local search model and optional OPML packs. It can download Microsoft's WebView2 runtime if the computer needs it. The alpha installers are unsigned. The mint W identifies Wire in Start, on the taskbar and in Windows Setup. Check the version and build number in the reader footer.

1. Open **Feed library** to browse nine topic packs in Technology, Health and Science. Expand a channel to preview up to three headlines. **Subscribe** adds one channel and **Subscribe to pack** adds the full topic folder. You can also use **Import OPML** to bring subscriptions from another reader.
2. Select a headline to read its cached text. Choose **Save story** to add it to **Saved**. Disconnect and reopen Wire to read, search, or save downloaded stories offline. A publisher that sends only a summary or headline supplies that much for offline use. Choose **Open in browser** above the story text to visit the publisher. The front page also has a launch arrow beside each linked story, and linked headlines in channel previews open in your default browser.
3. Choose **Add The Frontier** to download the current edition. Refresh to fetch a new edition. Saved summaries survive an edition change or **Sources → Remove edition**.
4. Open **Semantic search**, enter a phrase such as “how the brain forms memories” and press Enter. Choose **Everything**, **Catalog channels**, **My feeds** or **Downloaded stories**. A channel result opens its catalog entry. A feed or story result opens the reader.

Use **/** to search the current view, **J** and **K** to move between stories, and **S** to toggle the current story's saved status.

The built-in catalog includes 241 distinct channels. Another 231 channels from the original catalog are available in 32 [optional OPML files](optional-packs/). Choose **Import OPML** and select a file from the `optional-packs` folder beside the Windows executable. Your existing subscriptions, including feeds outside the built-in topics, stay in your library and remain searchable.

| Technology | Health | Science |
| --- | --- | --- |
| Technology · 31 | Health · 31 | General science · 25 |
| AI and technology · 25 | Mind and brain · 24 | Biotechnology · 25 |
| Engineering blogs · 28 | | Space · 29 |
| Emerging technology · 25 | | |

The December 7, 2026 catalog review checked RSS, Atom and RDF responses for dated entries within the past year. Engineering teams and independent science newsrooms complement journal feeds and preprint servers. Robotics and engineering channels can belong to multiple packs. Research sources include the [eLife subject directory](https://elifesciences.org/alerts), [PLOS journal feeds](https://journals.plos.org/plosbiology/s/find-and-read-articles), and [ScienceDaily topic directory](https://www.sciencedaily.com/newsfeeds.htm).

**Front page** opens a local seven-day briefing. Expand a subject or place to read matching headlines. Counts are feed entries, so syndicated stories can appear more than once. Wire uses publication time when available and receipt time otherwise. Subject changes compare against the preceding seven days of your downloaded library. Place counts use a small English-language dictionary of country, region and city names in headlines.

To keep a subscription one click away, open it and choose **Pin feed**. It appears in **Pinned feeds** in the sidebar. **Unpin feed** removes the shortcut.

Browsing and subscribing work offline. A preview uses downloaded stories when available and otherwise contacts the publisher. Newly added subscriptions refresh while online. Use **Refresh** after reconnecting and **Sources** to see any publisher errors.

Choose **Import OPML** to review a file before subscribing. Drop a file or choose it from disk. Wire shows parse errors, duplicate and invalid entries, existing subscriptions, and folder memberships. All usable channels start checked. Filter by name, publisher host, or folder, adjust the selection, and choose **Import selected** to apply it.

Right-click a sidebar channel (or use Shift+F10) to refresh, pin, export, or unsubscribe. Unsubscribing asks for confirmation and preserves saved stories. Opening a subscription displays its first available story and marks it read.

## Add, manage and export feeds

Choose **Preview a channel with media** on the front page to open the BBC Technology channel. The expanded channel shows the latest publisher media before you subscribe. Image, audio, video and attachment labels also appear beside downloaded headlines when available.

Choose **Add feed** beside **Import OPML** in the top bar, or **Add feed by URL** on the front page or in **Sources**. Paste a website or feed address, choose **Find feeds**, then subscribe to the edition you want. Wire validates the feed and downloads its available stories. **Sources → Unsubscribe** keeps saved stories and removes other cached stories from that feed. You can subscribe again later. At startup, on reconnect, and every 15 minutes while open, Wire checks for sources due for a refresh (30 minutes since their last successful check).

Choose **Sources → Export feeds** for subscriptions, or **Feed library → Export feeds** for catalog channels. The active topic pack starts selected in the catalog. Choose whole packs, folders or individual channels, then use **Save OPML** to choose a Windows file. Folder memberships travel with the feeds. The file contains full subscription URLs. Review potentially private addresses before sharing. Import the file in Wire or another OPML reader to use the list.

## Data and source

In the current source build, choose **Refresh** to collect publisher media and topics for existing subscriptions. The **Auto-load media** switch in the top bar starts on. Publisher images load at their natural size and shrink to fit narrower panes. Audio and video players load metadata and wait for you to press play. Turn the switch off to load individual media manually. The caption shows available credits, rights notices, and license links. Story text, topic labels, and attribution stay in the local library for offline reading. Media playback requires access to the media host.

Click a story or channel topic to filter downloaded stories. You can also enter an exact topic such as `#Space science` in **Search stories** and press Enter. Enter ordinary search terms with the chip active to narrow the results further. Click the × on the chip to clear it.

The SQLite library is stored in `%LOCALAPPDATA%\systems.smartai.wire\wire.sqlite3`. It holds subscriptions, folders, cached text, read and saved flags, and a full-text search index. The app opens directly from this library on subsequent launches. To make a library backup, close Wire and copy the library directory.

**Semantic search** runs on your CPU using an English-language embedding model built into the executable. The first search indexes the catalog and your library on a background thread. Later searches reuse the vectors and reconcile library changes. Queries stay in memory. The local `wire-semantic.sqlite3` file holds 256-dimensional vectors, source keys and content fingerprints. You can close Wire and delete that file to rebuild it on the next search.

Channel embeddings use the title and topic labels. Subscriptions use the name, folders, known catalog topics and up to five recent headlines. Stories use the title, publisher and downloaded text, including saved summaries from older Frontier editions. SQLite ranks each selected scope by cosine similarity and returns up to 40 matches. Use the story list’s keyword search for exact names or phrases.

For a separate test library, launch from PowerShell in this directory.

```powershell
& '.\windows\SmartAI Wire.exe' --library-dir "$env:TEMP\wire-test-library"
```

React and TypeScript implement the interface in `src/`. Tauri commands in `src-tauri/src/main.rs` connect it to the Rust feed parsers in `content.rs` and the SQLite store in `store.rs`. The Frontier adapter reads the public [edition snapshot](https://smartai.systems/frontier-data/snapshot.json).

## Build on Windows

The footer shows the release version and build number. Each packaged build through `build-windows.ps1` increments the prerelease counter (or the patch for a stable release) and the independent numeric build metadata. For example, `0.1.0-alpha.6+1` appears as **v0.1.0-alpha.6 · Build 1**. Use `-KeepVersion` to retry the same build or package its installer without allocating another number. Development launches keep the current version. Run `node --test version.test.mjs` to check the numbering rules and manifest synchronization.

Install Node.js with npm, the Rust MSVC toolchain, Visual Studio C++ Build Tools with a Windows SDK, and WebView2. From this directory, run the following in PowerShell.

```powershell
.\build-windows.ps1
```

The script downloads the pinned Potion model and tokenizer at build time, verifies their SHA-256 digests, installs the locked JavaScript dependencies, type-checks the interface, and compiles the release executable into `windows/SmartAI Wire.exe`. It places the optional OPML files and model notice beside the executable. Close any running copy before replacing the executable.

Use `.\build-windows.ps1 -Installer` to build the current-user NSIS installer. The setup executable is written to `src-tauri/target/release/bundle/nsis/` (or the corresponding folder under `CARGO_TARGET_DIR`).

To develop interactively, run `.\prepare-model.ps1` once, install the JavaScript dependencies, then use `npm run tauri dev`. To provision the model from a local copy, use `.\prepare-model.ps1 -SourceDirectory <folder>`. To run the Rust regression tests after building the interface, use `cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol`.

The [MIT license](LICENSE) applies to the project's original code. Publishers retain their rights in syndicated content.

The desktop encoder uses Minish Lab’s [Potion Base 8M model](https://huggingface.co/minishlab/potion-base-8M) under the [MIT model notice](MODEL-LICENSE.txt).
