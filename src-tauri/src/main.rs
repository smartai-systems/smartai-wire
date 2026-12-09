#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod briefing;
mod catalog;
mod content;
mod export;
mod media;
mod metadata;
mod network;
mod rdf;
mod security;
mod semantic;
mod sources;
mod store;

use reqwest::{header, StatusCode};
use rusqlite::{params, Connection};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};
use tauri::{Manager, State};
use tauri_plugin_opener::OpenerExt;

type Reply<T> = Result<T, String>;
struct Wire {
    db: Mutex<Connection>,
    directory: PathBuf,
    search_index: Mutex<Option<semantic::Index>>,
    catalog: catalog::Catalog,
    http: network::FeedHttp,
    active: Mutex<HashSet<i64>>,
}
impl Wire {
    fn db(&self) -> Reply<MutexGuard<'_, Connection>> {
        self.db
            .lock()
            .map_err(|_| "The local library is unavailable.".to_owned())
    }
}
fn explain(error: rusqlite::Error) -> String {
    format!("Library error: {error}")
}

#[tauri::command]
fn library(state: State<Wire>) -> Reply<store::Library> {
    let db = state.db()?;
    store::library(&db).map_err(explain)
}
#[tauri::command]
fn set_feed_pin(state: State<Wire>, id: i64, pinned: bool) -> Reply<()> {
    let db = state.db()?;
    if pinned {
        db.execute("INSERT OR IGNORE INTO pinned_feed SELECT id FROM feed WHERE id=? AND enabled AND NOT edition",[id])
    } else { db.execute("DELETE FROM pinned_feed WHERE feed=?",[id]) }.map_err(explain)?;
    Ok(())
}
#[tauri::command]
async fn local_briefing(state: State<'_, Wire>) -> Reply<briefing::Briefing> {
    let path = state.directory.join("wire.sqlite3");
    tauri::async_runtime::spawn_blocking(move || {
        let db = Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(explain)?;
        store::protect_connection(&db).map_err(explain)?;
        briefing::load(&db, chrono::Utc::now().timestamp()).map_err(explain)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn preview_opml(xml: String) -> Reply<(Vec<content::Subscription>, usize)> {
    content::opml(&xml)
}
#[tauri::command]
fn import_opml(
    state: State<Wire>,
    xml: String,
    selected_urls: Option<Vec<String>>,
) -> Reply<store::ImportReport> {
    let (mut feeds, skipped) = content::opml(&xml)?;
    if let Some(urls) = selected_urls {
        if urls.len() > 10_000 {
            return Err("Import at most 10,000 feeds at a time.".into());
        }
        let selected: HashSet<_> = urls.into_iter().collect();
        feeds.retain(|f| selected.contains(&f.url));
        if feeds.is_empty() {
            return Err("Select at least one channel in this file.".into());
        }
    }
    let mut db = state.db()?;
    store::import(&mut db, feeds, skipped).map_err(explain)
}
#[tauri::command]
fn feed_catalog(state: State<Wire>) -> Reply<serde_json::Value> {
    serde_json::to_value(&state.catalog).map_err(|e| e.to_string())
}

#[tauri::command]
async fn semantic_search(
    app: tauri::AppHandle,
    query: String,
    kind: String,
) -> Reply<Vec<semantic::Hit>> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Wire>();
        let mut index = state
            .search_index
            .lock()
            .map_err(|_| "Local search is unavailable.")?;
        if index.is_none() {
            *index = Some(semantic::Index::open(&state.directory)?);
        }
        index
            .as_mut()
            .unwrap()
            .search(&state.catalog, &query, &kind)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn subscribe_catalog(
    state: State<Wire>,
    topic: String,
    url: Option<String>,
) -> Reply<store::ImportReport> {
    let feeds = state.catalog.subscriptions(&topic, url.as_deref())?;
    let mut db = state.db()?;
    store::import(&mut db, feeds, 0).map_err(explain)
}

#[tauri::command]
async fn preview_channel(state: State<'_, Wire>, url: String) -> Reply<catalog::Preview> {
    let channel = state.catalog.channel(&url)?;
    let cached = {
        let db = state.db()?;
        catalog::cached_headlines(&db, &channel.url).map_err(explain)?
    };
    if !cached.is_empty() {
        return Ok(catalog::Preview {
            cached: true,
            headlines: cached,
        });
    }
    let url = content::web_url(&channel.url, None).ok_or("Invalid catalog address.")?;
    let response = send_request(state.http.get(&url)?).await?;
    let final_url = response.url().clone();
    let body = feed_body(response).await?;
    let mut stories = content::rss(&body, &final_url, &channel.title)?;
    stories.sort_by_key(|s| std::cmp::Reverse(s.published));
    let headlines = stories
        .into_iter()
        .take(3)
        .map(|s| catalog::Headline {
            metadata: s.metadata,
            url: s.url,
            title: s.title,
            published: s.published,
            excerpt: catalog::excerpt(&s.body),
        })
        .collect();
    Ok(catalog::Preview {
        cached: false,
        headlines,
    })
}
#[tauri::command]
fn set_frontier(state: State<Wire>, enabled: bool) -> Reply<i64> {
    let mut db = state.db()?;
    store::set_frontier(&mut db, enabled).map_err(explain)
}
#[tauri::command]
fn list_stories(
    state: State<Wire>,
    view: String,
    feed: Option<i64>,
    search: String,
    tag: Option<String>,
    offset: usize,
) -> Reply<store::Page> {
    if search.len() > security::MAX_QUERY_BYTES
        || tag
            .as_ref()
            .is_some_and(|t| t.len() > security::MAX_QUERY_BYTES)
    {
        return Err("Search text is too long.".into());
    }
    let db = state.db()?;
    store::list(&db, &view, feed, &search, tag.as_deref(), offset).map_err(explain)
}
#[tauri::command]
fn get_story(state: State<Wire>, id: i64) -> Reply<store::Article> {
    let db = state.db()?;
    store::article(&db, id).map_err(explain)
}
#[tauri::command]
fn set_story_flags(
    state: State<Wire>,
    id: i64,
    read: Option<bool>,
    saved: Option<bool>,
) -> Reply<()> {
    let db = state.db()?;
    store::flags(&db, id, read, saved).map_err(explain)
}
#[tauri::command]
fn open_original(app: tauri::AppHandle, state: State<Wire>, id: i64) -> Reply<()> {
    let raw: Option<String> = state
        .db()?
        .query_row("SELECT link FROM story WHERE id=?", [id], |r| r.get(0))
        .map_err(explain)?;
    open_publisher(app, raw.ok_or("This story has no publisher link.")?)
}
#[tauri::command]
fn open_publisher(app: tauri::AppHandle, url: String) -> Reply<()> {
    let url = content::web_url(&url, None).ok_or("This story has no usable publisher link.")?;
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| "Could not open the default browser.".to_owned())
}

#[tauri::command]
fn open_feedback(app: tauri::AppHandle) -> Reply<()> {
    app.opener()
        .open_url("mailto:feedback@smartai.systems", None::<&str>)
        .map_err(|_| "Could not open your email app. Email feedback@smartai.systems.".to_owned())
}

struct RefreshGuard<'a> {
    wire: &'a Wire,
    id: i64,
}
impl Drop for RefreshGuard<'_> {
    fn drop(&mut self) {
        if let Ok(mut ids) = self.wire.active.lock() {
            ids.remove(&self.id);
        }
    }
}
async fn fetch(state: &Wire, t: &store::Target) -> Reply<()> {
    let url = content::web_url(&t.url, None)
        .ok_or("This subscription needs a usable HTTP or HTTPS feed URL.")?;
    let mut req = state.http.get(&url)?;
    if let Some(v) = &t.etag {
        req = req.header(header::IF_NONE_MATCH, v);
    }
    if let Some(v) = &t.modified {
        req = req.header(header::IF_MODIFIED_SINCE, v);
    }
    let res = send_request(req).await?;
    if res.status() == StatusCode::NOT_MODIFIED {
        state
            .db()?
            .execute(
                "UPDATE feed SET checked=?,error=NULL WHERE id=? AND epoch=?",
                params![chrono::Utc::now().timestamp(), t.id, t.epoch],
            )
            .map_err(explain)?;
        return Ok(());
    }
    let header_value = |name| {
        res.headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(str::to_owned)
    };
    let etag = header_value(header::ETAG);
    let modified = header_value(header::LAST_MODIFIED);
    let url = res.url().clone();
    let body = feed_body(res).await?;
    let (stamp, stories) = if t.edition {
        let (s, items) = content::frontier(&body)?;
        (Some(s), items)
    } else {
        (None, content::rss(&body, &url, &t.name)?)
    };
    let mut db = state.db()?;
    store::commit_feed(
        &mut db,
        t,
        &stories,
        stamp,
        etag.as_deref(),
        modified.as_deref(),
    )
    .map_err(explain)
}
async fn send_request(request: reqwest::RequestBuilder) -> Reply<reqwest::Response> {
    request.send().await.map_err(|e| {
        if e.is_timeout() {
            "The publisher timed out. Try again later.".into()
        } else {
            "Could not reach the publisher. Check the connection or feed address.".into()
        }
    })
}
async fn feed_body(mut response: reqwest::Response) -> Reply<Vec<u8>> {
    if !response.status().is_success() {
        return Err(format!(
            "The publisher returned HTTP {}.",
            response.status().as_u16()
        ));
    }
    let mut body = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| "The feed download was interrupted.")?
    {
        if body.len() + chunk.len() > security::MAX_FEED_BYTES {
            return Err("The feed is larger than the 12 MB download limit.".into());
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}
#[tauri::command]
async fn refresh_feed(state: State<'_, Wire>, id: i64) -> Reply<()> {
    if !state
        .active
        .lock()
        .map_err(|_| "Refresh unavailable.")?
        .insert(id)
    {
        return Err("This feed is already refreshing.".into());
    }
    let _guard = RefreshGuard { wire: &state, id };
    let t = {
        let db = state.db()?;
        store::target(&db, id).map_err(explain)?
    };
    let result = fetch(&state, &t).await;
    if let Err(msg) = &result {
        state
            .db()?
            .execute(
                "UPDATE feed SET error=? WHERE id=? AND epoch=?",
                params![msg, id, t.epoch],
            )
            .map_err(explain)?;
    }
    result
}
#[cfg(windows)]
fn set_taskbar_icon(window: &tauri::WebviewWindow) -> tauri::Result<()> {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        LoadIconW, SendMessageW, ICON_BIG, WM_SETICON,
    };

    let hwnd = window.hwnd()?;
    let resource = tauri::utils::platform::WINDOWS_APP_ICON_RESOURCE_ID as usize as *const u16;
    // LoadIconW returns a shared handle that stays valid for the lifetime of the window.
    unsafe {
        let icon = LoadIconW(GetModuleHandleW(std::ptr::null()), resource);
        if !icon.is_null() {
            SendMessageW(hwnd.0, WM_SETICON, ICON_BIG as usize, icon as isize);
        }
    }
    Ok(())
}

