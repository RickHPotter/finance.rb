use axum::body::Body;
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode, Uri};
use axum::response::Response;
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "../../web/dist"]
pub struct EmbeddedSpaAssets;

#[must_use]
pub fn has_embedded_spa() -> bool {
    EmbeddedSpaAssets::get("index.html").is_some()
}

fn build_asset_response(path: &str, data: Vec<u8>) -> Response {
    let mime = mime_guess::from_path(path).first_or_octet_stream();
    let cache = if path.starts_with("assets/") {
        "public, max-age=31536000, immutable"
    } else {
        "no-cache"
    };

    let mut resp = Response::new(Body::from(data));
    *resp.status_mut() = StatusCode::OK;
    if let Ok(val) = HeaderValue::from_str(mime.as_ref()) {
        resp.headers_mut().insert(CONTENT_TYPE, val);
    }
    resp.headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static(cache));
    resp
}

pub async fn serve_embedded_spa(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    let candidate = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(asset) = EmbeddedSpaAssets::get(candidate) {
        return build_asset_response(candidate, asset.data.into_owned());
    }

    if let Some(index) = EmbeddedSpaAssets::get("index.html") {
        return build_asset_response("index.html", index.data.into_owned());
    }

    let mut resp = Response::new(Body::from("Frontend bundle not embedded"));
    *resp.status_mut() = StatusCode::NOT_FOUND;
    resp
}
