//! Passkeys: the relying party, built from `APP_ORIGIN`, and the challenges
//! waiting for the browser's answer.
//!
//! A challenge lives in memory for five minutes and is used at most once. A
//! restart in between just means trying again.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use uuid::Uuid;
use webauthn_rs::prelude::*;

pub const TTL: Duration = Duration::from_secs(300);
/// Unanswered challenges kept at once. Sign-in starts are also limited per IP.
const MAX_PENDING: usize = 1000;

pub enum Pending {
    Register {
        user_id: Uuid,
        name: String,
        state: PasskeyRegistration,
    },
    Login(DiscoverableAuthentication),
}

pub struct Passkeys {
    pub webauthn: Webauthn,
    pending: Mutex<HashMap<Uuid, (Instant, Pending)>>,
}

impl Passkeys {
    /// The relying party ID is the host of `origin`. `None`, with a warning,
    /// when the origin can't be one (browsers need HTTPS, or localhost).
    pub fn new(origin: &str) -> Option<Self> {
        let built = Url::parse(origin)
            .map_err(|e| e.to_string())
            .and_then(|url| {
                let host = url.host_str().ok_or("no host")?.to_owned();
                WebauthnBuilder::new(&host, &url)
                    .and_then(|b| b.rp_name("Baby Tracker").timeout(TTL).build())
                    .map_err(|e| e.to_string())
            });
        match built {
            Ok(webauthn) => Some(Self {
                webauthn,
                pending: Mutex::default(),
            }),
            Err(e) => {
                tracing::warn!(error = %e, origin, "passkeys are off: APP_ORIGIN can't be a relying party");
                None
            }
        }
    }

    /// Keep a challenge's state; `None` when too many are waiting.
    pub fn put(&self, p: Pending) -> Option<Uuid> {
        let mut m = self.pending.lock().expect("not poisoned");
        let now = Instant::now();
        m.retain(|_, (t, _)| now.duration_since(*t) < TTL);
        if m.len() >= MAX_PENDING {
            return None;
        }
        let id = Uuid::new_v4();
        m.insert(id, (now, p));
        Some(id)
    }

    /// The state for a challenge, once: a second answer finds nothing.
    pub fn take(&self, id: Uuid) -> Option<Pending> {
        let (t, p) = self.pending.lock().expect("not poisoned").remove(&id)?;
        (t.elapsed() < TTL).then_some(p)
    }
}
