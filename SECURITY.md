# SmartAI Wire desktop security

This first-pass review covers the Windows reader built from this source, including existing cached stories. Previously published installers have the behavior of their tagged source.

| Surface | What Wire enforces |
| --- | --- |
| Articles, channel names and tags | React inserts publisher strings as text. Rust extracts readable text from HTML and omits script, style and embedded-document content. Wire does not execute publisher scripts to produce a preview. |
| Windows WebView and native commands | The main window restricts navigation to Wire's application origin, denies new windows and in-WebView downloads, and grants only the named reader commands to the local main window. The production content policy disables frames, objects, workers, form submissions and inline scripts. The Vite origin is allowed in development builds. |
| Opening a story | User-initiated publisher links go to the system browser through an HTTP(S)-only native command. Credentials in a URL and control characters are rejected. Feedback opens a fixed email address. Opening the original page hands control to the user's browser and its security settings. |
| Publisher media | The WebView requests a Wire preview. Rust fetches public media without browser cookies or a referrer and returns an allowed raster, audio or video MIME type on a separate origin. Responses disable content sniffing. Four simultaneous transfers are allowed, with a 16 MiB whole-object limit and a 2 MiB limit on partial responses. SVG, HTML, private-network media and unsupported attachments can be opened deliberately using **Original media** when they have a valid web address. |
| Feed URLs and redirects | For public fetches, DNS results are filtered at connection time and redirects must also use public HTTP(S) destinations. HTTPS-to-HTTP redirects are rejected. A user can subscribe to a local feed using a loopback or private IP, a single-label hostname, or a local hostname. Those requests allow only same-origin redirects. Website discovery omits advertised private addresses on other origins. |
| XML, OPML and availability | Feed responses are bounded to 12 MB after decompression. XML processing limits nesting, attributes and event count before feed parsing. Custom DTD subsets are rejected. Historical RSS 0.91 external DTD references are accepted without fetching the DTD. OPML import limits both file size and expanded folder data to 8 MB and accepts up to 10,000 subscriptions. |
| SQLite and exports | Queries bind user values. Keyword search quotes and limits individual full-text terms. SQLite uses defensive mode and disables trusted schema. OPML export constructs XML with DOM APIs and writes through a user-selected native save dialog. |

## What to account for when testing or deploying

- **Network access.** The native fetcher connects directly so it controls destination resolution. Networks that require an HTTP proxy need separate support. Publishers can still see the reader's IP address when it fetches a feed or media. Turn off **Auto-load media** to load publisher media individually.
- **Private subscriptions.** Importing an OPML selection authorizes Wire to fetch those addresses, including local feeds. Review unfamiliar addresses before import. Subscription URLs can contain private tokens in their query or path. An OPML export includes those URLs.
- **Local storage and distribution.** The SQLite library and exports are readable by processes with access to the user's files. Use OS account and disk protection for sensitive subscriptions. The Windows alphas are unsigned. Release checksums support download integrity checks.
- **Navigation and privacy.** A cancelled WebView navigation can still contact its destination before cancellation. The navigation guard prevents the foreign document from replacing the reader. The public-address media fetcher separately enforces the destination policy before connecting.
- **Dependency review.** The first pass upgraded the bundled SQLite binding to `libsqlite3-sys 0.39.1` to address [RUSTSEC-2026-0459](https://rustsec.org/advisories/RUSTSEC-2026-0459). Recheck both lockfiles before each release. Keep the system WebView2 runtime updated.

The December 9, 2026 lockfile check returned zero npm advisories. OSV reported six maintenance notices across the full Cargo lockfile for `chrono`, `fxhash`, `paste`, `zbus_names`, `zvariant` and `zvariant_derive`. Track replacement or upstream support as these dependencies evolve. Advisory checks cover known reports at the time of the scan.

## Verification

From a prepared checkout with the frontend built, run the native and versioning suites.

```powershell
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
node --test version.test.mjs
```

The native tests cover URL and XML policy, preview types and byte ranges, public-address classification, literal search terms, feed parsing, and library upgrades. In the packaged app, also check that a public raster image renders, private-network media stays unavailable, publisher navigation cannot replace the reader, and saved stories reopen offline. Production and development WebView policies differ, so test the packaged artifact intended for distribution.
