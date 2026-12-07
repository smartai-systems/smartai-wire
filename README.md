# SmartAI Wire for Windows

SmartAI Wire is a local RSS, RDF and Atom reader for Windows, built with Tauri, React and SQLite. It includes a browsable feed library and an optional edition from SmartAI Systems. After building, open **windows/SmartAI Wire.exe** to start.

## Try the reader

1. Open **Feed library**. Search the 37 topic packs by topic, channel name or address. Expand a channel to preview up to three headlines. **Subscribe** adds one channel and **Subscribe to pack** adds the full topic folder. Existing subscriptions keep their titles, stories and folders. You can also use **Import OPML** to bring subscriptions from another reader.
2. Select a headline to read its cached text. Choose **Save story** to add it to **Saved**. Disconnect and reopen Wire to read, search, or save downloaded stories offline. A publisher that sends only a summary or headline supplies that much for offline use. **Open original** opens its website in your browser.
3. Choose **Add The Frontier** to download the current edition. Refresh to fetch a new edition. Saved summaries survive an edition change or **Sources → Remove edition**.

Use **/** to search the current view, **J** and **K** to move between stories, and **S** to toggle the current story's saved status.

The bundled catalog includes 369 channels. Browsing and subscribing work offline. A preview uses downloaded stories when available and otherwise contacts the publisher. Newly added subscriptions refresh while online. Use **Refresh** after reconnecting and **Sources** to see any publisher errors.

## Data and source

The SQLite library is stored in `%LOCALAPPDATA%\systems.smartai.wire\wire.sqlite3`. It holds subscriptions, folders, cached text, read and saved flags, and a full-text search index. The app opens directly from this library on subsequent launches. To make a library backup, close Wire and copy the library directory.

The [local similarity-search experiment](experiments/similarity.md) uses a separate SQLite vector index for catalog channels, subscribed feeds and downloaded stories.

For a separate test library, launch from PowerShell in this directory.

```powershell
& '.\windows\SmartAI Wire.exe' --library-dir "$env:TEMP\wire-test-library"
```

React and TypeScript implement the interface in `src/`. Tauri commands in `src-tauri/src/main.rs` connect it to the Rust feed parsers in `content.rs` and the SQLite store in `store.rs`. The Frontier adapter reads the public [edition snapshot](https://smartai.systems/frontier-data/snapshot.json).

## Build on Windows

Install Node.js with npm, the Rust MSVC toolchain, Visual Studio C++ Build Tools with a Windows SDK, and WebView2. From this directory, run the following in PowerShell.

```powershell
.\build-windows.ps1
```

The script installs the locked JavaScript dependencies, type-checks the interface, builds the embedded assets, and compiles the release executable into `windows/SmartAI Wire.exe`. Close any running copy before replacing the executable.

To develop interactively after installing the dependencies, use `npm run tauri dev`. To run the Rust regression tests after building the interface, use `cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol`.

The [MIT license](LICENSE) applies to the project's original code. Publishers retain their rights in syndicated content.