fn main() {
    tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("wire-media", |context, request, responder| {
            if context.webview_label() != "main" {
                responder.respond(
                    tauri::http::Response::builder()
                        .status(403)
                        .body(Vec::<u8>::new())
                        .unwrap(),
                );
                return;
            }
            let app = context.app_handle().clone();
            tauri::async_runtime::spawn(async move {
                let state = app.state::<Wire>();
                let response =
                    media::preview(&state.http, request)
                        .await
                        .unwrap_or_else(|status| {
                            tauri::http::Response::builder()
                                .status(status)
                                .body(Vec::new())
                                .unwrap()
                        });
                responder.respond(response);
            });
        })
        .plugin(
            tauri_plugin_opener::Builder::new()
                .open_js_links_on_click(false)
                .build(),
        )
        .setup(|app| {
            let mut args = std::env::args_os().skip(1);
            let dir = if let Some(value) = args
                .find(|v| v == "--library-dir")
                .and_then(|_| args.next())
            {
                PathBuf::from(value)
            } else {
                app.path().app_local_data_dir()?
            };
            std::fs::create_dir_all(&dir)?;
            let db = store::open(&dir.join("wire.sqlite3"))?;
            let http = network::FeedHttp::new()?;
            app.manage(Wire {
                db: Mutex::new(db),
                directory: dir,
                search_index: Mutex::new(None),
                catalog: catalog::Catalog::bundled().map_err(std::io::Error::other)?,
                http,
                active: Mutex::new(HashSet::new()),
            });
            let config = &app.config().app.windows[0];
            let window = tauri::WebviewWindowBuilder::from_config(app, config)?
                .on_navigation(security::reader_navigation)
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny)
                .on_download(|_, _| false)
                .build()?;
            #[cfg(windows)]
            set_taskbar_icon(&window)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library,
            set_feed_pin,
            local_briefing,
            feed_catalog,
            semantic_search,
            sources::discover_feeds,
            sources::subscribe_address,
            sources::unsubscribe_feed,
            export::save_opml,
            subscribe_catalog,
            preview_channel,
            preview_opml,
            import_opml,
            set_frontier,
            list_stories,
            get_story,
            set_story_flags,
            refresh_feed,
            open_original,
            open_publisher,
            open_feedback
        ])
        .run(tauri::generate_context!())
        .expect("SmartAI Wire could not start");
}
