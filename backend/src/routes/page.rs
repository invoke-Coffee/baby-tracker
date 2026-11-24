//! Keyset pagination: an opaque cursor over `(at, id)`, newest first.

use base64::Engine;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{
    db::Ts,
    error::{AppError, invalid},
};

pub const DEFAULT_LIMIT: i64 = 50;
pub const MAX_LIMIT: i64 = 200;

#[derive(Deserialize, utoipa::IntoParams)]
pub struct PageQuery {
    /// Only entries at or after this time.
    pub from: Option<Ts>,
    /// Only entries before this time.
    pub to: Option<Ts>,
    /// Up to 200; default 50.
    pub limit: Option<i64>,
    /// `next_cursor` from the previous page.
    pub cursor: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
    }

    pub fn before(&self) -> Result<Option<(Ts, Uuid)>, AppError> {
        self.cursor.as_deref().map(decode).transpose()
    }
}

pub fn encode(at: Ts, id: Uuid) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(format!("{}|{id}", at.0))
}

fn decode(c: &str) -> Result<(Ts, Uuid), AppError> {
    let bad = || invalid("cursor", "not a cursor from this API");
    let raw = base64::engine::general_purpose::URL_SAFE_NO_PAD
        .decode(c)
        .map_err(|_| bad())?;
    let s = String::from_utf8(raw).map_err(|_| bad())?;
    let (at, id) = s.split_once('|').ok_or_else(bad)?;
    Ok((
        Ts(at.parse().map_err(|_| bad())?),
        id.parse().map_err(|_| bad())?,
    ))
}

/// `limit` rows were asked for; a full page means there may be more.
pub fn next_cursor<T>(items: &[T], limit: i64, key: impl Fn(&T) -> (Ts, Uuid)) -> Option<String> {
    (items.len() as i64 == limit)
        .then(|| {
            items.last().map(|i| {
                let (a, b) = key(i);
                encode(a, b)
            })
        })
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cursor_round_trips() {
        let at = Ts("2026-11-24T03:12:45.123456Z".parse().unwrap());
        let id = Uuid::new_v4();
        let q = PageQuery {
            from: None,
            to: None,
            limit: None,
            cursor: Some(encode(at, id)),
        };
        assert_eq!(q.before().unwrap(), Some((at, id)));
        let bad = PageQuery {
            cursor: Some("nope".into()),
            ..q
        };
        assert!(bad.before().is_err());
    }
}
