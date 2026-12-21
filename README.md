# SmartAI Wire for Windows

SmartAI Wire is a local RSS, RDF and Atom reader for Windows, built with Tauri, React and SQLite. It includes a browsable feed library, offline reading and search, and an optional edition from SmartAI Systems.

The [reader theme](src/imprint.css) pairs the Aperture masthead with Journal typography. The mark, wordmark and Playfair fonts are bundled in `public/` so they work offline. The [font license](public/playfair-display-OFL.txt) travels with the web assets. When reviewing the interface, check the front page and an open story at the standard 1330-pixel width and the 740-pixel minimum.

| What you want to do | Where to start |
| --- | --- |
| Install Wire and open it from Start | [Install the Windows alpha](#install-the-windows-alpha) |
| Build your own executable and run it directly | [Fork, build and run on Windows](#fork-build-and-run-on-windows) |
| Edit the app with live UI updates | [Development mode](#development-mode) |
| Have a coding assistant walk through a fork | [Copyable AI prompt](#copyable-ai-prompt) |

## Install the Windows alpha

**The public Windows alpha installer is unsigned.** Windows may show an unknown-publisher or SmartScreen warning. Download the x64 `setup.exe` and `SHA256SUMS.txt` from the same [SmartAI Wire GitHub release](https://github.com/smartai-systems/smartai-wire/releases). To check the download, run this from its folder in PowerShell, substituting the exact installer filename. Compare the resulting hash with the line for that filename in the checksum file. A match verifies the downloaded bytes against the release checksum. It does not establish a verified Windows publisher.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath '.\YOUR-DOWNLOADED-setup.exe'
Get-Content .\SHA256SUMS.txt
```

Run the installer under your Windows account, then open **SmartAI Wire** from Start. Setup includes the search model and optional OPML packs. It can download Microsoft’s WebView2 runtime if needed. Check the version and build number in the reader footer.

**Already have a standalone build?** Open its `windows` folder and double-click **SmartAI Wire.exe**. It runs directly on Windows x64 with WebView2 installed. Keep the adjacent `optional-packs` folder for OPML imports. The published alpha.9 download contains the installer and its checksum. To produce the standalone executable yourself, follow the source build below.

## Fork, build and run on Windows

### 1. Prepare a Windows x64 development machine

| Tool | What to install or check |
| --- | --- |
| Git and PowerShell | Install [Git for Windows](https://git-scm.com/downloads/win). Run the commands below in PowerShell on Windows 10 or 11 x64. |
| Node.js and npm | Use a supported [Node.js LTS](https://nodejs.org/en/download) with npm. The public-source build was checked with Node 22 and npm 10. |
| MSVC and Windows SDK | In [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/), select **Desktop development with C++**, including the x64 MSVC tools and a Windows 10 or 11 SDK. |
| Rust and Cargo | Install [Rust via rustup](https://rustup.rs/) and use the stable `x86_64-pc-windows-msvc` toolchain. Check the **host** line in `rustc -vV`. |
| WebView2 | Install the [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/en-us/microsoft-edge/webview2/) if it is missing. The standalone executable and development window use the system runtime. |

Open a fresh PowerShell window after installing tools. These commands should each report a version.

```powershell
git --version
node --version
npm.cmd --version
rustc -vV
cargo --version
```

### 2. Fork and clone

Choose **Fork** on [smartai-systems/smartai-wire](https://github.com/smartai-systems/smartai-wire). From the directory where you keep projects, clone your fork. The example assumes you kept the name `smartai-wire`.

```powershell
$forkOwner = Read-Host 'GitHub username or organization that owns your fork'
git clone "https://github.com/$forkOwner/smartai-wire.git"
Set-Location .\smartai-wire
git remote add upstream https://github.com/smartai-systems/smartai-wire.git
git remote -v
```

`origin` now points to your fork and `upstream` to SmartAI Systems. Run the remaining commands from this repository root.

### 3. Build the standalone executable

```powershell
.\build-windows.ps1 -KeepVersion
```

The first build needs internet access for npm packages, Rust crates and the two pinned model files from Hugging Face. The script verifies the model hashes, installs the locked JavaScript dependencies, type-checks and builds the frontend, then compiles the native release executable with the embedded UI and search model. `-KeepVersion` preserves the version in your checkout. Building and running Wire from public source requires no SmartAI account, API key, signing certificate or cloud database.

### 4. Launch and verify

```powershell
& '.\windows\SmartAI Wire.exe' --library-dir "$env:TEMP\wire-fork-test"
```

This launches the standalone build with a separate test library. To use your regular Wire library, omit `--library-dir`. The `windows\` directory also contains `optional-packs\` and `MODEL-LICENSE.txt`. Keep these beside the executable when copying your build to another x64 Windows machine with WebView2.

In the reader, open **Feed library**, subscribe to one channel while online, and select the info icon beside a headline. Choose **Save story**, close Wire, disconnect, and relaunch with the same command. Open **Saved** and check that the cached story text is still there. Some publishers provide only a summary in their feed.

### Development mode

From a fresh clone, prepare the model and JavaScript tools once. The standalone build already performs this preparation.

```powershell
.\prepare-model.ps1
npm.cmd ci --ignore-scripts --no-audit --no-fund
node .\node_modules\esbuild\install.js
```

Open two PowerShell terminals at the repository root. In the first, start the Vite server on the address configured in `src-tauri/tauri.conf.json`.

```powershell
node .\node_modules\vite\bin\vite.js --host 127.0.0.1 --port 1420 --strictPort
```

In the second, launch the native application. Vite reloads React and CSS edits in the window. Restart the Cargo command after changing Rust code. Close Wire and stop Vite with **Ctrl+C** when finished.

```powershell
cargo run --locked --manifest-path src-tauri/Cargo.toml -- --library-dir "$env:TEMP\wire-fork-dev"
```

### Tests and installer packaging

After the standalone build, run the versioning and native regression tests from the repository root.

```powershell
node --test version.test.mjs
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

To package your own unsigned per-user installer, run this command with the same source version.

```powershell
.\build-windows.ps1 -Installer -KeepVersion
```

The installer is written to `src-tauri\target\release\bundle\nsis\*-setup.exe`, or `release\bundle\nsis\` under `CARGO_TARGET_DIR` if you set it. For a new release version, omit `-KeepVersion`. The script advances the prerelease counter (or the patch for a stable release) and the independent build number. Use `-KeepVersion` when retrying that build.

### Test a published alpha in a clean Windows VM

Copy the full tag from [Releases](https://github.com/smartai-systems/smartai-wire/releases), including any `+build` suffix. Open [Windows alpha installer smoke test](https://github.com/smartai-systems/smartai-wire/actions/workflows/alpha-install-test.yml), choose **Run workflow** on **main**, and enter the tag. The job verifies the release installer against its published SHA-256, tests WebView2 setup, subscribes to a feed, and reopens a saved story through both Saved and semantic search after disconnecting the VM.

### Troubleshooting a first build

| Symptom | What to check |
| --- | --- |
| Cargo reports a missing linker or Windows SDK | Reopen Visual Studio Installer and verify the C++ workload, x64 MSVC tools and SDK. Reopen the terminal and check the Rust host triple. |
| The model download fails or a model file is missing at compile time | Rerun `.\prepare-model.ps1`. If you already have the pinned `model.safetensors` and `tokenizer.json`, run `.\prepare-model.ps1 -SourceDirectory 'C:\path\to\model-files'`. The script checks both hashes. |
| Cargo reports a missing frontend distribution | Build the standalone app first. The production configuration embeds the generated `dist\` directory. |
| The development window cannot reach the UI | Check that the first terminal is serving `http://127.0.0.1:1420` and leave it running. The desktop window connects the UI to the native commands. |
| Windows cannot replace the executable | Close the running copy from `windows\`, then rerun the build with `-KeepVersion`. |

### Copyable AI prompt

Paste this into your coding assistant on the Windows development machine. Replace the fork URL with yours.

```text
Help me build and run SmartAI Wire from my GitHub fork on Windows x64.
My fork is https://github.com/YOUR-ACCOUNT/smartai-wire.git.

Use this fork's README, build-windows.ps1, prepare-model.ps1 and lockfiles.
If the fork is already checked out, use it. Otherwise clone it and show me
the checkout path and Git remotes. Check Git, Node/npm, Rust's MSVC host,
the C++ build tools, Windows SDK and WebView2. Tell me which prerequisite
is missing if you cannot continue.

From the repository root, run .\build-windows.ps1 -KeepVersion. If the build
fails, diagnose the first failing command and retry with the same version.
Run the versioning and Rust tests documented in the README. Launch the
standalone executable with a separate test library. Verify the footer
version, subscribe to a public channel, save a story and reopen its cached
text after restarting with the same library. Report what you verified,
any checks that need my input, and the full path to the runnable executable.
Keep this work local. Leave my normal reader library and Git remotes intact
after setup.
```

## Try the reader

1. Open **Feed library** to browse nine topic packs in Technology, Health and Science. Expand a channel to preview up to three headlines. **Subscribe** adds one channel and **Subscribe to pack** adds the full topic folder. You can also use **Import OPML** to bring subscriptions from another reader.
2. Select a headline to open the original in your browser. Use the info icon to read its cached text. Choose **Save story** to add it to **Saved**. Disconnect and reopen Wire to read, search, or save downloaded stories offline. A publisher that sends only a summary or headline supplies that much for offline use. Choose **Open in browser** above the story text to visit the publisher. The front page also has a launch arrow beside each linked story, and linked headlines in channel previews open in your default browser.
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

Wire treats publisher content as untrusted. See the [desktop security review](SECURITY.md) for the reader’s navigation, network, preview and local-storage boundaries.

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

## License

The [MIT license](LICENSE) applies to the project's original code. Publishers retain their rights in syndicated content.

The desktop encoder uses Minish Lab’s [Potion Base 8M model](https://huggingface.co/minishlab/potion-base-8M) under the [MIT model notice](MODEL-LICENSE.txt).
