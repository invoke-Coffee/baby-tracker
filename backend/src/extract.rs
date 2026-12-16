//! Request extractors: JSON bodies with our error format, and the client IP.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use axum::response::{IntoResponse, Response};
use axum::{
    extract::{
        ConnectInfo, FromRef, FromRequest, FromRequestParts, Request, rejection::JsonRejection,
    },
    http::request::Parts,
};
use serde::de::DeserializeOwned;

use crate::{AppState, error::AppError};

/// `Json<T>` whose rejection is an `invalid_body` error.
pub struct ApiJson<T>(pub T);

impl<S: Send + Sync, T: DeserializeOwned> FromRequest<S> for ApiJson<T> {
    type Rejection = AppError;

    async fn from_request(req: Request, state: &S) -> Result<Self, AppError> {
        let headers = req.headers().clone();
        let bytes = axum::body::Bytes::from_request(req, state)
            .await
            .map_err(|e| AppError::InvalidBody(e.body_text()))?;
        let mut again = Request::new(axum::body::Body::from(bytes.clone()));
        *again.headers_mut() = headers;
        let v = axum::Json::<T>::from_request(again, state)
            .await
            .map(|axum::Json(v)| v)
            .map_err(|e: JsonRejection| AppError::InvalidBody(e.body_text()))?;
        // Postgres text can't hold NUL; refuse it here rather than fail there.
        if bytes.windows(6).any(|w| w == br"\u0000")
            && let Ok(tree) = serde_json::from_slice::<serde_json::Value>(&bytes)
            && let Some(field) = nul_at(&tree, String::new())
        {
            return Err(crate::error::invalid(
                &field,
                "can't contain a NUL character",
            ));
        }
        Ok(ApiJson(v))
    }
}

/// The path (`readings[0].label`) of the first string or key holding a NUL.
fn nul_at(v: &serde_json::Value, at: String) -> Option<String> {
    use serde_json::Value::*;
    match v {
        String(s) if s.contains('\0') => Some(at),
        Array(a) => a
            .iter()
            .enumerate()
            .find_map(|(i, x)| nul_at(x, format!("{at}[{i}]"))),
        Object(o) => o.iter().find_map(|(k, x)| {
            let here = if at.is_empty() {
                k.clone()
            } else {
                format!("{at}.{k}")
            };
            if k.contains('\0') {
                Some(here)
            } else {
                nul_at(x, here)
            }
        }),
        _ => None,
    }
}

/// axum's own rejections (a bad path segment, a missing query parameter) are
/// plain text; give them our JSON error body, keeping their status.
pub async fn json_rejections(resp: Response) -> Response {
    let plain = resp
        .headers()
        .get(axum::http::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|c| c.starts_with("text/plain"));
    if !resp.status().is_client_error() || !plain {
        return resp;
    }
    let (parts, body) = resp.into_parts();
    let text = axum::body::to_bytes(body, 64 * 1024)
        .await
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    let mut out = AppError::InvalidBody(text).into_response();
    *out.status_mut() = parts.status;
    out
}

/// The client's address. `X-Forwarded-For` is used only when the direct peer is
/// a trusted proxy, and then only its right-most entry (the one NPM appended).
#[derive(Clone, Copy, Debug)]
pub struct ClientIp(pub IpAddr);

impl<S: Send + Sync> FromRequestParts<S> for ClientIp
where
    AppState: FromRef<S>,
{
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, AppError> {
        let state = AppState::from_ref(state);
        // No ConnectInfo in in-process tests: treat the peer as loopback.
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip())
            .unwrap_or(IpAddr::V4(Ipv4Addr::LOCALHOST));
        Ok(ClientIp(client_ip(
            peer,
            parts,
            &state.config.trusted_proxies,
        )))
    }
}

pub fn client_ip(peer: IpAddr, parts: &Parts, trusted: &[ipnetwork::IpNetwork]) -> IpAddr {
    if !trusted.iter().any(|n| n.contains(peer)) {
        return peer;
    }
    parts
        .headers
        .get_all("x-forwarded-for")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .filter_map(|s| s.trim().parse::<IpAddr>().ok())
        .next_back()
        .unwrap_or(peer)
}

pub fn user_agent(parts_headers: &axum::http::HeaderMap) -> Option<String> {
    parts_headers
        .get(axum::http::header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .map(|s| s.chars().take(256).collect())
}
