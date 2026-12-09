//! Serve passive publisher media on a separate, unprivileged origin. WebView2
//! never receives the publisher's cookies, HTML, redirects, or response headers.
use crate::{content::web_url, network::FeedHttp};
use reqwest::header;
use tauri::http::{Method, Request, Response, StatusCode};
use tokio::sync::Semaphore;
use url::form_urlencoded;

const MAX_OBJECT: usize = 16 * 1024 * 1024;
const RANGE_CHUNK: u64 = 2 * 1024 * 1024;
static TRANSFERS: Semaphore = Semaphore::const_new(4);

fn allowed_type(kind: &str, mime: &str) -> bool {
    match kind {
        "image" => matches!(
            mime,
            "image/jpeg" | "image/png" | "image/gif" | "image/webp" | "image/avif" | "image/bmp"
        ),
        "audio" => matches!(
            mime,
            "audio/mpeg"
                | "audio/mp4"
                | "audio/aac"
                | "audio/ogg"
                | "audio/webm"
                | "audio/wav"
                | "audio/x-wav"
                | "audio/flac"
        ),
        "video" => matches!(
            mime,
            "video/mp4" | "video/webm" | "video/ogg" | "video/quicktime"
        ),
        _ => false,
    }
}

fn byte_range(value: &str) -> Option<String> {
    let (start, end) = value.strip_prefix("bytes=")?.split_once('-')?;
    let start: u64 = start.parse().ok()?;
    let maximum = start.saturating_add(RANGE_CHUNK - 1);
    let end = if end.is_empty() {
        maximum
    } else {
        end.parse::<u64>().ok()?.min(maximum)
    };
    (end >= start).then(|| format!("bytes={start}-{end}"))
}

pub async fn preview(
    http: &FeedHttp,
    request: Request<Vec<u8>>,
) -> Result<Response<Vec<u8>>, StatusCode> {
    if request.method() != Method::GET {
        return Err(StatusCode::METHOD_NOT_ALLOWED);
    }
    let query = request.uri().query().ok_or(StatusCode::BAD_REQUEST)?;
    if query.len() > 3 * crate::security::MAX_URL_BYTES + 64 {
        return Err(StatusCode::URI_TOO_LONG);
    }
    let mut url = None;
    let mut kind = None;
    for (key, value) in form_urlencoded::parse(query.as_bytes()) {
        match key.as_ref() {
            "url" => url = web_url(&value, None),
            "kind" => kind = Some(value),
            _ => return Err(StatusCode::BAD_REQUEST),
        }
    }
    let kind = kind.as_deref().ok_or(StatusCode::BAD_REQUEST)?;
    if !matches!(kind, "image" | "audio" | "video") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut fetch = http
        .media(&url.ok_or(StatusCode::BAD_REQUEST)?)
        .map_err(|_| StatusCode::FORBIDDEN)?
        .header(header::ACCEPT_ENCODING, "identity");
    if let Some(range) = request.headers().get(header::RANGE) {
        let range = range
            .to_str()
            .ok()
            .and_then(byte_range)
            .ok_or(StatusCode::RANGE_NOT_SATISFIABLE)?;
        fetch = fetch.header(header::RANGE, range);
    }
    let _slot = TRANSFERS
        .acquire()
        .await
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut upstream = fetch.send().await.map_err(|_| StatusCode::BAD_GATEWAY)?;
    let status = upstream.status();
    if !matches!(status, StatusCode::OK | StatusCode::PARTIAL_CONTENT) {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mime = upstream
        .headers()
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !allowed_type(kind, &mime) {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let limit = if status == StatusCode::PARTIAL_CONTENT {
        RANGE_CHUNK as usize
    } else {
        MAX_OBJECT
    };
    if upstream.content_length().is_some_and(|n| n > limit as u64) {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    let mut response = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header("X-Content-Type-Options", "nosniff")
        .header("Content-Security-Policy", "default-src 'none'; sandbox");
    if status == StatusCode::PARTIAL_CONTENT {
        response = response
            .header(
                header::CONTENT_RANGE,
                upstream
                    .headers()
                    .get(header::CONTENT_RANGE)
                    .ok_or(StatusCode::BAD_GATEWAY)?,
            )
            .header(header::ACCEPT_RANGES, "bytes");
    }
    let mut body = Vec::new();
    while let Some(chunk) = upstream
        .chunk()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    {
        if chunk.len() > limit - body.len() {
            return Err(StatusCode::PAYLOAD_TOO_LARGE);
        }
        body.extend_from_slice(&chunk);
    }
    response
        .header(header::CONTENT_LENGTH, body.len())
        .body(body)
        .map_err(|_| StatusCode::BAD_GATEWAY)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_types_and_ranges_are_bounded() {
        assert!(allowed_type("image", "image/png"));
        assert!(!allowed_type("image", "text/html"));
        assert!(!allowed_type("image", "image/svg+xml"));
        assert!(!allowed_type("audio", "video/mp4"));
        assert_eq!(byte_range("bytes=64-127").as_deref(), Some("bytes=64-127"));
        assert_eq!(byte_range("bytes=0-").as_deref(), Some("bytes=0-2097151"));
        assert!(byte_range("bytes=127-64").is_none());
    }
}
