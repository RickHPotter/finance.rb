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

fn percent_decode_path(raw: &str) -> Option<String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            let byte = u8::try_from((hi << 4) | lo).ok()?;
            if byte == 0 {
                return None;
            }
            out.push(byte);
            i += 3;
        } else {
            if bytes[i] == 0 {
                return None;
            }
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).ok()?;
    if decoded.split('/').any(|seg| seg == "..") {
        return None;
    }
    Some(decoded)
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

    if let Some(decoded) = percent_decode_path(candidate)
        && decoded != candidate
        && let Some(asset) = EmbeddedSpaAssets::get(&decoded)
    {
        return build_asset_response(&decoded, asset.data.into_owned());
    }

    if let Some(index) = EmbeddedSpaAssets::get("index.html") {
        return build_asset_response("index.html", index.data.into_owned());
    }

    let mut resp = Response::new(Body::from("Frontend bundle not embedded"));
    *resp.status_mut() = StatusCode::NOT_FOUND;
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_spaced_avatar_paths() {
        assert_eq!(
            percent_decode_path("avatars/cats/animal%20(1).png"),
            Some("avatars/cats/animal (1).png".to_string())
        );
        assert_eq!(
            percent_decode_path("avatars/cats/black%20(2).png"),
            Some("avatars/cats/black (2).png".to_string())
        );
    }

    #[test]
    fn rejects_traversal_and_nul_bytes() {
        assert_eq!(percent_decode_path("../secret"), None);
        assert_eq!(percent_decode_path("avatars/%2e%2e/secret"), None);
        assert_eq!(percent_decode_path("avatars/cats/a%00.png"), None);
        assert_eq!(percent_decode_path("avatars/cats/%ZZ.png"), None);
    }
}
